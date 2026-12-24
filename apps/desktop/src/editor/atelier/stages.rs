use super::*;
mod build;
pub(in crate::editor) use build::{Build, FolderEdit};

// Store feature/detail indices only for the duration of this transaction.
// Public operations refer to a stable stage ID, including across Undo/Redo.
#[derive(Clone, Copy)]
enum Stage {
    Feature(usize),
    Detail(usize),
}
impl Stage {
    fn id(self, p: &Profile) -> u64 {
        match self {
            Self::Feature(i) => p.features[i].id,
            Self::Detail(i) => p.details[i].id,
        }
    }
}
impl Profile {
    // Display the result at the selected step, before later operations on
    // either the retained body or one of its generated siblings.
    pub(in crate::editor) fn split_stage(&self, step: Option<u64>) -> Result<Part> {
        let mut order = self.order().into_iter();
        if let Some(id) = step {
            let stage = order
                .find(|s| s.id(self) == id)
                .ok_or("Нет этапа разделения")?;
            if !self.stage_enabled(stage) {
                return Err("Разделение подавлено".into());
            }
        }
        let mut s = self.clone();
        s.resume_at = order.next().map(|q| q.id(self));
        s.make()
    }
    pub(super) fn stage_at(&self, n: usize, m: usize) -> Result<Part> {
        if n > self.features.len()
            || m > self.details.len()
            || self.details.iter().take(m).any(|d| d.after > n)
            || self.details.iter().skip(m).any(|d| d.after < n)
        {
            return Err("Повреждён порядок этапов".into());
        }
        let mut s = self.clone();
        s.resume_at = None;
        s.features.truncate(n);
        s.details.truncate(m);
        s.suppressed.retain(|&k| k < n);
        s.make()
    }
    fn order(&self) -> Vec<Stage> {
        let mut order = Vec::new();
        for i in 0..=self.features.len() {
            if i > 0 {
                order.push(Stage::Feature(i - 1))
            }
            for (j, _) in self
                .details
                .iter()
                .enumerate()
                .filter(|(_, d)| d.after == i)
            {
                order.push(Stage::Detail(j))
            }
        }
        order
    }
    pub(in crate::editor) fn active_counts(&self) -> Result<(usize, usize)> {
        let Some(id) = self.resume_at else {
            return Ok((self.features.len(), self.details.len()));
        };
        let (mut f, mut d) = (0, 0);
        for s in self.order() {
            if id != 0 && s.id(self) == id {
                return Ok((f, d));
            }
            match s {
                Stage::Feature(_) => f += 1,
                Stage::Detail(_) => d += 1,
            }
        }
        Err("Позиция в истории указывает на отсутствующую операцию".into())
    }
    // Dependencies of an operation beyond the marker are required only
    // when it is resumed. Preserve the full profile for edits and saving.
    pub(in crate::editor) fn active_inputs(&self) -> Result<std::borrow::Cow<'_, Self>> {
        if self.resume_at.is_none() {
            return Ok(std::borrow::Cow::Borrowed(self));
        }
        let (f, d) = self.active_counts()?;
        let mut p = self.clone();
        p.features.truncate(f);
        p.details.truncate(d);
        p.resume_at = None;
        Ok(std::borrow::Cow::Owned(p))
    }
    pub(in crate::editor) fn needs_v13(&self) -> bool {
        !self.stage_labels.is_empty()
            || self.resume_at.is_some()
            || self.operations3().any(|o| o.requires_v13())
    }
    fn stage_enabled(&self, s: Stage) -> bool {
        match s {
            Stage::Feature(i) => !self.suppressed.contains(&i),
            Stage::Detail(i) => !self.details[i].disabled,
        }
    }
    pub(in crate::editor) fn last_active(&self) -> Option<u64> {
        self.order()
            .into_iter()
            .take_while(|s| Some(s.id(self)) != self.resume_at)
            .filter(|s| self.stage_enabled(*s))
            .map(|s| s.id(self))
            .last()
    }
    pub(in crate::editor) fn follows(&self, stage: u64, parent: Option<u64>) -> bool {
        parent.is_none_or(|id| {
            self.order()
                .into_iter()
                .take_while(|s| s.id(self) != stage)
                .any(|s| s.id(self) == id && self.stage_enabled(s))
        })
    }
    pub(in crate::editor) fn before_remove(&mut self, id: u64) {
        if self.resume_at == Some(id) {
            self.resume_at = self
                .order()
                .windows(2)
                .find(|p| p[0].id(self) == id)
                .map(|p| p[1].id(self));
        }
    }
    pub(in crate::editor) fn insert_feature(&mut self, feature: Feature) {
        let (nf, nd) = self
            .active_counts()
            .unwrap_or((self.features.len(), self.details.len()));
        for d in &mut self.details[nd..] {
            d.after += 1;
            if let Kind::Repeat { source, .. } = &mut d.kind
                && *source >= nf
            {
                *source += 1;
            }
        }
        for i in &mut self.suppressed {
            if *i >= nf {
                *i += 1;
            }
        }
        self.features.insert(nf, feature);
    }
    pub(in crate::editor) fn insert_detail(&mut self, mut d: Detail) {
        let (nf, nd) = self
            .active_counts()
            .unwrap_or((self.features.len(), self.details.len()));
        d.after = nf;
        self.details.insert(nd, d);
    }
    fn reordered(&self, id: u64, delta: isize) -> Result<Profile> {
        let mut order = self.order();
        let from = order
            .iter()
            .position(|s| s.id(self) == id)
            .ok_or("Нет операции")?;
        let to = from
            .checked_add_signed(delta)
            .filter(|&j| j < order.len())
            .ok_or("Граница истории")?;
        let moved = order.remove(from);
        order.insert(to, moved);
        self.in_order(order)
    }
    fn in_order(&self, order: Vec<Stage>) -> Result<Profile> {
        let mut next = self.clone();
        next.features.clear();
        next.details.clear();
        next.suppressed.clear();
        let mut map = vec![None; self.features.len()];
        for stage in order {
            match stage {
                Stage::Feature(i) => {
                    let new = next.features.len();
                    map[i] = Some(new);
                    next.features.push(self.features[i].clone());
                    if self.suppressed.contains(&i) {
                        next.suppressed.push(new)
                    }
                }
                Stage::Detail(j) => {
                    let mut d = self.details[j].clone();
                    d.after = next.features.len();
                    if let Kind::Repeat { source, .. } = &mut d.kind {
                        let parent = self
                            .features
                            .get(*source)
                            .ok_or("Не найден источник массива")?;
                        *source = map[*source].ok_or_else(|| {
                            format!(
                                "Шаг #{} · {} должен следовать за источником #{}",
                                d.id,
                                self.details[j].title(),
                                parent.id
                            )
                        })?;
                    }
                    next.details.push(d)
                }
            }
        }
        Ok(next)
    }
}

// A stage number is local to a body. Neither the row in the browser nor the
// ordinal within a profile identifies an operation across edits.
type Step = [u64; 2];
impl Document {
    fn all_specs(&self) -> impl Iterator<Item = &Profile> {
        self.parts
            .iter()
            .map(|p| &p.spec)
            .chain(self.deferred.iter().map(|(p, _)| &p.spec))
    }
    fn local_steps(&self) -> std::collections::BTreeMap<u64, Vec<Step>> {
        self.all_specs()
            .filter(|s| s.model_id != 0 && (!s.details.is_empty() || !s.features.is_empty()))
            .map(|s| {
                (
                    s.model_id,
                    s.order()
                        .into_iter()
                        .map(|q| [s.model_id, q.id(s)])
                        .collect(),
                )
            })
            .collect()
    }
    fn sequence(&self) -> Vec<Step> {
        if self.views.sequence.is_empty() {
            self.local_steps().into_values().flatten().collect()
        } else {
            self.views.sequence.clone()
        }
    }
    pub(in crate::editor) fn check_sequence(&self) -> Result<()> {
        if !self.views.sequence.is_empty() {
            let mut observed = std::collections::BTreeMap::<u64, Vec<Step>>::new();
            for entry in &self.views.sequence {
                observed.entry(entry[0]).or_default().push(*entry);
            }
            if self.local_steps() != observed {
                return Err("Общая история не совпадает с операциями деталей".into());
            }
        }
        Ok(())
    }
    pub(in crate::editor) fn operation_report(
        &self,
        key: &str,
        args: &serde_json::Value,
    ) -> Result<serde_json::Value> {
        use serde_json::json;
        let filter = args
            .get("body")
            .map(|v| v.as_str().ok_or("Укажите имя тела"))
            .transpose()?;
        if args
            .as_object()
            .is_none_or(|a| a.keys().any(|k| k != "body"))
        {
            return Err("Лишний параметр отчёта".into());
        }
        let mut bodies = vec![];
        let mut threads = std::collections::BTreeMap::new();
        for (i, p) in self.parts.iter().enumerate() {
            let s = &p.spec;
            let name = format!("B{}", s.model_id);
            if filter.is_some_and(|n| n != name) {
                continue;
            }
            let mut rows = vec![
                json!({"id":0,"name":s.base.as_ref().map_or_else(|| if s.pull.as_ref().is_some_and(|p| p.is_revolve()) { "Вращение".into() } else { "Выдавливание".into() },|op|op.title())}),
            ];
            for q in s
                .order()
                .into_iter()
                .take_while(|q| Some(q.id(s)) != s.resume_at)
                .filter(|q| s.stage_enabled(*q))
            {
                let id = q.id(s);
                let label = match q {
                    Stage::Feature(k) => s.features[k].name().to_owned(),
                    Stage::Detail(k) => {
                        if let Kind::Model(op) = &s.details[k].kind
                            && op.key == "thread"
                        {
                            threads.insert(
                                [s.model_id, id],
                                json!({"body":name,"feature":id,"params":op.args}),
                            );
                        }
                        s.details[k].title()
                    }
                };
                rows.push(json!({"id":id,"name":s.display_step(id,label)}));
            }
            bodies.push(json!({"body":name,"label":self.name(i),"features":rows}));
        }
        if bodies.is_empty() && filter.is_some() {
            return Err("Тело не найдено".into());
        }
        if key == "model.threads" {
            return Ok(
                json!({"threads":self.sequence().iter().filter_map(|step|threads.remove(step)).collect::<Vec<_>>()}),
            );
        }
        Ok(json!({"bodies":bodies}))
    }
    fn sequence_cursor(&self, order: &[Step]) -> Option<usize> {
        let stops = self
            .all_specs()
            .filter_map(|s| s.resume_at.map(|id| [s.model_id, id]))
            .collect::<std::collections::BTreeSet<_>>();
        let mut held = std::collections::BTreeSet::new();
        let mut k = order.len();
        for (i, key) in order.iter().enumerate() {
            if stops.contains(key) {
                held.insert(key[0]);
                k = k.min(i);
            }
            if i >= k && !held.contains(&key[0]) {
                return None;
            }
        }
        Some(k)
    }
    pub(in crate::editor) fn sync_sequence(&mut self, previous: &Document) {
        use std::collections::{BTreeMap, BTreeSet};
        let groups = self.local_steps();
        if groups.len() < 2 {
            self.views.sequence.clear();
            return;
        }
        if !self.views.sequence.is_empty() && self.check_sequence().is_ok() {
            return;
        }
        let old = previous.sequence();
        let at = previous.sequence_cursor(&old).unwrap_or(old.len());
        let next: BTreeSet<_> = groups.values().flatten().copied().collect();
        let mut slots = BTreeMap::<u64, Vec<usize>>::new();
        let mut cut = 0;
        for (index, key) in old.iter().enumerate() {
            if next.contains(key) {
                slots.entry(key[0]).or_default().push(index);
                if index < at {
                    cut = index + 1;
                }
            }
        }
        // Keep the slots of the surviving steps, respecting any deliberate
        // local reorder. Insert new runs before the next deferred step,
        // clamped between the local predecessor and successor.
        let prior: BTreeSet<_> = old.iter().copied().collect();
        let mut ordered = vec![None; old.len()];
        let mut added = BTreeMap::<usize, Vec<Step>>::new();
        for (id, group) in groups {
            let indices = slots.entry(id).or_default();
            let mut k = 0;
            let mut start = 0;
            for step in group {
                if prior.contains(&step) {
                    let i = indices[k];
                    ordered[i] = Some(step);
                    start = i + 1;
                    k += 1;
                } else {
                    let end = indices.get(k).copied().unwrap_or(old.len());
                    added.entry(cut.clamp(start, end)).or_default().push(step);
                }
            }
        }
        let mut result = Vec::with_capacity(next.len());
        for (i, item) in ordered.into_iter().chain([None]).enumerate() {
            if let Some(extra) = added.remove(&i) {
                result.extend(extra);
            }
            result.extend(item);
        }
        self.views.sequence = result;
    }
}
impl Document {
    pub(in crate::editor) fn history_range(&self) -> (Option<usize>, usize) {
        let order = self.sequence();
        (self.sequence_cursor(&order), order.len())
    }
    pub(in crate::editor) fn at_marker(&self, position: usize) -> Result<Option<Document>> {
        if self.views.build.at.is_some() {
            let full = self.build_at(self.build_order().len())?;
            return Ok(Some(full.at_marker(position)?.unwrap_or(full)));
        }
        let order = self.sequence();
        if position > order.len() {
            return Err("Позиция вне общей истории".into());
        }
        let mut targets = std::collections::BTreeMap::new();
        for &[model, id] in &order[position..] {
            targets.entry(model).or_insert(id);
        }
        let mut d = self.clone();
        let mut changed = false;
        for p in d
            .parts
            .iter_mut()
            .chain(d.deferred.iter_mut().map(|(p, _)| p))
        {
            let next = targets.get(&p.spec.model_id).copied();
            if p.spec.resume_at != next {
                let mut spec = p.spec.clone();
                spec.resume_at = next;
                *p = Rc::new(spec.make()?);
                changed = true;
            }
        }
        if changed {
            d.solve()?;
            return Ok(Some(d));
        }

        Ok(None)
    }
}
impl Editor {
    pub(in crate::editor) fn roll_sequence(&mut self, position: usize) -> Result<()> {
        let (_, total) = self.doc.history_range();
        if let Some(d) = self.doc.at_marker(position)? {
            self.change(d);
        }
        self.message = format!(
            "Общая история · {position}/{} · тел {}",
            total,
            self.doc.parts.len()
        );
        Ok(())
    }
    fn sequence_menu(&self, ui: &mut Ui, action: &mut Option<Roll>) {
        let order = self.doc.sequence();
        if order.is_empty() {
            return;
        }
        let current = self.doc.sequence_cursor(&order);
        let status = current.map_or("по телам".into(), |n| format!("{n}/{}", order.len()));
        ui.menu_button(format!("Общая история · {status}"), |ui| {
            ui.set_min_width(248.);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(current.is_some_and(|p| p > 0), Button::new("Назад"))
                    .clicked()
                {
                    *action = current.map(|p| Roll::Sequence(p - 1));
                }
                if ui
                    .add_enabled(
                        current.is_some_and(|p| p < order.len()),
                        Button::new("Вперёд"),
                    )
                    .clicked()
                {
                    *action = current.map(|p| Roll::Sequence(p + 1));
                }
            });
            if current.is_none() {
                ui.small("Тела откачены по отдельности. Выберите общий шаг.");
            }
            let mut names = std::collections::BTreeMap::new();
            for (i, s) in self.doc.all_specs().enumerate() {
                let body = if i < self.doc.parts.len() {
                    self.doc.name(i)
                } else {
                    format!("Отложено #{}", s.model_id)
                };
                for q in s.order() {
                    let name = match q {
                        Stage::Feature(k) => s.features[k].name().to_owned(),
                        Stage::Detail(k) => s.details[k].title(),
                    };
                    names.insert(
                        [s.model_id, q.id(s)],
                        format!("{body} · {}", s.display_step(q.id(s), name)),
                    );
                }
            }
            ScrollArea::vertical()
                .id_salt("sequence")
                .max_height(280.)
                .show(ui, |ui| {
                    if ui
                        .selectable_label(current == Some(0), "0 · Основы тел")
                        .clicked()
                    {
                        *action = Some(Roll::Sequence(0));
                    }
                    for (i, key) in order.iter().enumerate() {
                        if let Some(title) = names.get(key) {
                            let row = ui.selectable_label(
                                current == Some(i + 1),
                                format!("{} · {title}", i + 1),
                            );
                            if row.clicked() {
                                *action = Some(Roll::Sequence(i + 1));
                            }
                            history_context(&row, build::BuildEvent::Operation(*key), action);
                        }
                    }
                });
        });
    }
}

fn history_context(row: &Response, event: build::BuildEvent, action: &mut Option<Roll>) {
    row.context_menu(|ui| {
        if ui.button("Редактировать…").clicked() {
            *action = Some(Roll::Edit(event));
            ui.close_menu();
        }
    });
}

enum Roll {
    Edit(build::BuildEvent),
    Build(usize),
    Sequence(usize),
    Body(usize, usize),
    All(bool),
    Recompute,
}
impl Editor {
    pub(in crate::editor) fn scene_history(&mut self, ui: &mut Ui) {
        if self.doc.parts.is_empty()
            && self.doc.deferred.is_empty()
            && self.doc.sketches.is_empty()
            && self.doc.deferred_sketches.is_empty()
            && self.doc.views.datum_names().next().is_none()
        {
            return;
        }
        let mut action = None;
        ui.menu_button("История тел", |ui| {
            ui.set_min_width(245.);
            self.build_menu(ui, &mut action);
            if self.doc.views.build.at.is_some() {
                if ui.button("Восстановить сборку").clicked() {
                    action = Some(Roll::Build(self.doc.build_order().len()));
                }
                if ui.button("Перестроить все тела").clicked() {
                    action = Some(Roll::Recompute);
                }
                if action.is_some() {
                    ui.close_menu();
                }
                return;
            }
            if self.doc.parts.is_empty() {
                return;
            }
            self.sequence_menu(ui, &mut action);
            if ui.button("Перестроить все тела").clicked() {
                action = Some(Roll::Recompute);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Все к основе").clicked() {
                    action = Some(Roll::All(false));
                }
                if ui.button("Все в конец").clicked() {
                    action = Some(Roll::All(true));
                }
            });
            ui.separator();
            ScrollArea::vertical()
                .id_salt("assembly_stages")
                .max_height(280.)
                .show(ui, |ui| {
                    for (i, p) in self.doc.parts.iter().enumerate() {
                        let order = p.spec.order();
                        if order.is_empty() {
                            continue;
                        }
                        ui.strong(self.doc.name(i));
                        let cursor = p.spec.resume_at;
                        let now = order
                            .iter()
                            .position(|s| Some(s.id(&p.spec)) == cursor)
                            .unwrap_or(order.len());
                        let base = ui.selectable_label(now == 0, "0 · Основа");
                        if base.clicked() {
                            action = Some(Roll::Body(i, 0));
                        }
                        history_context(&base, build::BuildEvent::Base(p.spec.model_id), &mut action);
                        for (n, s) in order.into_iter().enumerate() {
                            let title = match s {
                                Stage::Feature(k) => p.spec.features[k].name().to_owned(),
                                Stage::Detail(k) => p.spec.details[k].title(),
                            };
                            let line = p.spec.display_step(s.id(&p.spec), title);
                            let row = ui.selectable_label(now == n + 1, format!("{} · {line}", n + 1));
                            if row.clicked() {
                                action = Some(Roll::Body(i, n + 1));
                            }
                            let key = [p.spec.model_id, s.id(&p.spec)];
                            history_context(&row, build::BuildEvent::Operation(key), &mut action);
                        }
                    }
                    for (p, _) in &self.doc.deferred {
                        ui.weak(format!("Отложено · {}", p.spec.component.name));
                    }
                });
            if action.is_some() {
                ui.close_menu();
            }
        });
        if let Some(a) = action {
            if matches!(a, Roll::Body(..) | Roll::Sequence(_) | Roll::All(_)) {
                self.nav.build_mode = false;
            }
            let result = match a {
                Roll::Body(i, position) => self.roll_body(i, position),
                Roll::Sequence(k) => self.roll_sequence(k),
                Roll::Edit(event) => self.edit_event(event),
                Roll::Build(k) => self.roll_build(k),
                Roll::All(end) => self.rebuild_scene(Some(end)),
                Roll::Recompute => self.rebuild_scene(None),
            };
            if let Err(e) = result {
                self.offer_binding(&*e);
                self.message = e.to_string();
            }
        }
    }
    pub(in crate::editor) fn rebuild_scene(&mut self, end: Option<bool>) -> Result<()> {
        let mut d = self.doc.clone();
        let mut changed = false;
        d.rebuild_profiles(end.is_none(), |s| {
            if let Some(to_end) = end {
                let next = if to_end { None } else { s.order().first().map(|q| q.id(s)) };
                changed |= next != s.resume_at;
                s.resume_at = next;
            }
            Ok(())
        })?;
        // A full replay can repair a stale pattern, a projected sketch or
        // a drawing even when the history marker has not moved. Commit those
        // changes through the same contact and lattice checks as an edit.
        changed |= d.sketches != self.doc.sketches
            || d.views != self.doc.views
            || d.drawing != self.doc.drawing
            || d.hidden != self.doc.hidden
            || d.parts.iter().map(|p| &p.spec).ne(self.doc.parts.iter().map(|p| &p.spec))
            || d.deferred.iter().map(|(p, _)| &p.spec)
                .ne(self.doc.deferred.iter().map(|(p, _)| &p.spec));
        if changed {
            if !self.apply_rebuilt_model(d) {
                return Err(self.message.clone().into());
            }
        } else {
            self.doc = d;
            self.texture = None;
            self.nav.reset_selection();
            self.face = None;
            self.sheet.invalidate();
        }
        self.message = format!(
            "Построено тел · {}. Отложено · {}",
            self.doc.parts.len(),
            self.doc.deferred.len()
        );
        Ok(())
    }
}

impl Editor {
    pub(in crate::editor) fn roll_body(&mut self, i: usize, position: usize) -> Result<()> {
        let mut spec = self.doc.parts.get(i).ok_or("Нет детали")?.spec.clone();
        let order = spec.order();
        if position > order.len() {
            return Err("Граница истории".into());
        }
        let next = order.get(position).map(|s| s.id(&spec));
        if next == spec.resume_at {
            return Ok(());
        }
        spec.resume_at = next;
        self.replace_part(i, spec)?;
        self.message = if position == order.len() {
            "Все операции восстановлены".into()
        } else {
            format!(
                "Позиция {position} из {} · новая операция вставится здесь",
                order.len()
            )
        };
        Ok(())
    }
    pub(in crate::editor) fn timeline_controls(&mut self, ui: &mut Ui, side: bool) {
        if self.show_build_controls() {
            let (position, end) = self.doc.build_range();
            let position = position.unwrap_or(0);
            let mut action = None;
            let editable = self.model_tool.is_none()
                && self.controls.current.is_none()
                && self.draft.is_none()
                && self.pull.is_none()
                && !self.picking_plane;
            ui.add_enabled_ui(editable, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if !side {
                        ui.strong("Этап сборки");
                    }
                    for (title, p, hint) in [
                        ("|<", 0, "До создания тел"),
                        ("<", position.saturating_sub(1), "На шаг назад"),
                        (">", (position + 1).min(end), "На шаг вперёд"),
                        (">|", end, "Восстановить сборку"),
                    ] {
                        if ui
                            .add_enabled(
                                position != p,
                                Button::new(title).sense(Sense::click_and_drag()),
                            )
                            .on_hover_text(hint)
                            .clicked()
                        {
                            action = Some(p);
                        }
                    }
                    ui.label(format!("{position} / {end}"));
                    if position == end {
                        if ui.small_button("К операциям тела").clicked() {
                            self.nav.build_mode = false;
                        }
                    } else {
                        ui.weak(format!("Отложено тел · {}", self.doc.deferred.len()));
                    }
                });
            });
            if let Some(k) = action
                && let Err(err) = self.roll_build(k)
            {
                self.message = err.to_string();
            }
            return;
        }
        let Some(i) = self.doc.selected else { return };
        let spec = &self.doc.parts[i].spec;
        let order = spec.order();
        let end = order.len();
        if end == 0 && self.step_copy.is_empty() {
            return;
        }
        let now = order
            .iter()
            .position(|s| Some(s.id(spec)) == spec.resume_at)
            .unwrap_or(end);
        let mut to = now;
        let mut manage = false;
        let editable =
            self.model_tool.is_none() && self.controls.current.is_none() && self.draft.is_none();
        let pause = if self.doc.deferred.is_empty() {
            "Пауза построения".to_owned()
        } else {
            format!("Отложено тел · {}", self.doc.deferred.len())
        };
        let mut action = None;
        let mut step = |ui: &mut Ui, to: &mut usize| {
            let base = ui.selectable_label(now == 0, "Основа");
            history_context(&base, build::BuildEvent::Base(spec.model_id), &mut action);
            if base.clicked() {
                if !side {
                    ui.close_menu();
                }
                *to = 0;
            }
            for (n, s) in order.iter().enumerate() {
                let title = match *s {
                    Stage::Feature(j) => spec.features[j].name().to_owned(),
                    Stage::Detail(j) => spec.details[j].title(),
                };
                let row = ui.selectable_label(
                    n + 1 == now,
                    format!("#{} · {}", s.id(spec), spec.display_step(s.id(spec), title)),
                );
                let key = [spec.model_id, s.id(spec)];
                history_context(&row, build::BuildEvent::Operation(key), &mut action);
                if row.clicked() {
                    *to = n + 1;
                    if !side {
                        ui.close_menu();
                    }
                }
            }
        };
        ui.add_enabled_ui(editable, |ui| {
            let compact = side || ui.available_width() < 630.;
            ui.horizontal(|ui| {
                if !compact {
                    ui.strong("Операции");
                }
                for (title, p, hint) in [
                    ("|<", 0, "К основе"),
                    ("<", now.saturating_sub(1), "На шаг назад"),
                    (">", (now + 1).min(end), "На шаг вперёд"),
                    (">|", end, "В конец истории"),
                ] {
                    if ui
                        .add_enabled(now != p, Button::new(title))
                        .on_hover_text(hint)
                        .clicked()
                    {
                        to = p;
                    }
                }

                if !compact {
                    ui.add(Slider::new(&mut to, 0..=end).show_value(false))
                        .on_hover_text("Позиция вставки в истории выбранного тела");
                }
                ui.label(format!("{to} / {end}"));
                if !compact {
                    ui.menu_button("К шагу", |ui| {
                        ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                            ui.vertical(|ui| {
                                step(ui, &mut to);
                            });
                        });
                    });
                    manage = ui.small_button("Порядок и группы…").clicked();
                    if now != end {
                        ui.colored_label(ui.colors().accent, &pause);
                    }
                }
            });
            if compact {
                ui.spacing_mut().slider_width = (ui.available_width() - 4.).max(40.);
                ui.add(Slider::new(&mut to, 0..=end).show_value(false))
                    .on_hover_text("Позиция вставки в истории выбранного тела");
                if side {
                    step(ui, &mut to);
                    manage = ui.small_button("Порядок и группы…").clicked();
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.menu_button("К шагу", |ui| {
                            ScrollArea::vertical()
                                .max_height(280.)
                                .show(ui, |ui| step(ui, &mut to));
                        });
                        manage = ui.small_button("Порядок и группы…").clicked();
                    });
                }
                if now != end {
                    ui.colored_label(ui.colors().accent, &pause);
                }
            }
        });
        if let Some(Roll::Edit(event)) = action {
            if let Err(e) = self.edit_event(event) {
                self.message = e.to_string();
            }
            return;
        }
        if manage {
            self.step_list = Some(StepList {
                owner: spec.model_id,
                revision: self.doc.revision,
                ..Default::default()
            });
        }
        if to != now
            && let Err(e) = self.roll_body(i, to)
        {
            self.message = e.to_string();
        }
    }
    pub(super) fn move_stage(&mut self, part: usize, id: u64, delta: isize) -> Result<()> {
        let spec = &self.doc.parts.get(part).ok_or("Нет тела")?.spec;
        let next = spec.reordered(id, delta)?;
        self.replace_part(part, next)
            .map_err(|e| format!("Не удалось переместить шаг #{id} · {e}").into())
    }
}
pub(super) fn arrows(
    ui: &mut Ui,
    index: usize,
    count: usize,
    id: u64,
    change: &mut Option<(u64, isize)>,
) {
    ui.push_id(id, |ui| {
        for (ok, label, delta, hint) in [
            (index > 0, "Раньше", -1, "Переместить раньше"),
            (index + 1 < count, "Позже", 1, "Переместить позже"),
        ] {
            if ui
                .add_enabled(ok, Button::new(label).small())
                .on_hover_text(hint)
                .clicked()
            {
                *change = Some((id, delta));
            }
        }
    });
}

// A command fragment is data. Import is restricted to local solid operations,
// never filesystem, script evaluation, plug-in or session commands.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recorded {
    #[serde(default)]
    id: u64,
    command: String,
    params: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    anchor: Option<model3::Link>,
    #[serde(default)]
    disabled: bool,
    #[serde(default)]
    name: String,
    #[serde(default)]
    group: String,
}
impl Profile {
    fn record_steps(&self, ids: &std::collections::BTreeSet<u64>) -> Result<String> {
        if ids.is_empty() {
            return Err("Отметьте операции тел".into());
        }
        let mut rows = Vec::new();
        for step in self.order() {
            let id = step.id(self);
            if !ids.contains(&id) {
                continue;
            }
            if let Stage::Detail(k) = step
                && let Kind::Model(op) = &self.details[k].kind
                && op.recordable()
            {
                let [name, group] = self.stage_labels.get(&id).cloned().unwrap_or_default();
                rows.push(Recorded {
                    id,
                    command: format!("solid.{}", op.key),
                    params: op.args.clone(),
                    anchor: op.anchor.clone(),
                    disabled: self.details[k].disabled,
                    name,
                    group,
                });
            } else {
                return Err(
                    format!("Шаг #{id} нельзя перенести без его исходной геометрии").into(),
                );
            }
        }
        if rows.len() != ids.len() {
            return Err("Операция удалена".into());
        }
        Ok(serde_json::to_string_pretty(&rows)?)
    }
    fn replay_steps(&self, text: &str, delta: [f64; 3], replace: Option<u64>) -> Result<Self> {
        if text.len() > 1_000_000 || delta.iter().any(|d| !d.is_finite() || d.abs() > 1e8) {
            return Err("Проверьте размер записи и смещение".into());
        }
        let rows: Vec<Recorded> = serde_json::from_str(text)?;
        if rows.is_empty() || rows.len() > 128 || replace.is_some() && rows.len() != 1 {
            return Err("Для замены нужен один шаг. Для вставки укажите от 1 до 128 шагов".into());
        }
        let mut next = self.clone();
        let mut ids = std::collections::BTreeMap::new();
        for row in rows {
            let mut op = model3::Op::recorded(&row.command, row.params, row.anchor, delta)?;
            if let Some(parent) = op.anchor.as_mut() {
                if let Some(before) = parent.predecessor {
                    // References inside a copied selection point to its new steps.
                    // An outside support is rebound at the insertion position,
                    // then validated on the actual B-rep by on_stage.
                    parent.predecessor = ids.get(&before).copied().or_else(|| {
                        if let Some(target) = replace {
                            let mut p = next.clone();
                            p.resume_at = Some(target);
                            p.last_active()
                        } else {
                            next.last_active()
                        }
                    });
                }
            }
            if let Some(id) = replace {
                let d = next
                    .details
                    .iter_mut()
                    .find(|d| d.id == id)
                    .ok_or("Для замены выберите операцию тела")?;
                if !matches!(&d.kind,Kind::Model(old) if old.recordable()) {
                    return Err("Эта операция требует редактирования исходной геометрии".into());
                }
                d.kind = Kind::Model(op);
            } else {
                next.next_stage = next
                    .next_stage
                    .checked_add(1)
                    .ok_or("Нет свободного номера шага")?;
                let id = next.next_stage;
                if row.id != 0 && ids.insert(row.id, id).is_some() {
                    return Err("В записи повторяется номер шага".into());
                }
                if !row.name.is_empty() || !row.group.is_empty() {
                    next.stage_labels.insert(id, [row.name, row.group]);
                }
                next.insert_detail(Detail {
                    id,
                    kind: Kind::Model(op),
                    disabled: row.disabled,
                    after: 0,
                    expressions: Default::default(),
                });
            }
        }
        next.prepare_stages()?;
        // A hidden downstream failure must not be discovered only on resume.
        if next.resume_at.is_some() {
            let mut full = next.clone();
            full.resume_at = None;
            full.make()?;
        }
        Ok(next)
    }
}
enum Transfer {
    Copy,
    Paste,
    Replace,
}

#[derive(Default)]
pub(in crate::editor) struct StepList {
    owner: u64,
    revision: u64,
    selected: std::collections::BTreeSet<u64>,
    name: String,
    group: String,
    position: usize,
    delta: [f64; 3],
    error: String,
}
#[derive(Clone, Copy)]
enum Action {
    Rename,
    Group,
    Drop,
    RenameGroup,
    Ungroup,
    Move,
    MoveAndGroup,
}
impl Profile {
    pub(in crate::editor) fn display_step(&self, id: u64, default: String) -> String {
        let mut name = default;
        if let Some([custom, group]) = self.stage_labels.get(&id) {
            if !custom.is_empty() {
                name = custom.clone()
            }
            if !group.is_empty() {
                name = format!("{group} › {name}");
            }
        }
        let mut later = false;
        for q in self.order() {
            let key = q.id(self);
            later |= self.resume_at == Some(key);
            if key == id {
                if !self.stage_enabled(q) {
                    name = format!("[подавлено] {name}");
                }
                if later {
                    name = format!("[позже] {name}");
                }
                break;
            }
        }
        name
    }
    fn organize(&self, form: &StepList, action: Action) -> Result<Self> {
        let selected = &form.selected;
        let &first = selected.first().ok_or("Отметьте шаги")?;
        let mut next = self.clone();
        let name = form.group.trim();
        let previous = self.stage_labels.get(&first).map_or("", |s| s[1].as_str());
        let order = self.order();
        let (moved, mut rest): (Vec<_>, Vec<_>) = order
            .into_iter()
            .partition(|s| selected.contains(&s.id(self)));
        if moved.len() != selected.len() {
            return Err("Один из шагов уже удалён".into());
        }
        match action {
            Action::Rename => {
                if moved.len() != 1 {
                    return Err("Для переименования выберите один шаг".into());
                }
                next.stage_labels.entry(first).or_default()[0] = form.name.trim().to_owned();
            }
            Action::RenameGroup | Action::Ungroup => {
                if previous.is_empty()
                    || selected
                        .iter()
                        .any(|id| self.stage_labels.get(id).is_none_or(|a| a[1] != previous))
                {
                    return Err("Выберите шаги одной группы".into());
                }
                let replacement = if matches!(action, Action::Ungroup) {
                    ""
                } else {
                    if name.is_empty() || self.stage_labels.values().any(|a| a[1] == name) {
                        return Err("Введите свободное имя группы".into());
                    }
                    name
                };
                for pair in next.stage_labels.values_mut() {
                    if pair[1] == previous {
                        pair[1] = replacement.into();
                    }
                }
            }
            _ => {
                if !matches!(action, Action::Move) {
                    if name.is_empty() && matches!(action, Action::Group) {
                        return Err("Введите имя группы".into());
                    }
                    for &id in selected {
                        next.stage_labels.entry(id).or_default()[1] =
                            if matches!(action, Action::Drop) {
                                String::new()
                            } else {
                                name.into()
                            };
                    }
                }
                if matches!(action, Action::Move | Action::MoveAndGroup) {
                    if form.position > rest.len() {
                        return Err("Место вставки вне истории".into());
                    }
                    rest.splice(form.position..form.position, moved);
                    next = next.in_order(rest)?;
                    if next.resume_at.is_some() {
                        let mut full = next.clone();
                        full.resume_at = None;
                        full.make()?;
                    }
                }
            }
        }
        next.stage_labels
            .retain(|_, names| names.iter().any(|s| !s.is_empty()));
        Ok(next)
    }
}
impl Editor {
    pub(in crate::editor) fn step_window(&mut self, ctx: &Context) {
        let Some(mut f) = self.step_list.take() else {
            return;
        };
        let Some(i) = self.doc.selected else { return };
        let spec = &self.doc.parts[i].spec;
        if f.owner != spec.model_id || f.revision != self.doc.revision {
            return;
        }
        let mut open = true;
        let mut act = None;
        let mut transfer = None;
        Window::new("Порядок и группы").open(&mut open).default_width(420.).vscroll(true).show(ctx,|ui|{
            ui.strong(self.doc.name(i));
            let steps=spec.order();
            ScrollArea::vertical().id_salt("order-list").max_height(240.).show(ui,|ui|{
                for (n,&s) in steps.iter().enumerate(){
                    let id=s.id(spec);
                    let title=match s{Stage::Feature(k)=>spec.features[k].name().to_owned(),Stage::Detail(k)=>spec.details[k].title()};
                    let mut on=f.selected.contains(&id);
                    if ui.checkbox(&mut on,format!("{}  ·  #{id}    {}",n+1,spec.display_step(id,title))).changed(){
                        if on{f.selected.insert(id);}else{f.selected.remove(&id);}
                        if f.selected.len()==1{
                            [f.name,f.group]=spec.stage_labels.get(f.selected.first().unwrap()).cloned().unwrap_or_default();
                        }
                        f.error.clear();
                    }
                }
            });
            ui.collapsing("Копирование и запись команд",|ui|{
                ui.small("Отметьте операции тел. Вставка выполняется по шкале в координатах детали. Выдавливания из эскиза и операции с внешним инструментом не переносятся.");
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Копировать шаги").clicked(){transfer=Some(Transfer::Copy);}
                    if ui.add_enabled(!self.step_copy.is_empty(),Button::new("В буфер Windows")).clicked(){
                        ctx.copy_text(self.step_copy.clone());
                    }
                });
                ScrollArea::vertical().id_salt("step_copy_scroll").max_height(105.).auto_shrink([false,false]).show(ui,|ui|{
                    ui.add(TextEdit::multiline(&mut self.step_copy).desired_width(f32::INFINITY).desired_rows(5).code_editor().char_limit(1_000_000).hint_text("Список команд solid.* в формате JSON"));
                });
                ui.horizontal_wrapped(|ui|{
                    ui.label("Смещение, мм");
                    for (n,v) in ["X","Y","Z"].into_iter().zip(&mut f.delta){ui.label(n);ui.add(DragValue::new(v).speed(0.1));}
                });
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(!self.step_copy.is_empty(),Button::new("Вставить в историю")).clicked(){transfer=Some(Transfer::Paste);}
                    if ui.add_enabled(!self.step_copy.is_empty() && f.selected.len()==1,Button::new("Заменить шаг")).clicked(){transfer=Some(Transfer::Replace);}
                });
            });
            ui.horizontal_wrapped(|ui|{
                ui.add(TextEdit::singleline(&mut f.name).char_limit(80).hint_text("Имя операции"));
                if ui.add_enabled(f.selected.len()==1,Button::new("Переименовать шаг")).clicked(){act=Some(Action::Rename);}
            });
            ui.separator();
            ui.horizontal_wrapped(|ui|{
                ui.add(TextEdit::singleline(&mut f.group).char_limit(80).hint_text("Имя группы"));
                ui.menu_button("Группы",|ui|{
                    for name in spec.stage_labels.values().map(|a|&a[1]).filter(|s|!s.is_empty()).collect::<std::collections::BTreeSet<_>>(){
                        if ui.button(name).clicked(){f.group=name.clone();ui.close_menu();}
                    }
                });
            });
            ui.horizontal_wrapped(|ui|{
                for (label,a) in [("В группу",Action::Group),("Из группы",Action::Drop),("Переименовать группу",Action::RenameGroup),("Разгруппировать",Action::Ungroup)]{
                    if ui.button(label).clicked(){act=Some(a);}
                }
            });
            ui.separator();
            ui.add(Slider::new(&mut f.position,0..=steps.len().saturating_sub(f.selected.len())).text("Шагов перед вставкой"));
            ui.small("Номер позиции считается без отмеченных шагов. Порядок внутри выборки сохраняется.");
            ui.horizontal_wrapped(|ui|{
                if ui.button("Переместить").clicked(){act=Some(Action::Move);}
                if ui.button("Переместить и сменить группу").clicked(){act=Some(Action::MoveAndGroup);}
            });
            if !f.error.is_empty(){ui.colored_label(ui.colors().error,&f.error);}
        });
        if let Some(how) = transfer {
            if matches!(how, Transfer::Copy) {
                match spec.record_steps(&f.selected) {
                    Ok(text) => {
                        self.step_copy = text;
                        f.error.clear();
                    }
                    Err(err) => f.error = err.to_string(),
                }
            } else {
                let target = if matches!(how, Transfer::Replace) {
                    f.selected.first().copied()
                } else {
                    None
                };
                match spec
                    .replay_steps(&self.step_copy, f.delta, target)
                    .and_then(|p| self.replace_part(i, p))
                {
                    Ok(()) => {
                        f.revision = self.doc.revision;
                        f.error.clear();
                        f.selected.clear();
                    }
                    Err(e) => f.error = e.to_string(),
                }
            }
        } else if let Some(action) = act {
            let trial = spec.organize(&f, action);
            match trial.and_then(|p| self.replace_part(i, p)) {
                Ok(()) => {
                    f.revision = self.doc.revision;
                    f.error.clear();
                    f.selected.clear();
                }
                Err(e) => f.error = e.to_string(),
            }
        }
        if open {
            self.step_list = Some(f);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_translate_and_redefine_steps_at_cursor() {
        let d = File::restore(
            serde_json::from_str(include_str!("../../../../../examples/view3d.sldrcad")).unwrap(),
        )
        .unwrap();
        let mut spec = d.parts[0].spec.clone();
        let text = spec.record_steps(&[2, 1].into_iter().collect()).unwrap();
        spec.resume_at = Some(3);
        let mut q = spec.replay_steps(&text, [0., 15., 0.], None).unwrap();
        assert_eq!(
            q.details.iter().map(|d| d.id).collect::<Vec<_>>(),
            [1, 2, 5, 6, 3, 4]
        );
        let before = 48000. - 1200. * std::f64::consts::PI;
        assert!((q.clone().make().unwrap().volume - before).abs() < 1e-4);
        q.resume_at = None;
        let mut r: Vec<Recorded> = serde_json::from_str(&text).unwrap();
        r.truncate(1);
        r[0].params["diameter"] = serde_json::json!(4.);
        let changed = q
            .replay_steps(&serde_json::to_string(&r).unwrap(), [0.; 3], Some(1))
            .unwrap();
        assert_eq!(changed.details[0].id, 1);
        assert!(
            (changed.make().unwrap().volume
                - q.clone().make().unwrap().volume
                - 252. * std::f64::consts::PI)
                .abs()
                < 1e-4
        );
        assert!(q.replay_steps(&text, [0.; 3], Some(2)).is_err());
        assert!(
            q.replay_steps(&text.replace("solid.hole", "file.open"), [0.; 3], None)
                .is_err()
        );
        assert!(q.replay_steps("[]", [0.; 3], None).is_err());
    }
    #[test]
    fn move_steps_group_and_rename_roundtrip() {
        let mut d = File::restore(
            serde_json::from_str(include_str!("../../../../../examples/view3d.sldrcad")).unwrap(),
        )
        .unwrap();
        let mut form = StepList {
            selected: [1, 2].into_iter().collect(),
            position: 1,
            group: "Сверления".into(),
            ..Default::default()
        };
        let mut p = d.parts[0]
            .spec
            .organize(&form, Action::MoveAndGroup)
            .unwrap();
        assert_eq!(
            p.details.iter().map(|d| d.id).collect::<Vec<_>>(),
            [3, 1, 2, 4]
        );
        form.group = "Отверстия".into();
        p = p.organize(&form, Action::RenameGroup).unwrap();
        form.selected.remove(&2);
        form.name = "Левое".into();
        p = p.organize(&form, Action::Rename).unwrap();
        d.parts[0] = Rc::new(p.make().unwrap());
        let d = File::restore(serde_json::from_slice(&d.bytes().unwrap()).unwrap()).unwrap();
        let p = &d.parts[0].spec;
        assert_eq!(p.display_step(1, String::new()), "Отверстия › Левое");
        assert_eq!(p.stage_labels[&2][1], "Отверстия");
        let p = p.organize(&form, Action::Ungroup).unwrap();
        assert_eq!(p.display_step(1, String::new()), "Левое");
        assert!(!p.stage_labels.contains_key(&2));
        form.position = 10;
        assert!(p.organize(&form, Action::Move).is_err());
    }
}
