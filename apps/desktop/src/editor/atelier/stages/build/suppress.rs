//! One history change for a set of operations and mates, including parked rows.
use super::*;

impl Build {
    pub(in crate::editor) fn has_planar_pairs(&self) -> bool {
        self.rest.values().any(|r| r.mates.iter().any(|(_, m)| m.is_planar()))
    }
    pub(in crate::editor) fn has_spherical_pairs(&self) -> bool {
        self.rest.values().any(|r| r.mates.iter().any(|(_, m)| m.is_spherical()))
    }
    pub(in crate::editor) fn has_screw_pairs(&self) -> bool {
        self.rest.values().any(|r| r.mates.iter().any(|(_, m)| m.is_screw()))
    }
    pub(in crate::editor) fn has_cylindrical_pairs(&self) -> bool {
        self.rest.values().any(|r| r.mates.iter().any(|(_, m)| m.is_cylindrical()))
    }
    pub(in crate::editor) fn has_joint_limits(&self) -> bool {
        self.rest.values().any(|r| r.mates.iter().any(|(_, m)| m.has_limits()))
    }
    pub(in crate::editor) fn has_joint_metadata(&self)->bool {
        self.rest.values().any(|r|r.mates.iter().any(|(_,m)|!m.info.empty()))
    }
    pub(in crate::editor) fn has_kinematic_pairs(&self) -> bool {
        self.rest
            .values()
            .any(|r| r.mates.iter().any(|(_, m)| m.is_pair()))
    }
    pub(in crate::editor) fn has_disabled_mates(&self) -> bool {
        self.rest
            .values()
            .any(|r| r.mates.iter().any(|(_, m)| m.disabled))
    }
    fn operation_groups(&self, order: &[BuildEvent]) -> Result<BTreeMap<u64, BTreeSet<usize>>> {
        let mut rows = BTreeMap::<u64, BTreeSet<usize>>::new();
        let indices = order
            .iter()
            .enumerate()
            .filter(|(_, key)| matches!(key, Operation(_) | Mate(..)))
            .map(|(i, k)| (*k, i))
            .collect::<BTreeMap<_, _>>();
        for (&id, group) in &self.folders {
            for ancestor in folders::path(&self.folders, Some(id))? {
                rows.entry(ancestor)
                    .or_default()
                    .extend(group.entries.iter().filter_map(|k| indices.get(k).copied()));
            }
        }
        Ok(rows)
    }
}
impl Document {
    fn suppression_states(&self) -> BTreeMap<BuildEvent, bool> {
        let mut states = BTreeMap::new();
        for p in self.all_specs() {
            let id = p.model_id;
            for step in p.order() {
                states.insert(Operation([id, step.id(p)]), !p.stage_enabled(step));
            }
            let rest = self
                .views
                .build
                .rest
                .get(&id)
                .into_iter()
                .flat_map(|r| r.mates.iter().map(|(_, m)| m));
            for (j, m) in p.component.mates.iter().chain(rest).enumerate() {
                states.insert(Mate(id, j), m.disabled);
            }
        }
        states
    }
    pub(super) fn suppress_events(
        &self,
        rows: &BTreeSet<usize>,
        value: Option<bool>,
    ) -> Result<Option<Self>> {
        let order = self.build_order();
        let (at, n) = self.build_range();
        let at = at.ok_or("Сначала выберите этап общей истории")?;
        if rows.is_empty() {
            return Err("Отметьте операции или сопряжения".into());
        }
        let states = self.suppression_states();
        let mut selected = BTreeMap::new();
        for &i in rows {
            let key = *order.get(i).ok_or("Этап не найден")?;
            let old = *states
                .get(&key)
                .ok_or("Можно подавлять только операции и сопряжения")?;
            selected.insert(key, old);
        }
        // A mixed selection is suppressed as a whole. Toggle back only
        // when all the selected operations were already disabled.
        let want = value.unwrap_or_else(|| selected.values().any(|v| !v));
        selected.retain(|_, old| *old != want);
        if selected.is_empty() {
            return Ok(None);
        }
        let original = self.build_at(n)?;
        let mut d = original.clone();
        d.restore_output_order()?;
        let floor = d.next_id();
        // Changes to a preceding operation can add/remove split results.
        // Look up each owner again by stable ID after resizing a sibling.
        let owners = selected
            .keys()
            .filter_map(|k| match *k {
                Operation([id, _]) | Mate(id, _) => Some(id),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        for id in owners {
            let row = d
                .parts
                .iter()
                .position(|p| p.spec.model_id == id)
                .ok_or("Потерян владелец операции")?;
            let mut s = d.parts[row].spec.clone();
            for q in s.order() {
                if selected.remove(&Operation([id, q.id(&s)])).is_none() {
                    continue;
                }
                match q {
                    Stage::Feature(k) if want => s.suppressed.push(k),
                    Stage::Feature(k) => s.suppressed.retain(|&i| i != k),
                    Stage::Detail(k) => s.details[k].disabled = want,
                }
            }
            for (j, m) in s.component.mates.iter_mut().enumerate() {
                if selected.remove(&Mate(id, j)).is_some() {
                    m.disabled = want;
                }
            }
            if s != d.parts[row].spec {
                let depends_on_suppressed = |detail: &Kind| {
                    let Kind::Repeat { source, .. } = detail else {
                        return false;
                    };
                    s.suppressed.contains(source)
                };
                if s.details
                    .iter()
                    .any(|d| !d.disabled && depends_on_suppressed(&d.kind))
                {
                    return Err(format!(
                        "B{id} · подавите зависимый массив или зеркало вместе с источником"
                    )
                    .into());
                }
                let (row, _) = d.resize_splits(row, &mut s, floor)?;
                d.parts[row] = Rc::new(s.make().map_err(|e| format!("B{id} · {e}"))?);
            }
        }
        if !selected.is_empty() {
            return Err("Этап потерян при восстановлении истории".into());
        }
        d.sync_sequence(&original);
        d.sync_build(&original);
        d.solve_with_outputs(Some(floor))?;
        d.sync_sequence(&original);
        d.sync_build(&original);
        d.check_build()?;
        if d.build_order() != order {
            return Err("Изменился состав этапов".into());
        }
        let next = d.build_at(at)?;
        if next.build_range() != (Some(at), n) || next.build_order() != order {
            return Err("Не удалось восстановить положение указателя".into());
        }
        Ok(Some(next))
    }
}
impl Editor {
    // Route the small buttons on the body rows through the same full
    // rebuild as multi-selection. A per-body rollback has no assembly
    // cursor, so it still uses the local editor and preserves that cursor.
    pub(in crate::editor) fn toggle_history_step(&mut self, step: Step) -> Result<bool> {
        if self.doc.build_range().0.is_none() || step.contains(&0) {
            return Ok(false);
        }
        let row = self
            .doc
            .build_order()
            .iter()
            .position(|k| *k == Operation(step))
            .ok_or("Операция в истории не найдена")?;
        let next = self
            .doc
            .suppress_events(&BTreeSet::from([row]), None)?
            .ok_or("Состояние операции не изменилось")?;
        let revision = self.doc.revision;
        self.change(next);
        if self.doc.revision == revision {
            return Err(self.message.clone().into());
        }
        self.message = "Состояние операции обновлено".into();
        Ok(true)
    }
    pub(in crate::editor) fn suppress_menu(&mut self, ui: &mut Ui) {
        let mut request = None;
        ui.menu_button("Подавить", |ui| {
            ui.set_width(390.);
            let order = self.doc.build_order();
            let (names, _) = self.event_names();
            let (at, _) = self.doc.build_range();
            let states = self.doc.suppression_states();
            let groups = self
                .doc
                .views
                .build
                .operation_groups(&order)
                .unwrap_or_default();
            let rows = &mut self.project.suppress_rows;
            ui.small("Только операции и сопряжения. Выбор папки включает вложенные операции.");
            event_list(ui, "suppress_stages", states.len() + groups.len()).show(ui, |ui| {
                for (&id, members) in &groups {
                    if members.is_empty() {
                        continue;
                    }
                    let mut all = members.is_subset(rows);
                    let name = folders::caption(&self.doc.views.build.folders, id);
                    let count = members.intersection(rows).count();
                    if ui
                        .checkbox(
                            &mut all,
                            format!("Папка · {name} · {count}/{}", members.len()),
                        )
                        .changed()
                    {
                        if all {
                            rows.extend(members)
                        } else {
                            rows.retain(|k| !members.contains(k))
                        }
                    }
                }
                for (i, key) in order.iter().enumerate() {
                    if !states.contains_key(key) {
                        continue;
                    }
                    let mut checked = rows.contains(&i);
                    let after = if at.is_some_and(|k| i >= k) {
                        " · отложено"
                    } else {
                        ""
                    };
                    if ui
                        .checkbox(&mut checked, format!("{} · {}{after}", i + 1, names[key]))
                        .changed()
                    {
                        if checked {
                            rows.insert(i);
                        } else {
                            rows.remove(&i);
                        }
                    }
                }
                if states.is_empty() {
                    ui.label("Нет операций или сопряжений");
                }
            });
            ui.separator();
            ui.small("Переключить подавляет весь выбор. Если все уже подавлены, включает их.");
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [
                    ("Подавить", Some(true)),
                    ("Включить", Some(false)),
                    ("Переключить", None),
                ] {
                    if ui
                        .add_enabled(!rows.is_empty(), Button::new(label))
                        .clicked()
                    {
                        request = Some(value);
                        ui.close_menu();
                    }
                }
                if ui.button("Снять все").clicked() {
                    rows.clear();
                }
            });
        });
        if let Some(value) = request {
            let change = self.doc.suppress_events(&self.project.suppress_rows, value);
            self.project.delete_preview = None;
            self.project.impact = None;
            match change {
                Ok(Some(next)) => {
                    let rev = self.doc.revision;
                    self.change(next);
                    if rev != self.doc.revision {
                        self.message = "Состояние операций обновлено".into();
                        self.nav.build_mode = true;
                    }
                }
                Ok(None) => {
                    self.project.impact = Some("У выбранных этапов уже задано это состояние".into())
                }
                Err(e) => self.project.impact = Some(format!("Состояние не изменено · {e}")),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn suppress(d: &Document, rows: &[usize], val: Option<bool>) -> Result<Document> {
        d.suppress_events(&rows.iter().copied().collect(), val)?
            .ok_or_else(|| "Ожидалось изменение".into())
    }
    fn save(d: &Document, name: &str) -> Result<Document> {
        let bytes = d.bytes()?;
        if let Some(dir) = std::env::var_os("SUPPRESS_EXAMPLE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("view3d-suppress-{name}.sldrcad")),
                &bytes,
            )?;
        }
        let loaded = File::restore(serde_json::from_slice(&bytes)?)?;
        assert_eq!(loaded.build_range(), d.build_range());
        assert_eq!(loaded.suppression_states(), d.suppression_states());
        assert!(loaded.build_order() == d.build_order());
        Ok(loaded)
    }
    #[test]
    fn suppress_history_folder_selection_survives_rollback_and_reopen() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-folders.sldrcad"))?;
        let groups = d.views.build.operation_groups(&d.build_order())?;
        assert_eq!(groups[&1], BTreeSet::from([2, 4]));
        assert_eq!(groups[&2], BTreeSet::from([4]));
        let initial = d.bytes()?;
        let first = suppress(&d, &[4], Some(true))?;
        let first = save(&first, "future")?;
        assert_eq!(first.parts.len(), 3);
        let s = &first.parts[0].spec;
        assert_eq!(
            s.display_step(2, "Разделение".into()),
            "[позже] [подавлено] Разделение"
        );
        assert_eq!(s.display_step(1, "Разделение".into()), "Разделение");
        assert!(first.suppress_events(&groups[&2], Some(true))?.is_none());
        let full = save(&first.build_at(5)?, "last")?;
        assert_eq!(full.parts.len(), 3);
        let all = suppress(&full, &[4, 2], None)?;
        let all = save(&all, "mixed")?;
        assert_eq!(all.parts.len(), 1);
        assert_eq!(all.deferred.len(), 3);
        assert_eq!(all.suppression_states().values().filter(|v| **v).count(), 2);
        let enabled = save(&suppress(&all, &[2, 4], None)?, "on")?;
        assert_eq!(enabled.parts.len(), 4);
        for at in 0..=5 {
            let original = d.build_at(at)?;
            let disabled = suppress(&original, &[2, 4], Some(true))?;
            assert_eq!(disabled.parts.len(), usize::from(at > 0));
            let restored = suppress(&disabled, &[2, 4], Some(false))?;
            assert_eq!(restored.parts.len(), original.parts.len());
            assert_eq!(restored.build_range(), (Some(at), 5));
            assert!(restored.views.build.folders == original.views.build.folders);
            let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
            e.doc = original.clone();
            e.change(disabled);
            assert_eq!(e.undo.len(), 1);
            let bytes = e.doc.bytes()?;
            e.travel(false);
            assert_eq!(e.doc.bytes()?, original.bytes()?);
            e.travel(true);
            assert_eq!(e.doc.bytes()?, bytes);
        }
        for rows in [vec![], vec![1, 2], vec![2, 6]] {
            assert!(suppress(&d, &rows, None).is_err());
        }
        assert_eq!(d.bytes()?, initial);
        Ok(())
    }
    #[test]
    fn suppress_history_mates_keep_their_state_across_the_marker() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-mates-result.sldrcad"))?;
        let order = d.build_order();
        let rows = order
            .iter()
            .enumerate()
            .filter_map(|(i, k)| matches!(k, Mate(..)).then_some(i))
            .collect::<Vec<_>>();
        assert!(!rows.is_empty());
        for pos in [0, order.len()] {
            let original = d.build_at(pos)?;
            let off = suppress(&original, &rows, None)?;
            assert_eq!(off.file_format(), "solidarcad.sketch/31");
            let off = save(&off, &format!("mates-{pos}"))?;
            for &i in &rows {
                assert!(off.inspect_event(order[i], "Связь")?.contains("Подавлено"));
            }
            let end = off.build_at(order.len())?;
            assert!(
                end.parts
                    .iter()
                    .flat_map(|p| &p.spec.component.mates)
                    .all(|m| m.disabled)
            );
            let on = suppress(&off, &rows, None)?;
            assert_ne!(on.file_format(), "solidarcad.sketch/31");
            let loaded = on.build_at(order.len())?;
            assert_eq!(loaded.parts.len(), d.parts.len());
            for (p, q) in loaded.parts.iter().zip(&d.parts) {
                assert!(p.spec.component.pose == q.spec.component.pose);
            }
        }
        Ok(())
    }
    #[test]
    fn suppress_history_dependent_face_operations_are_edited_together() -> Result<()> {
        let d = File::load(&home::sample_path("face-demo.sldrcad"))?;
        let rows = d
            .build_order()
            .iter()
            .enumerate()
            .filter_map(|(i, k)| matches!(k, Operation(_)).then_some(i))
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        let initial = d.bytes()?;
        assert!(suppress(&d, &rows[..1], None).is_err());
        assert_eq!(d.bytes()?, initial);
        let both = save(&suppress(&d, &rows, None)?, "face")?;
        assert!((both.parts[0].volume - 40000.).abs() < 1e-4);
        let on = suppress(&both, &rows, None)?;
        assert!((on.parts[0].volume - d.parts[0].volume).abs() < 1e-4);
        Ok(())
    }

    #[test]
    fn history_row_reactivates_resized_split_at_every_marker() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-folders.sldrcad"))?;
        for at in 1..=4 {
            let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
            e.doc = suppress(&d, &[2, 4], Some(true))?;
            e.detail_action(0, 0, true)?;
            e.confirm_deletion();
            e.doc = e.doc.build_at(at)?;
            assert_eq!(e.doc.parts.len(), 1);
            let held = e.doc.bytes()?;
            let expected = suppress(&e.doc, &[3], None)?;
            let n = e.undo.len();
            e.suppress_detail(0, 0)?;
            assert_eq!(e.doc.build_range(), (Some(at), 4));
            assert_eq!(e.doc.bytes()?, expected.bytes()?);
            assert_eq!(e.undo.len(), n + 1);
            assert_eq!(e.doc.parts.len(), if at == 4 { 3 } else { 1 });
            assert_eq!(e.doc.build_at(4)?.parts.len(), 3);
            e.travel(false);
            assert_eq!(e.doc.bytes()?, held);
            e.travel(true);
            assert_eq!(e.doc.bytes()?, expected.bytes()?);
        }
        Ok(())
    }
    #[test]
    fn history_row_accepts_unrelated_edit_and_refuses_broken_pattern() -> Result<()> {
        let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("pattern.sldrcad"))?;
        let initial = e.doc.bytes()?;
        assert!(e.suppress_feature(0, 1).is_err());
        assert_eq!(e.doc.bytes()?, initial);
        assert!(e.undo.is_empty());
        e.suppress_detail(0, 2)?;
        e.suppress_feature(0, 1)?;
        let saved = e.doc.bytes()?;
        assert!(e.suppress_detail(0, 2).is_err());
        assert_eq!(e.doc.bytes()?, saved);
        e.suppress_feature(0, 1)?;
        e.suppress_detail(0, 2)?;
        assert_eq!(e.undo.len(), 4);
        assert_eq!(e.doc.parts[0].spec.suppressed.len(), 0);
        assert!(!e.doc.parts[0].spec.details[2].disabled);
        Ok(())
    }
}
