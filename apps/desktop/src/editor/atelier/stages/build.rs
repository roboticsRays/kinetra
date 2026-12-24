//! Timeline shared by base bodies, modelling operations and assembly mates.
//! Stored model IDs survive browser reordering. A suspended constraint is out
//! of the solver entirely and its target is resolved again by ID on resume.
use super::*;
mod edit;
mod folders;
pub(in crate::editor) use folders::FolderEdit;
mod impact;
mod inspect;
mod removal;
mod reorder;
mod suppress;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(in crate::editor) enum BuildEvent {
    Base(u64),
    Sketch(u64),
    Datum(usize),
    Operation(Step),
    Mate(u64, usize),
}
use BuildEvent::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Rest {
    pose: assembly::Pose,
    mates: Vec<(u64, assembly::Mate)>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::editor) struct Build {
    order: Vec<BuildEvent>,
    pub(in crate::editor) at: Option<usize>,
    rest: BTreeMap<u64, Rest>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    folders: BTreeMap<u64, folders::Folder>,
}
impl Build {
    pub(in crate::editor) fn has_datum_steps(&self) -> bool {
        self.order.iter().any(|e| matches!(e, Datum(_)))
    }
    pub(in crate::editor) fn has_sketch_steps(&self) -> bool {
        self.order.iter().any(|e| matches!(e, Sketch(_)))
    }
    fn upgrade_sketches(&mut self, sketches: &[Profile]) -> Result<()> {
        if self.order.is_empty() || self.has_sketch_steps() {
            return Ok(());
        }
        if self.at.is_some_and(|k| k >= self.order.len()) {
            return Err("Позиция вне этапов сборки".into());
        }
        // v27 kept every free sketch active, even before the first body.
        // Preserve the saved geometry and the identity of the next event.
        for sketch in sketches {
            let id = sketch.model_id;
            let end = self.at.unwrap_or(self.order.len());
            let k = self.order[..end]
                .iter()
                .position(|e| matches!(*e,Base(i) if i>id) || matches!(*e, Operation(_) | Mate(..)))
                .unwrap_or(end);
            self.order.insert(k, Sketch(id));
            if let Some(at) = &mut self.at {
                *at += 1;
            }
        }
        Ok(())
    }

    pub(in crate::editor) fn is_empty(&self) -> bool {
        self.order.is_empty()
            && self.at.is_none()
            && self.rest.is_empty()
            && self.folders.is_empty()
    }
    pub(in crate::editor) fn held_bodies(&self) -> BTreeSet<u64> {
        self.at
            .and_then(|at| self.order.get(at..))
            .unwrap_or_default()
            .iter()
            .filter_map(|e| if let Base(id) = *e { Some(id) } else { None })
            .collect()
    }
    fn count(&self, id: u64) -> usize {
        self.rest.get(&id).map_or(0, |r| r.mates.len())
    }
}

// The construction list is ordered. Its entries can depend on previous
// datums. In files without chronology, insert each prefix no later than its
// first supported sketch. Unreferenced geometry follows the model.
fn place_datums(views: &viewport::Views, order: &mut Vec<BuildEvent>, at: usize) {
    let names = views.datum_names().collect::<Vec<_>>();
    if names.is_empty() {
        return;
    }
    let mut latest = at.min(order.len());
    for (j, &name) in names.iter().enumerate().rev() {
        latest = order[..latest]
            .iter()
            .position(|e| matches!(e,Sketch(id) if views.supports.get(id).is_some_and(|s|s==name)))
            .unwrap_or(latest);
        order.insert(latest, Datum(j));
    }
}
impl viewport::Views {
    fn upgrade_datums(&mut self) -> Result<()> {
        if self.build.order.is_empty() || self.build.has_datum_steps() {
            return Ok(());
        }
        let mut order = std::mem::take(&mut self.build.order);
        let at = self.build.at.unwrap_or(order.len());
        if at > order.len() {
            return Err("Позиция вне этапов сборки".into());
        }
        place_datums(self, &mut order, at);
        self.build.order = order;
        self.build.at = self.build.at.map(|k| k + self.active_datums());
        Ok(())
    }
}
impl Document {
    pub(in crate::editor) fn restore_build_datums(&mut self, legacy: bool) -> Result<()> {
        if legacy {
            self.views.upgrade_datums()?;
            for v in &mut self.versions {
                v.views.upgrade_datums()?;
            }
        }
        Ok(())
    }

    pub(in crate::editor) fn stored_sketches(&self) -> Vec<Profile> {
        self.sketches
            .iter()
            .chain(&self.deferred_sketches)
            .cloned()
            .collect()
    }
    pub(in crate::editor) fn restore_build_sketches(&mut self, legacy: bool) -> Result<()> {
        if legacy {
            self.views.build.upgrade_sketches(&self.sketches)?;
            for v in &mut self.versions {
                v.views.build.upgrade_sketches(&v.sketches)?;
            }
        }
        self.partition_sketches()
    }
    fn partition_sketches(&mut self) -> Result<()> {
        let b = &self.views.build;
        let at = b.at.unwrap_or(b.order.len());
        let Some(tail) = b.order.get(at..) else {
            return Err("Позиция вне этапов сборки".into());
        };
        let held: BTreeSet<_> = tail
            .iter()
            .filter_map(|e| if let Sketch(id) = *e { Some(id) } else { None })
            .collect();
        self.sketches.append(&mut self.deferred_sketches);
        (self.sketches, self.deferred_sketches) = std::mem::take(&mut self.sketches)
            .into_iter()
            .partition(|s| !held.contains(&s.model_id));
        Ok(())
    }
    // Older files only know the relative order of modelling operations.
    // Use stable part IDs and place joins last, without fabricating a pose.
    fn standard_build(&self) -> Vec<BuildEvent> {
        let counts: BTreeMap<_, _> = self
            .all_specs()
            .filter(|s| s.model_id != 0)
            .map(|s| {
                (
                    s.model_id,
                    s.component.mates.len() + self.views.build.count(s.model_id),
                )
            })
            .collect();
        let mut bases = counts
            .keys()
            .map(|&id| (id, Base(id)))
            .chain(
                self.sketches
                    .iter()
                    .chain(&self.deferred_sketches)
                    .filter(|s| s.model_id != 0)
                    .map(|s| (s.model_id, Sketch(s.model_id))),
            )
            .collect::<Vec<_>>();
        bases.sort_by_key(|x| x.0);
        let mut order: Vec<_> = bases
            .into_iter()
            .map(|(_, e)| e)
            .chain(self.sequence().into_iter().map(Operation))
            .chain(
                counts
                    .iter()
                    .flat_map(|(&id, &n)| (0..n).map(move |k| Mate(id, k))),
            )
            .collect();
        let len = order.len();
        place_datums(&self.views, &mut order, len);
        order
    }
    // v27 stores a Base for every body, even when that body is produced
    // by a split. Keep the serialized indices intact for snapshots, mates
    // and older readers. The UI cursor counts actual construction events.
    fn stored_build(&self) -> Vec<BuildEvent> {
        if self.views.build.order.is_empty() {
            self.standard_build()
        } else {
            self.views.build.order.clone()
        }
    }
    fn split_origins(&self) -> BTreeMap<u64, Step> {
        self.all_specs()
            .filter_map(|s| Some((s.model_id, s.base.as_ref()?.split_origin()?)))
            .collect()
    }
    fn build_stages(&self, order: &[BuildEvent]) -> Vec<usize> {
        let origins = self.split_origins();
        let mut done = BTreeSet::new();
        order
            .iter()
            .enumerate()
            .filter_map(|(i, &event)| {
                match event {
                    // Older files may add a new output *after* a live split.
                    // Its activation really changes the model and must stay.
                    Base(id) if origins.get(&id).is_some_and(|step| !done.contains(step)) => {
                        return None;
                    }
                    Operation(key) => {
                        done.insert(key);
                    }
                    _ => {}
                }
                Some(i)
            })
            .collect()
    }
    pub(in crate::editor) fn build_order(&self) -> Vec<BuildEvent> {
        let order = self.stored_build();
        self.build_stages(&order)
            .into_iter()
            .map(|i| order[i])
            .collect()
    }
    pub(in crate::editor) fn build_range(&self) -> (Option<usize>, usize) {
        let stages = self.build_stages(&self.stored_build());
        let n = stages.len();
        let k = self
            .views
            .build
            .at
            .map(|at| stages.partition_point(|i| *i < at))
            .or_else(|| {
                let (at, end) = self.history_range();
                (at == Some(end)).then_some(n)
            });
        (k, n)
    }
    pub(in crate::editor) fn check_build_endpoints(&self) -> Result<()> {
        let b = &self.views.build;
        if b.rest.is_empty() {
            return Ok(());
        }
        let specs: BTreeMap<_, _> = self.all_specs().map(|s| (s.model_id, s)).collect();
        for (&owner, r) in &b.rest {
            let Some(s) = specs.get(&owner) else {
                return Err("Потеряно тело отложенного сопряжения".into());
            };
            if r.mates.is_empty()
                || r.mates.len() + s.component.mates.len() > 32
                || r.mates
                    .iter()
                    .any(|(target, _)| *target == owner || !specs.contains_key(target))
            {
                return Err("Некорректная опора отложенного сопряжения".into());
            }
        }
        Ok(())
    }
    pub(in crate::editor) fn check_build(&self) -> Result<()> {
        let b = &self.views.build;
        if b.has_folders() {
            b.check_folders(&self.build_order())?;
        }
        if b.order.is_empty() && b.at.is_none() && b.rest.is_empty() {
            if self.views.active_datums() != self.views.datum_names().count() {
                return Err("Нет позиции отложенных построений".into());
            }
            return Ok(());
        }
        self.check_build_endpoints()?;
        let expected = self.standard_build();
        let at = b.at.unwrap_or(b.order.len());
        if b.order.len() != expected.len()
            || b.at.is_some_and(|k| k >= b.order.len())
            || b.order.iter().copied().collect::<BTreeSet<_>>()
                != expected.into_iter().collect::<BTreeSet<_>>()
        {
            return Err("Этапы сборки не совпадают с составом документа".into());
        }
        let mut bases = BTreeSet::new();
        let mut next_datum = 0;
        let mut planes = BTreeSet::<&str>::new();
        let names = self.views.datum_names().collect::<Vec<_>>();
        let held_sketches: BTreeSet<_> =
            self.deferred_sketches.iter().map(|s| s.model_id).collect();
        let mut counts = BTreeMap::<u64, usize>::new();
        let mut active = BTreeMap::<u64, usize>::new();
        let mut steps = vec![];
        let mut stops = BTreeMap::new();
        let specs = self.all_specs().collect::<Vec<_>>();
        let by_id: BTreeMap<_, _> = specs.iter().map(|s| (s.model_id, *s)).collect();
        for (i, &e) in b.order.iter().enumerate() {
            match e {
                Datum(j) => {
                    if j != next_datum
                        || (i < at) != (j < self.views.active_datums())
                        || j >= names.len()
                    {
                        return Err("Порядок построений не совпадает с историей".into());
                    }
                    planes.insert(names[j]);
                    next_datum += 1;
                }
                Sketch(id) => {
                    if self
                        .views
                        .supports
                        .get(&id)
                        .is_some_and(|s| !planes.contains(s.as_str()))
                    {
                        return Err("Эскиз предшествует опорной плоскости".into());
                    }
                    if held_sketches.contains(&id) != (i >= at) {
                        return Err("Позиция эскиза не совпадает с историей сборки".into());
                    }
                }
                Base(id) => {
                    bases.insert(id);
                }
                Operation(s) if bases.contains(&s[0]) => {
                    steps.push(s);
                    if i >= at {
                        stops.entry(s[0]).or_insert(s[1]);
                    }
                }
                Mate(id, k) if bases.contains(&id) && k == *counts.entry(id).or_default() => {
                    *counts.entry(id).or_default() += 1;
                    let c = &by_id[&id].component;
                    let target = if let Some(m) = c.mates.get(k) {
                        specs.get(m.target).map(|s| s.model_id)
                    } else {
                        b.rest
                            .get(&id)
                            .and_then(|r| r.mates.get(k - c.mates.len()))
                            .map(|t| t.0)
                    };
                    if target.is_none_or(|t| !bases.contains(&t) || t == id) {
                        return Err("Сопряжение предшествует своей опоре".into());
                    }
                    if i < at {
                        *active.entry(id).or_default() += 1;
                    }
                }
                _ => return Err("Нарушена последовательность создания деталей".into()),
            }
        }
        if steps != self.sequence()
            || specs.iter().any(|s| {
                s.component.mates.len() != active.get(&s.model_id).copied().unwrap_or(0)
                    || (b.at.is_some() && s.resume_at != stops.get(&s.model_id).copied())
            })
        {
            return Err("Позиция истории не совпадает с операциями или сопряжениями".into());
        }
        Ok(())
    }

    pub(in crate::editor) fn sync_build(&mut self, old: &Document) {
        self.sync_after_removal(old, &BTreeSet::new());
    }
    fn sync_after_removal(&mut self, old: &Document, removed: &BTreeSet<BuildEvent>) {
        if self.views.build != old.views.build && self.check_build().is_ok() {
            return;
        }
        let mut prev = old.stored_build();
        let cut = old.views.build.at.unwrap_or(prev.len());
        let current = self.standard_build();
        // Editing in place (including a rename) retains its slot. Inserting
        // or deleting shifts subsequent rows, including inactive ones.
        let prior = old.views.datum_names().collect::<Vec<_>>();
        let names = self.views.datum_names().collect::<Vec<_>>();
        if prior.len() != names.len() {
            for event in &mut prev {
                if let Datum(i) = event {
                    *i = prior
                        .get(*i)
                        .and_then(|name| names.iter().position(|n| n == name))
                        .unwrap_or(usize::MAX);
                }
            }
        }
        let keys: BTreeSet<_> = current.iter().copied().collect();
        // Renumber the suspended suffix only. New mates at a rolled marker
        // are inserted before that suffix rather than overwriting it.
        for e in prev.iter_mut().skip(cut) {
            if let Mate(id, k) = e {
                let active = |d: &Self| {
                    d.all_specs()
                        .find(|s| s.model_id == *id)
                        .map_or(0, |s| s.component.mates.len())
                };
                *k = k.saturating_sub(active(old)) + active(self);
            }
        }
        // Mate indices change on removal, including in the middle of a
        // folder. Avoid assigning the outgoing event's slot to its successor.
        let mut offsets = BTreeMap::<u64, usize>::new();
        for e in &mut prev[..cut] {
            if let Mate(id, k) = e {
                let lost = offsets.entry(*id).or_default();
                if removed.contains(&Mate(*id, *k)) {
                    *lost += 1;
                    *k = usize::MAX;
                } else {
                    *k = k.saturating_sub(*lost);
                }
            }
        }
        if old.views.build.has_folders() && self.views.build.folders == old.views.build.folders {
            let map = old
                .stored_build()
                .into_iter()
                .zip(prev.iter().copied())
                .filter(|(_, key)| keys.contains(key))
                .collect::<BTreeMap<_, _>>();
            self.views.build.remap_folders(&map);
        }
        let seen: BTreeSet<_> = prev.iter().copied().collect();
        let mut out: Vec<BuildEvent> = prev[..cut]
            .iter()
            .copied()
            .filter(|e| keys.contains(e))
            .collect();
        let mut at = out.len();
        out.extend(prev[cut..].iter().copied().filter(|e| keys.contains(e)));
        // A body-only rollback can insert an operation between existing
        // steps. Keep the sequence authoritative for their local order.
        let mut ops = current
            .iter()
            .copied()
            .filter(|e| matches!(e, Operation(_)) && seen.contains(e));
        for e in &mut out {
            if matches!(e, Operation(_)) {
                if let Some(next) = ops.next() {
                    *e = next;
                }
            }
        }
        if keys != seen {
            let mut buckets = BTreeMap::<usize, Vec<BuildEvent>>::new();
            let slots = out
                .iter()
                .enumerate()
                .filter_map(|(i, e)| matches!(e, Operation(_)).then_some(i));
            let mut slots = slots.chain([out.len()]);
            let mut end = at.min(slots.next().unwrap_or(at));
            let mut fresh = vec![];
            let origins = self.split_origins();
            for &e in &current {
                if seen.contains(&e) {
                    if matches!(e, Operation(_)) {
                        end = at.min(slots.next().unwrap_or(at));
                    }
                } else {
                    match e {
                        Base(id) => {
                            // New output of an existing split belongs to its
                            // producer, even when resized at the end of history.
                            let producer = origins.get(&id).and_then(|step| {
                                out[..at].iter().position(|v| *v == Operation(*step))
                            });
                            if let Some(i) = producer {
                                buckets.entry(i).or_default().push(e);
                            } else {
                                fresh.push(e);
                            }
                        }
                        Sketch(_) | Datum(_) => fresh.push(e),
                        Operation(_) => {
                            let group = buckets.entry(end).or_default();
                            group.append(&mut fresh);
                            group.push(e);
                        }
                        Mate(..) => {
                            fresh.push(e);
                        }
                    }
                }
            }
            buckets.entry(at).or_default().append(&mut fresh);
            at += buckets.values().map(Vec::len).sum::<usize>();
            let mut joined = Vec::with_capacity(current.len());
            for (i, e) in out.into_iter().enumerate() {
                if let Some(extra) = buckets.remove(&i) {
                    joined.extend(extra);
                }
                joined.push(e);
            }
            joined.extend(buckets.into_values().flatten());
            out = joined;
            if self.views.build.has_folders() && !keys.is_subset(&seen) {
                let visible = self
                    .build_stages(&out)
                    .into_iter()
                    .map(|j| out[j])
                    .collect::<Vec<_>>();
                self.views.build.group_insertions(&visible, &seen);
            }
        }
        let b = &mut self.views.build;
        b.at = (b.at.is_some() && at < out.len()).then_some(at);
        b.order = if b.at.is_none() && out == current {
            vec![]
        } else {
            out
        };
        if self.check_build().is_err() && self.views.build.at.is_none() {
            // Imported and reordered operations can reference a later base.
            // Use the dependency-safe legacy order for that document.
            self.views.build.order.clear();
        }
    }

    pub(in crate::editor) fn build_at(&self, k: usize) -> Result<Self> {
        self.check_build()?;
        let order = self.stored_build();
        let stages = self.build_stages(&order);
        let k = match k {
            0 => 0,
            n if n <= stages.len() => stages[n - 1] + 1,
            _ => return Err("Позиция вне этапов сборки".into()),
        };
        let mut stops = BTreeMap::new();
        let mut allowed = BTreeMap::<u64, usize>::new();
        for (i, &e) in order.iter().enumerate() {
            match e {
                Operation([id, step]) if i >= k => {
                    stops.entry(id).or_insert(step);
                }
                Mate(id, _) if i < k => {
                    *allowed.entry(id).or_default() += 1;
                }
                _ => {}
            }
        }
        let ids = self.all_specs().map(|s| s.model_id).collect::<Vec<_>>();
        let mut d = self.clone();
        let b = &mut d.views.build;
        b.at = (k < order.len()).then_some(k);
        b.order = order;
        for p in d
            .parts
            .iter_mut()
            .chain(d.deferred.iter_mut().map(|(p, _)| p))
        {
            let id = p.spec.model_id;
            if id == 0 {
                return Err("У детали нет постоянного номера".into());
            }
            let mut s = p.spec.clone();
            s.resume_at = stops.get(&id).copied();
            let c = &mut s.component;
            if let Some(r) = b.rest.remove(&id) {
                c.pose = r.pose;
                for (target, mut m) in r.mates {
                    m.target = ids
                        .iter()
                        .position(|&i| i == target)
                        .ok_or("Опора сопряжения удалена")?;
                    c.mates.push(m);
                }
            }
            let n = allowed.get(&id).copied().unwrap_or(0);
            if n > c.mates.len() {
                return Err("Потеряно сопряжение".into());
            }
            if n < c.mates.len() {
                let pose = c.pose;
                if let Some(prior) = c.mates[n].before {
                    c.pose = prior;
                }
                let mut mates = vec![];
                for m in c.mates.split_off(n) {
                    mates.push((*ids.get(m.target).ok_or("Опора не найдена")?, m));
                }
                b.rest.insert(id, Rest { pose, mates });
            }
            if s != p.spec {
                *p = Rc::new(s.make()?);
            }
        }
        let active = b.order[..k]
            .iter()
            .filter(|e| matches!(e, Datum(_)))
            .count();
        d.views.show_datums(active)?;
        d.partition_sketches()?;
        d.check_build()?;
        d.solve()?;
        if d.views.build.at.is_none() && d.views.build.order == d.standard_build() {
            d.views.build.order.clear();
        }
        if d.selected.is_none() {
            d.selected = (0..d.parts.len()).rev().find(|i| !d.hidden.contains(i));
        }
        Ok(d)
    }
}

// Popup width and height in egui can otherwise stick to the old number
// of rows after undo or a switch to a different document.
fn event_list(ui: &Ui, salt: &'static str, rows: usize) -> ScrollArea {
    let line = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    ScrollArea::vertical()
        .id_salt((salt, rows))
        .min_scrolled_height((line * rows as f32).clamp(36., 240.))
        .max_height(240.)
        .scroll_bar_visibility(eframe::egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
}

impl Editor {
    pub(in crate::editor) fn remove_mate_step(&mut self, i: usize, k: usize) -> Result<()> {
        let mut d = self.doc.clone();
        d.drop_tree_mates(&self.doc, &[(i,k)])?;
        d.selected=Some(i);
        d.solve()?;
        d.check_build()?;
        self.change(d);
        Ok(())
    }
    pub(in crate::editor) fn roll_build(&mut self, position: usize) -> Result<()> {
        let (at, total) = self.doc.build_range();
        if at != Some(position) {
            let next = self.doc.build_at(position)?;
            self.change(next);
        }
        self.nav.build_mode = true;
        self.message = format!(
            "Этап сборки · {position}/{total} · тел {} · отложено {}",
            self.doc.parts.len(),
            self.doc.deferred.len()
        );
        Ok(())
    }
    pub(in crate::editor) fn ribbon_events(
        &self,
    ) -> Vec<(Option<u64>, &'static str, String, Option<(Step, bool)>)> {
        let (names, _) = self.event_names();
        let exclusions = self
            .doc
            .all_specs()
            .flat_map(|s| {
                s.details
                    .iter()
                    .filter(|d| matches!(d.kind, Kind::Exclude))
                    .map(move |d| ([s.model_id, d.id], d.disabled))
            })
            .collect::<BTreeMap<_, _>>();
        self.doc
            .build_order()
            .into_iter()
            .map(|ev| {
                let (id, icon, excluded) = match ev {
                    Base(id) => (Some(id), "box", None),
                    Sketch(_) => (None, "addsketch", None),
                    Datum(_) => (None, "plane3", None),
                    Mate(..) => (None, "joint3", None),
                    Operation(step) => match exclusions.get(&step) {
                        Some(&off) => (
                            None,
                            if off { "box" } else { "exclude3" },
                            Some((step, off)),
                        ),
                        None => (None, "extrude", None),
                    },
                };
                (
                    id,
                    icon,
                    names.get(&ev).cloned().unwrap_or_default(),
                    excluded,
                )
            })
            .collect()
    }
    fn event_names(&self) -> (BTreeMap<BuildEvent, String>, bool) {
        let specs = self.doc.all_specs().collect::<Vec<_>>();
        let mut names = BTreeMap::new();
        for (j, n) in self.doc.views.datum_names().enumerate() {
            names.insert(Datum(j), format!("Построение · {n}"));
        }
        for (i, s) in self
            .doc
            .sketches
            .iter()
            .chain(&self.doc.deferred_sketches)
            .enumerate()
        {
            names.insert(
                Sketch(s.model_id),
                format!("Эскиз {} · S{}", i + 1, s.model_id),
            );
        }
        let mut legacy = false;
        let mut split_counts = BTreeMap::<Step, usize>::new();
        for step in self.doc.split_origins().into_values() {
            *split_counts.entry(step).or_default() += 1;
        }
        for (i, s) in specs.iter().enumerate() {
            let id = s.model_id;
            let name = if i < self.doc.parts.len() {
                self.doc.name(i)
            } else if s.component.name.is_empty() {
                format!("B{id}")
            } else {
                s.component.name.clone()
            };
            let kind = if s.base.as_ref().and_then(|op| op.split_origin()).is_some() {
                "Добавление части"
            } else {
                "Основа"
            };
            names.insert(Base(id), format!("{kind} · {name}"));
            for q in s.order() {
                let label = match q {
                    Stage::Feature(j) => s.features[j].name().to_owned(),
                    Stage::Detail(j) => s.details[j].title(),
                };
                let extra = split_counts
                    .get(&[id, q.id(s)])
                    .map_or_else(String::new, |n| format!(" · новых тел {n}"));
                names.insert(
                    Operation([id, q.id(s)]),
                    format!("{name} · {}{extra}", s.display_step(q.id(s), label)),
                );
            }
            let active = s
                .component
                .mates
                .iter()
                .map(|m| (specs.get(m.target).map_or(0, |t| t.model_id), m));
            let rest = self
                .doc
                .views
                .build
                .rest
                .get(&id)
                .into_iter()
                .flat_map(|r| r.mates.iter().map(|(target, m)| (*target, m)));
            for (j, (target, m)) in active.chain(rest).enumerate() {
                legacy |= m.before.is_none();
                let state = if m.disabled {
                    " · подавлено"
                } else {
                    ""
                };
                names.insert(
                    Mate(id, j),
                    format!("Сопряжение {} · {name} с B{target}{state}", j + 1),
                );
            }
        }

        for (&id, group) in &self.doc.views.build.folders {
            let path = folders::caption(&self.doc.views.build.folders, id);
            for k in &group.entries {
                if let Some(title) = names.get_mut(k) {
                    title.push_str(&format!("  [{path}]"));
                }
            }
        }
        (names, legacy)
    }
    pub(in crate::editor) fn impact_menu(&mut self, ui: &mut Ui) {
        let mut selected_folder = None;
        let mut action = None;
        for (caption, hint, inspect) in [
            (
                "Зависимости",
                "Проверить удаление до конца истории на копии",
                false,
            ),
            ("Сведения", "Параметры и результат на выбранном этапе", true),
        ] {
            ui.menu_button(caption, |ui| {
                ui.set_width(390.);
                let (names, _) = self.event_names();
                let order = self.doc.build_order();
                let map = &self.doc.views.build.folders;
                let count = if inspect { map.len() } else { 0 };
                ui.small(format!("{hint} · этапов {}", order.len()));
                event_list(
                    ui,
                    if inspect {
                        "inspect_events"
                    } else {
                        "impact_events"
                    },
                    order.len() + count,
                )
                .show(ui, |ui| {
                    if inspect && count != 0 {
                        for &id in map.keys() {
                            let label = format!("Папка {id} · {}", folders::caption(map, id));
                            if ui.button(label).clicked() {
                                selected_folder = Some(id);
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                    }
                    for (i, &key) in order.iter().enumerate() {
                        if let Some(name) = names.get(&key) {
                            let title = format!("{} · {name}", i + 1);
                            if !ui.button(&title).clicked() {
                                continue;
                            }
                            action = Some((key, title, inspect));
                            ui.close_menu();
                        }
                    }
                });
            });
        }
        if let Some(id) = selected_folder {
            self.project.delete_preview = None;
            self.project.impact = Some(self.inspect_folder(id).unwrap_or_else(|e| e.to_string()));
        } else if let Some((key, name, inspect)) = action {
            self.project.delete_preview = None;
            let result = if inspect {
                self.doc.inspect_event(key, &name)
            } else {
                self.doc.impact(key).map(|r| r.describe(&name))
            };
            self.project.impact = Some(result.unwrap_or_else(|e| e.to_string()));
        }
    }
    pub(super) fn build_menu(&self, ui: &mut Ui, action: &mut Option<Roll>) {
        let (at, n) = self.doc.build_range();
        if n == 0 {
            return;
        }
        let status = at.map_or("по телам".into(), |k| format!("{k}/{n}"));
        ui.menu_button(format!("Этапы сборки · {status}"), |ui| {
            ui.set_min_width(268.);
            ui.horizontal_wrapped(|ui| {
                for (title, to) in [
                    ("Начало", Some(0)),
                    ("Назад", at.and_then(|k| k.checked_sub(1))),
                    ("Вперёд", at.filter(|k| *k < n).map(|k| k + 1)),
                    ("Конец", Some(n)),
                ] {
                    if ui
                        .add_enabled(to.is_some() && to != at, Button::new(title))
                        .clicked()
                    {
                        *action = to.map(Roll::Build);
                    }
                }
            });
            let (names, legacy) = self.event_names();
            if legacy {
                ui.weak(
                    "Старые связи без исходной позы сохраняют положение детали при отключении.",
                );
            }
            event_list(ui, "assembly_build", n + 1).show(ui, |ui| {
                if ui
                    .selectable_label(at == Some(0), "0 · Начало построения")
                    .clicked()
                {
                    *action = Some(Roll::Build(0));
                }
                for (i, e) in self.doc.build_order().iter().enumerate() {
                    if let Some(label)=names.get(e) {
                        let row=ui.selectable_label(at==Some(i+1),format!("{} · {label}",i+1));
                        if row.clicked(){*action=Some(Roll::Build(i+1));}
                        super::history_context(&row, *e, action);
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn load(name: &str) -> Result<Document> {
        File::load(&home::sample_path(&format!("view3d-{name}.sldrcad")))
    }
    fn reopen(d: &Document) -> Result<Document> {
        File::restore(serde_json::from_slice(&d.bytes()?)?)
    }
    #[test]
    fn build_timeline_unmates_and_preserves_pose_with_browser_reorder() -> Result<()> {
        let mut d = load("mates-result")?;
        let mut s = d.parts[1].spec.clone();
        let final_pose = s.component.pose;
        let mut original = assembly::Pose::default();
        original.t[0] = 62.;
        s.component.mates[0].before = Some(original);
        d.parts[1] = Rc::new(s.make()?);
        d.hidden = vec![0];
        d.reorder_parts(&[1, 0])?;
        d.solve()?;
        assert_eq!(d.file_format(), "solidarcad.sketch/27");
        let p = d.build_at(2)?;
        assert!(p.parts[0].spec.component.mates.is_empty());
        assert!(p.parts[0].spec.component.pose == original);
        let one = reopen(&p)?.build_at(1)?;
        assert_eq!(one.parts.len(), 1);
        assert_eq!(one.hidden, [0]);
        let zero = reopen(&one)?.build_at(0)?;
        assert!(zero.parts.is_empty() && zero.selected.is_none());
        let again = reopen(&zero)?.build_at(3)?;
        assert_eq!(again.hidden, [1]);
        assert_eq!(again.parts[0].spec.model_id, 2);
        let c = &again.parts[0].spec.component;
        assert_eq!(c.mates[0].target, 1);
        assert!(c.mates[0].anchored_faces());
        assert!((c.pose.t[2] - final_pose.t[2]).abs() < 1e-8);
        assert!(again.views.build.is_empty());
        Ok(())
    }
    #[test]
    fn build_timeline_preserves_legacy_mate_and_rejects_bad_suffix() -> Result<()> {
        let d = load("mates-result")?;
        let mut held = d.build_at(2)?;
        assert!(held.parts[1].spec.component.pose == d.parts[1].spec.component.pose);
        assert_eq!(
            reopen(&held)?.build_at(3)?.file_format(),
            "solidarcad.sketch/26"
        );
        assert!(held.build_at(4).is_err());
        held.views.build.rest.get_mut(&2).unwrap().mates[0].0 = 99;
        assert!(reopen(&held).is_err());
        let mut bad = d.build_at(1)?;
        bad.views.build.order.swap(0, 2);
        assert!(reopen(&bad).is_err());
        bad = d.build_at(0)?;
        bad.views.build.at = Some(usize::MAX);
        assert!(reopen(&bad).is_err());
        Ok(())
    }
    #[test]
    fn build_timeline_all_markers_survive_save_undo_and_redo() -> Result<()> {
        let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
        e.doc = load("sequence")?;
        let volumes = |d: &Document| {
            d.parts
                .iter()
                .map(|p| p.volume.round() as i64)
                .collect::<Vec<_>>()
        };
        let original = volumes(&e.doc);
        for k in (0..=6).rev() {
            e.roll_build(k)?;
            assert_eq!(e.doc.parts.len(), k.min(2));
            assert_eq!(e.doc.build_range(), (Some(k), 6));
            let d = reopen(&e.doc)?;
            assert_eq!(volumes(&d), volumes(&e.doc));
            assert_eq!(volumes(&d.build_at(6)?), original);
        }
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 1);
        e.travel(true);
        assert!(e.doc.parts.is_empty());
        e.roll_build(6)?;
        assert_eq!(volumes(&e.doc), original);
        Ok(())
    }
    #[test]
    fn build_timeline_inserts_before_inactive_body_and_remaps_target() -> Result<()> {
        let d = load("mates-result")?.build_at(1)?;
        let mut x = d.clone();
        let mut s = x.parts[0].spec.clone();
        s.model_id = x.next_id();
        s.component.pose.t[1] = 50.;
        x.parts.push(Rc::new(s.make()?));
        x.solve()?;
        x.sync_sequence(&d);
        x.sync_build(&d);
        assert_eq!(x.build_range(), (Some(2), 4));
        let full = reopen(&x)?.build_at(4)?;
        assert_eq!(full.parts.len(), 3);
        assert_eq!(full.build_at(2)?.parts[1].spec.model_id, 3);
        assert_eq!(full.parts[1].spec.component.mates[0].target, 0);
        let mut appended = full.clone();
        let mut third = appended.parts[0].spec.clone();
        third.model_id = 4;
        appended.parts.push(Rc::new(third.make()?));
        appended.solve()?;
        appended.sync_build(&full);
        assert!(appended.build_order().last() == Some(&Base(4)));
        Ok(())
    }
    #[test]
    fn build_timeline_split_and_assembly_cursors_are_independent() -> Result<()> {
        let d = load("multi-result")?;
        let initial = d.parts.iter().map(|p| p.volume).sum::<f64>();
        assert_eq!(d.build_range(), (Some(3), 3));
        assert!(matches!(
            d.build_order().as_slice(),
            [Base(1), Sketch(2), Operation([1, 1])]
        ));
        assert!(d.build_at(4).is_err());
        for k in 0..=3 {
            let held = reopen(&d.build_at(k)?)?;
            assert_eq!(held.parts.len(), [0, 1, 1, 3][k]);
            assert_eq!(held.sketches.len(), usize::from(k >= 2));
            assert_eq!(held.deferred_sketches.len(), usize::from(k < 2));
            assert_eq!(held.next_id(), 5);
            assert_eq!(held.build_range(), (Some(k), 3));
            let end = held.build_at(3)?;
            assert!((end.parts.iter().map(|p| p.volume).sum::<f64>() - initial).abs() < 0.01);
            assert_eq!(end.sketches.len(), 1);
            assert_eq!(end.file_format(), "solidarcad.sketch/19");
        }
        Ok(())
    }
    #[test]
    fn v27_split_cursor_accepts_all_old_inactive_base_positions() -> Result<()> {
        let d = load("multi-result")?;
        let held = d.build_at(2)?;
        for at in 1..=3 {
            let mut old: File = serde_json::from_slice(&held.bytes()?)?;
            old.format = "solidarcad.sketch/27".into();
            old.views.build.order.retain(|e| !matches!(e, Sketch(_)));
            old.views.build.at = Some(at);
            let restored = File::restore(old)?;
            assert_eq!(restored.build_range(), (Some(2), 3));
            assert_eq!(restored.parts.len(), 1);
            assert_eq!(restored.sketches.len(), 1);
            assert_eq!(restored.build_at(0)?.parts.len(), 0);
            assert_eq!(restored.build_at(3)?.parts.len(), 3);
        }
        Ok(())
    }
    #[test]
    fn late_legacy_output_has_real_activation_stage() -> Result<()> {
        let d = load("multi-result")?;
        let mut held = d.build_at(2)?;
        held.views.build.order.swap(3, 4);
        let d = reopen(&held)?;
        assert_eq!(d.build_range(), (Some(2), 4));
        assert_eq!(reopen(&d.build_at(3)?)?.parts.len(), 2);
        assert_eq!(d.build_at(4)?.parts.len(), 3);
        Ok(())
    }

    #[test]
    fn build_timeline_parks_projection_and_recovers_after_insertion() -> Result<()> {
        let mut d = Document::default();
        let body = Profile {
            model_id: 1,
            tool: Tool::Rect,
            points: vec![[0., 0.], [40., 20.]],
            depth: 10.,
            ..Default::default()
        }
        .make()?;
        let mut b = Book {
            reference: Some(Reference {
                source: Some(0),
                source_id: 1,
                step: body.step().unwrap().clone().into(),
            }),
            ..Default::default()
        };
        let mut studio = Studio2::new(Tool::Poly);
        studio.run(
            &mut b,
            vec![(
                "project".into(),
                serde_json::json!({"refs":[{"body":"Base","edge":[10.,0.,10.]}]}),
            )],
        )?;
        d.parts.push(Rc::new(body));
        d.sketches.push(Profile {
            model_id: 2,
            tool: Tool::Poly,
            book: Some(b),
            ..Default::default()
        });
        d.solve()?;
        let zero = reopen(&d.build_at(0)?)?;
        assert!(zero.parts.is_empty() && zero.sketches.is_empty());
        assert_eq!(zero.file_format(), "solidarcad.sketch/28");
        let mut changed = zero.clone();
        let mut p = d.parts[0].spec.clone();
        p.model_id = changed.next_id();
        p.component.pose.t[0] = 70.;
        changed.parts.push(Rc::new(p.make()?));
        changed.solve()?;
        changed.sync_sequence(&zero);
        changed.sync_build(&zero);
        assert_eq!(changed.build_range(), (Some(1), 3));
        let end = reopen(&changed)?.build_at(3)?;
        let link = end.sketches[0]
            .book
            .as_ref()
            .unwrap()
            .reference
            .as_ref()
            .unwrap();
        assert_eq!(end.parts[link.source.unwrap()].spec.model_id, 1);
        assert_eq!(link.source_id, 1);
        assert_eq!(end.build_at(2)?.sketches.len(), 0);
        Ok(())
    }
    #[test]
    fn build_timeline_restores_loft_sections_and_datum_support() -> Result<()> {
        for name in ["loft-result", "sweep-result", "support", "chain-result"] {
            let d = load(name)?;
            let end = d.build_range().1;
            let ids = |d: &Document| d.sketches.iter().map(|s| s.model_id).collect::<Vec<_>>();
            let vol = |d: &Document| d.parts.iter().map(|p| p.volume).sum::<f64>();
            for i in 0..=end {
                let staged = d.build_at(i).map_err(|e| format!("{name} at {i}: {e}"))?;
                let again = reopen(&staged)?.build_at(end)?;
                assert_eq!(ids(&again), ids(&d));
                assert_eq!(again.views.supports, d.views.supports);
                assert!((vol(&again) - vol(&d)).abs() < 0.001);
            }
        }
        Ok(())
    }
}


impl Document {
    pub(in crate::editor) fn drop_tree_mates(&mut self,old:&Document,rows:&[(usize,usize)])->Result<()> {
        let mut keys=rows.iter().copied().collect::<BTreeSet<_>>();
        for &(i,k) in rows {
            let m=self.parts.get(i).and_then(|p|p.spec.component.mates.get(k)).ok_or("Соединение не найдено")?;
            // Followers belong to the component, not to one particular joint.
            if m.info.mount.is_some() && !self.parts[i].spec.component.mates.iter().enumerate()
                .any(|(slot, other)| other.info.mount.is_some() && !rows.contains(&(i,slot))) {
                for (j,p) in self.parts.iter().enumerate(){
                    for (n,f) in p.spec.component.mates.iter().enumerate(){
                        if f.info.follower && f.target==i{keys.insert((j,n));}
                    }
                }
            }
        }
        let mut removed=BTreeSet::new();
        for (i,k) in keys.into_iter().rev(){
            let mut s=self.parts[i].spec.clone();
            removed.insert(Mate(s.model_id,k));
            s.component.mates.remove(k);
            self.parts[i]=Rc::new(s.make()?);
        }
        self.sync_after_removal(old,&removed);
        Ok(())
    }
}
