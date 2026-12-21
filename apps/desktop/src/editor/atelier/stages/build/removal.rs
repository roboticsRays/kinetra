//! Both the timeline and the browser use one preview for dependent deletions.
//! Expand all requested steps, rebuild at the end and restore the surviving
//! prefix. No state in the editor changes until the preview is accepted.
use super::*;

impl Profile {
    pub(super) fn sketch_consumers(&self, id: u64) -> Vec<BuildEvent> {
        let owner = self.model_id;
        let mut keys = vec![];
        if self.shared == Some(id)
            || self.pull.as_ref().and_then(|p| p.source) == Some(id)
            || self.book.as_ref().and_then(Book::live_source) == Some(id)
            || self.base.as_ref().is_some_and(|op| {
                op.chain_source() == Some(id) || op.section_sources().any(|k| k == id)
            })
        {
            keys.push(Base(owner));
        }
        for q in self.order() {
            let needs = match q {
                Stage::Feature(k) => {
                    let f = &self.features[k];
                    f.book.as_ref().and_then(Book::live_source) == Some(id)
                        || f.pull.as_ref().and_then(|p| p.source) == Some(id)
                }
                Stage::Detail(k) => {
                    matches!(&self.details[k].kind,Kind::Model(op) if op.chain_source()==Some(id)||op.section_sources().any(|k|k==id))
                }
            };
            if needs {
                keys.push(Operation([owner, q.id(self)]));
            }
        }
        keys
    }
    fn drop_stages(&mut self, keys: &BTreeSet<BuildEvent>) -> Result<bool> {
        let id = self.model_id;
        let mut changed = false;
        for q in self.order().into_iter().rev() {
            let step = q.id(self);
            if !keys.contains(&Operation([id, step])) {
                continue;
            }
            changed = true;
            match q {
                Stage::Feature(i) => self.remove_feature_at(i)?,
                Stage::Detail(i) => {
                    self.before_remove(step);
                    self.details.remove(i);
                }
            }
            self.stage_labels.remove(&step);
        }
        for k in (0..self.component.mates.len()).rev() {
            if keys.contains(&Mate(id, k)) {
                if let Some(pose) = self.component.mates[k].before {
                    self.component.pose = pose;
                    if let Some(next) = self.component.mates.get_mut(k + 1) {
                        next.before = Some(pose);
                    }
                }
                self.component.mates.remove(k);
                changed = true;
            }
        }
        if changed && self.component.source.is_some() {
            return Err("Для правки операции сначала отсоедините внешний компонент".into());
        }
        Ok(changed)
    }
}

impl Document {
    pub(super) fn restore_output_order(&mut self) -> Result<()> {
        if !self.deferred.is_empty() {
            // Suppressed splits still own their outputs. Put parked bodies
            // back into browser order so unlink checks every reference and
            // remaps every survivor. solve() parks the survivors again.
            self.collect_outputs()?;
            let order = std::mem::take(&mut self.views.paused_order);
            let rows = order
                .into_iter()
                .map(|id| {
                    self.parts
                        .iter()
                        .position(|p| p.spec.model_id == id)
                        .ok_or("Потерян компонент в истории сборки")
                })
                .collect::<std::result::Result<Vec<_>, _>>()?;
            self.reorder_parts(&rows)?;
        }
        Ok(())
    }

    fn expanded_deletion(&self, requested: &BTreeSet<BuildEvent>) -> BTreeSet<BuildEvent> {
        let mut set = requested.clone();
        let origins = self.split_origins();
        for &key in requested {
            if let Sketch(id) = key {
                for p in &self.parts {
                    set.extend(p.spec.sketch_consumers(id));
                }
            }
        }
        for p in &self.parts {
            let s = &p.spec;
            let id = s.model_id;
            if set.contains(&Base(id)) {
                set.extend(s.order().into_iter().map(|q| Operation([id, q.id(s)])));
                set.extend((0..s.component.mates.len()).map(|i| Mate(id, i)));
            }
        }
        // Repeats refer to a feature slot. Resolve them before removing
        // anything, including features added by a sketch cascade.
        for spec in self.all_specs() {
            for detail in &spec.details {
                if let Kind::Repeat { source, .. } = &detail.kind
                    && let Some(input) = spec.features.get(*source)
                    && set.contains(&Operation([spec.model_id, input.id]))
                {
                    set.insert(Operation([spec.model_id, detail.id]));
                }
            }
        }
        // Only plain, automatically generated outputs qualify for automatic
        // removal. Edited branches must be resolved separately by the user.
        for (id, origin) in origins {
            if set.contains(&Operation(origin)) {
                set.insert(Base(id));
            }
        }
        set
    }

    fn remove_events(
        &self,
        requested: &BTreeSet<BuildEvent>,
    ) -> Result<(Self, BTreeSet<BuildEvent>)> {
        let order = self.build_order();
        if requested.is_empty() || requested.iter().any(|k| !order.contains(k)) {
            return Err("Отметьте этапы для удаления".into());
        }
        let (at, n) = self.build_range();
        let at = at.ok_or("Верните указатели тел в конец или выберите этап сборки")?;
        let original = self.build_at(n)?;
        let mut d = original.clone();
        d.restore_output_order()?;
        let removed = d.expanded_deletion(requested);
        let floor = d.next_id();
        let selected = d.selected.map(|i| d.parts[i].spec.model_id);
        let mut outputs = Vec::new();
        let mut has_victims = false;
        for p in &d.parts {
            let id = p.spec.model_id;
            if !removed.contains(&Base(id)) {
                continue;
            }
            if let Some(origin) = p.spec.base.as_ref().and_then(|op| op.split_origin()) {
                if !removed.contains(&Operation(origin)) {
                    return Err("Зависимая часть удаляется вместе с разделением".into());
                }
                outputs.push(id);
            } else {
                if p.spec.component.source.is_some()
                    || d.views.uses_output(id)
                    || d.drawing.references_output(id)
                {
                    return Err(format!("Сначала отсоедините ссылки на B{id}").into());
                }
                has_victims = true;
            }
        }
        // Retire outputs before their owner so existing relationship checks
        // still see all supports, names, references and original row numbers.
        for id in outputs {
            d.retire_split(id)?;
        }
        let updates = removed
            .iter()
            .filter_map(|event| match *event {
                Operation([id, _]) | Mate(id, _) if !removed.contains(&Base(id)) => Some(id),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        for id in updates {
            let row = d
                .parts
                .iter()
                .position(|p| p.spec.model_id == id)
                .ok_or("Тело потеряно")?;
            let mut spec = d.parts[row].spec.clone();
            spec.drop_stages(&removed)?;
            let (i, _) = d.resize_splits(row, &mut spec, floor)?;
            d.parts[i] = Rc::new(spec.make()?);
        }
        d.sketches
            .retain(|s| !removed.contains(&Sketch(s.model_id)));
        d.views
            .supports
            .retain(|id, _| !removed.contains(&Sketch(*id)));
        for &key in removed.iter().rev() {
            if let Datum(i) = key {
                d.views.remove_support(i)?;
            }
        }
        if has_victims {
            let victims: Vec<usize> = d
                .parts
                .iter()
                .enumerate()
                .filter_map(|(i, p)| removed.contains(&Base(p.spec.model_id)).then_some(i))
                .collect();
            d.erase_bodies(&victims)?;
        }
        d.selected = selected
            .and_then(|id| d.parts.iter().position(|p| p.spec.model_id == id))
            .or_else(|| (0..d.parts.len()).rev().find(|i| !d.hidden.contains(i)));
        d.sync_sequence(&original);
        d.sync_after_removal(&original, &removed);
        d.solve_with_outputs(Some(floor))?;
        d.sync_sequence(&original);
        d.sync_after_removal(&original, &removed);
        d.check_build()?;
        // A newly generated part is not an extra history event. The marker
        // always sits after the surviving events that used to precede it.
        let position = order[..at].iter().filter(|e| !removed.contains(e)).count();
        let d = d.build_at(position)?;
        Ok((d, removed))
    }
}

impl Editor {
    pub(in crate::editor) fn preview_tree_removal(&mut self, step: Step) -> Result<bool> {
        let key = Operation(step);
        if self.doc.expanded_deletion(&BTreeSet::from([key])).len() == 1 {
            return Ok(false);
        }
        if !self.history_editable() {
            return Err("Завершите текущую команду перед удалением".into());
        }
        let row = self
            .doc
            .build_order()
            .iter()
            .position(|k| *k == key)
            .ok_or("Операция в истории не найдена")?;
        self.project.history = true;
        self.project.stage_preview = None;
        self.project.delete_rows = BTreeSet::from([row]);
        self.preview_deletion();
        self.message = if self.project.delete_preview.is_some() {
            "Проверьте зависимые объекты в окне истории"
        } else {
            "Удаление недоступно. Причина указана в окне истории"
        }
        .into();
        Ok(true)
    }
    pub(in crate::editor) fn deletion_menu(&mut self, ui: &mut Ui) {
        let mut prepare = false;
        ui.add_enabled_ui(self.history_editable(), |ui| {
            ui.menu_button("Удалить…", |ui| {
                ui.set_width(390.);
                let (names, _) = self.event_names();
                let order = self.doc.build_order();
                ui.small("У эскиза будут удалены и его операции.");
                let rows = &mut self.project.delete_rows;
                event_list(ui, "delete_stages", order.len()).show(ui, |ui| {
                    for (i, key) in order.iter().enumerate() {
                        let Some(name) = names.get(key) else { continue };
                        let mut checked = rows.contains(&i);
                        if ui
                            .checkbox(&mut checked, format!("{} · {name}", i + 1))
                            .changed()
                        {
                            if checked {
                                rows.insert(i);
                            } else {
                                rows.remove(&i);
                            }
                            self.project.delete_preview = None;
                            self.project.impact = None;
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!rows.is_empty(), Button::new("Проверить удаление"))
                        .clicked()
                    {
                        prepare = true;
                        ui.close_menu();
                    }
                    if ui.button("Снять все").clicked() {
                        rows.clear();
                        self.project.delete_preview = None;
                        self.project.impact = None;
                    }
                });
            });
        });
        if prepare {
            self.preview_deletion();
        }
    }
    pub(super) fn preview_deletion(&mut self) {
        self.project.delete_preview = None;
        let order = self.doc.build_order();
        let wanted = self
            .project
            .delete_rows
            .iter()
            .filter_map(|&i| order.get(i).copied())
            .collect::<BTreeSet<_>>();
        let result = if wanted.len() != self.project.delete_rows.len() {
            Err("Список этапов изменён".into())
        } else {
            self.doc.remove_events(&wanted)
        };
        let text = match result {
            Err(e) => format!("Удаление недоступно · {e}"),
            Ok((next, removed)) => {
                let (names, _) = self.event_names();
                let mut lines = vec![format!("Будет удалено · выбранных этапов {}", wanted.len())];
                for (i, k) in order.iter().enumerate() {
                    if removed.contains(k) {
                        let reason = if wanted.contains(k) {
                            ""
                        } else {
                            " · вместе с источником"
                        };
                        if let Some(name) = names.get(k) {
                            lines.push(format!("{} · {name}{reason}", i + 1));
                        }
                    }
                }
                let after = next
                    .all_specs()
                    .map(|p| p.model_id)
                    .collect::<BTreeSet<_>>();
                let before = self
                    .doc
                    .all_specs()
                    .map(|p| p.model_id)
                    .collect::<BTreeSet<_>>();
                for id in before.difference(&after) {
                    lines.push(format!("Удалится тело B{id}"));
                }
                for id in after.difference(&before) {
                    lines.push(format!("Появится тело B{id}"));
                }
                lines.push(format!(
                    "После перестроения · этапов {} · тел во всей модели {}",
                    next.build_range().1,
                    after.len()
                ));
                self.project.delete_preview = Some((self.doc.revision, Box::new(next)));
                lines.join("\n")
            }
        };
        self.project.impact = Some(text);
    }
    pub(in crate::editor) fn confirm_deletion(&mut self) {
        let Some((revision, doc)) = self.project.delete_preview.take() else {
            return;
        };
        if self.doc.revision != revision || !self.history_editable() {
            self.project.impact = Some("Модель или режим изменились. Повторите проверку.".into());
            return;
        }
        self.change(*doc);
        if self.doc.revision != revision {
            self.message = "Этапы удалены. Ctrl+Z отменяет всю операцию.".into();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn load() -> Result<Document> {
        File::load(&home::sample_path("view3d-cascade-before.sldrcad"))
    }
    fn volumes(d: &Document) -> Vec<i32> {
        let mut v = d
            .parts
            .iter()
            .map(|p| p.volume.round() as i32)
            .collect::<Vec<_>>();
        v.sort();
        v
    }
    #[test]
    fn cascade_delete_follows_reference_for_all_markers_and_survives_reload() -> Result<()> {
        for reordered in [false, true] {
            let mut d = load()?;
            if reordered {
                d.reorder_parts(&[3, 1, 2, 0])?;
            }
            for pos in 0..=5 {
                let held = d.build_at(pos)?;
                let saved = held.bytes()?;
                for (keys, gone, expected) in [
                    (vec![Sketch(2)], vec![2, 3], vec![2000, 2000, 4000]),
                    (vec![Sketch(5)], vec![4, 5], vec![1000, 2400, 4600]),
                    (vec![Sketch(2), Sketch(5)], vec![2, 3, 4, 5], vec![8000]),
                    (vec![Operation([1, 1])], vec![3], vec![2000, 2000, 4000]),
                ] {
                    let selected = keys.into_iter().collect();
                    let (next, loss) = held.remove_events(&selected)?;
                    let order = held.build_order();
                    assert_eq!(
                        order
                            .iter()
                            .enumerate()
                            .filter_map(|(i, k)| loss.contains(k).then_some(i + 1))
                            .collect::<Vec<_>>(),
                        gone
                    );
                    let cursor = pos - gone.iter().filter(|&&i| i <= pos).count();
                    assert_eq!(next.build_range(), (Some(cursor), 5 - gone.len()));
                    let reopened = File::restore(serde_json::from_slice(&next.bytes()?)?)?;
                    assert_eq!(reopened.build_range(), next.build_range());
                    let full = reopened.build_at(next.build_range().1)?;
                    assert_eq!(volumes(&full), expected);
                    assert_eq!(held.bytes()?, saved);
                    if !reordered
                        && pos == 5
                        && let Some(dir) = std::env::var_os("SOLIDARCAD_DELETION_FIXTURES")
                    {
                        let name = format!(
                            "view3d-delete-{}.sldrcad",
                            gone.iter().map(|n| n.to_string()).collect::<String>()
                        );
                        std::fs::write(std::path::Path::new(&dir).join(name), next.bytes()?)?;
                    }
                }
            }
        }
        Ok(())
    }
    #[test]
    fn cascade_preview_cancel_protection_and_one_undo_redo() -> Result<()> {
        let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
        e.doc = load()?;
        let original = e.doc.bytes()?;
        e.project.delete_rows.extend([1, 3]);
        e.preview_deletion();
        assert_eq!(e.doc.bytes()?, original);
        assert!(e.undo.is_empty());
        assert!(
            e.project
                .impact
                .as_ref()
                .unwrap()
                .contains("Удалится тело B6")
        );
        e.confirm_deletion();
        assert_eq!(e.undo.len(), 1);
        assert_eq!(volumes(&e.doc), [8000]);
        assert!(e.doc.sketches.is_empty());
        e.travel(false);
        assert_eq!(volumes(&e.doc), [1000, 2000, 2400, 2600]);
        e.travel(true);
        assert_eq!(volumes(&e.doc), [8000]);
        e.travel(false);
        e.doc.views.items.insert(3, (7, true));
        let before = e.doc.bytes()?;
        e.project.delete_rows.insert(1);
        e.preview_deletion();
        assert!(e.project.delete_preview.is_none());
        e.confirm_deletion();
        assert_eq!(e.doc.bytes()?, before);
        assert!(e.undo.is_empty());
        Ok(())
    }
    #[test]
    fn deletion_respects_held_plane_dependencies_and_pose_of_a_removed_mate() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-datum-marker.sldrcad"))?;
        assert!(d.remove_events(&BTreeSet::from([Datum(0)])).is_err());
        let (next, _) = d.remove_events(&BTreeSet::from([Sketch(2)]))?;
        assert_eq!(next.build_range(), (Some(2), 3));
        assert_eq!(volumes(&next.build_at(3)?), [25600]);
        let mut d = File::load(&home::sample_path("view3d-mates-result.sldrcad"))?;
        let mut p = d.parts[1].spec.clone();
        let mut before = assembly::Pose::default();
        before.t[0] = 62.;
        p.component.mates[0].before = Some(before);
        d.parts[1] = Rc::new(p.make()?);
        d.reorder_parts(&[1, 0])?;
        for at in [0, 2, 3] {
            let held = d.build_at(at)?;
            let (next, _) = held.remove_events(&BTreeSet::from([Mate(2, 0)]))?;
            assert_eq!(next.build_range(), (Some(at.min(2)), 2));
            let full = next.build_at(2)?;
            let c = &full
                .parts
                .iter()
                .find(|p| p.spec.model_id == 2)
                .unwrap()
                .spec
                .component;
            assert!(c.mates.is_empty());
            assert!(c.pose == before);
        }
        Ok(())
    }
    #[test]
    fn deletion_of_source_with_modified_output_or_after_switch_is_refused() -> Result<()> {
        let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
        e.doc = load()?;
        e.project.delete_rows.insert(1);
        e.preview_deletion();
        assert!(e.project.delete_preview.is_some());
        e.roll_build(2)?;
        assert!(e.project.delete_preview.is_none());
        e.confirm_deletion();
        assert_eq!(e.doc.build_range(), (Some(2), 5));
        assert_eq!(e.undo.len(), 1);
        let mut d = e.doc.build_at(5)?;
        let mut p = d.parts[1].spec.clone();
        p.component.name = "Отдельная деталь".into();
        d.parts[1] = Rc::new(p.make()?);
        let original = d.bytes()?;
        assert!(d.remove_events(&BTreeSet::from([Sketch(2)])).is_err());
        assert_eq!(original, d.bytes()?);
        Ok(())
    }
    #[test]
    fn tree_removal_of_parked_split_preserves_marker_siblings_and_undo() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-folders.sldrcad"))?;
        for at in 1..=5 {
            for k in 0..=1 {
                let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
                e.doc = d
                    .build_at(at)?
                    .suppress_events(&BTreeSet::from([2, 4]), Some(true))?
                    .unwrap();
                let saved = e.doc.bytes()?;
                e.project.delete_rows.insert(0);
                e.detail_action(0, k, true)?;
                let row = 2 + 2 * k;
                assert!(e.project.history);
                assert_eq!(e.project.delete_rows, BTreeSet::from([row]));
                assert_eq!(e.doc.bytes()?, saved);
                assert!(e.undo.is_empty());
                assert!(e.project.delete_preview.is_some(), "{:?}", e.project.impact);
                assert_eq!(
                    e.project
                        .impact
                        .as_ref()
                        .unwrap()
                        .matches("Удалится тело B")
                        .count(),
                    2 - k
                );
                e.confirm_deletion();
                assert_eq!(e.undo.len(), 1);
                assert_eq!(e.doc.build_range(), (Some(at - usize::from(at > row)), 4));
                assert_eq!(volumes(&e.doc), [8000]);
                assert_eq!(e.doc.deferred.len(), k + 1);
                let bytes = e.doc.bytes()?;
                let reopened = File::restore(serde_json::from_slice(&bytes)?)?;
                let full = reopened.build_at(4)?;
                let on = full
                    .suppress_events(&BTreeSet::from([3 - k]), Some(false))?
                    .unwrap();
                if at == 3
                    && let Some(dir) = std::env::var_os("SUPPRESS_EXAMPLE")
                {
                    let dir = std::path::PathBuf::from(dir);
                    std::fs::write(dir.join(format!("removed-{row}.sldrcad")), &bytes)?;
                    std::fs::write(dir.join(format!("resumed-{row}.sldrcad")), on.bytes()?)?;
                }
                assert_eq!(
                    volumes(&on),
                    if k == 0 {
                        [2000, 2000, 4000]
                    } else {
                        [1000, 2400, 4600]
                    }
                );
                assert_eq!(volumes(&on).iter().sum::<i32>(), 8000);
                e.travel(false);
                assert_eq!(e.doc.bytes()?, saved);
                e.travel(true);
                assert_eq!(e.doc.bytes()?, bytes);
            }
        }
        Ok(())
    }
    #[test]
    fn tree_repeat_removal_previews_sources_and_remaps_only_survivors() -> Result<()> {
        for slot in 0..=1 {
            let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
            e.doc = File::load(&home::sample_path("pattern.sldrcad"))?;
            let saved = e.doc.bytes()?;
            e.revise(0, slot, true)?;
            assert_eq!(e.doc.bytes()?, saved);
            assert!(e.project.delete_preview.is_some(), "{:?}", e.project.impact);
            assert_eq!(
                e.project
                    .impact
                    .as_ref()
                    .unwrap()
                    .matches("вместе с источником")
                    .count(),
                1
            );
            e.confirm_deletion();
            let p = &e.doc.parts[0].spec;
            assert_eq!(p.features.len(), 1);
            assert_eq!(p.details.len(), 2);
            assert!(matches!(p.details[1].kind, Kind::Repeat { source: 0, .. }));
            assert_eq!(p.details[1].after, 1);
            assert_eq!(e.doc.build_range(), (Some(4), 4));
            e.detail_action(0, 1, true)?;
            assert_eq!(e.doc.parts[0].spec.details.len(), 1);
            assert!(e.project.delete_preview.is_none());
            e.travel(false);
            e.travel(false);
            assert_eq!(e.doc.bytes()?, saved);
        }
        Ok(())
    }
    #[test]
    fn tree_split_deletion_refuses_stale_preview_and_modified_parked_output() -> Result<()> {
        let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
        e.doc = load()?;
        e.detail_action(0, 0, true)?;
        assert!(e.project.delete_preview.is_some());
        e.doc.revision += 1;
        e.confirm_deletion();
        assert!(e.undo.is_empty());
        assert_eq!(e.doc.parts.len(), 4);
        e.doc = e
            .doc
            .suppress_events(&BTreeSet::from([2, 4]), Some(true))?
            .unwrap();
        let mut p = e.doc.deferred[0].0.spec.clone();
        let origin = p.base.as_ref().unwrap().split_origin().unwrap();
        p.component.name = "Правка".into();
        e.doc.deferred[0].0 = Rc::new(p.make()?);
        let saved = e.doc.bytes()?;
        assert!(e.preview_tree_removal(origin)?);
        assert!(e.project.delete_preview.is_none());
        e.confirm_deletion();
        assert_eq!(e.doc.bytes()?, saved);
        assert!(e.undo.is_empty());
        Ok(())
    }
}
