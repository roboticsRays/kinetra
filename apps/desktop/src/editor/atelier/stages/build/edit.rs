//! Dispatch a history row by its persistent identity, independently of the
//! current selection or the order of bodies in the browser.
use super::*;

impl BuildEvent {
    pub(in crate::editor) fn flagged(self, editor: &Editor) -> bool {
        let Some(issue) = editor.missing_binding() else {
            return false;
        };
        match (self, issue.slot) {
            (Mate(owner, k), binding::Slot::Mate(index, _, _)) => {
                issue.key[0] == owner && k == index
            }
            (_, binding::Slot::Mate(..)) => false,
            (Sketch(id), binding::Slot::Projection(..)) => issue.key[0] == id,
            (Base(id), binding::Slot::Guide(..)) => editor
                .doc
                .row_id(id)
                .is_some_and(|i| editor.doc.parts[i].spec.pattern_owner() == Some(issue.key[0])),
            _ => self.step_key() == Some(issue.key),
        }
    }
    pub(in crate::editor) fn step_key(self) -> Option<Step> {
        match self {
            Base(id) => Some([id, 0]),
            Operation(step) => Some(step),
            _ => None,
        }
    }
}
impl Editor {
    pub(in crate::editor) fn edit_event(&mut self, event: BuildEvent) -> Result<()> {
        self.take_edit()?;
        if self.draft.is_some() {
            return Err("Завершите эскиз перед правкой истории".into());
        }
        let (position, end) = self.doc.build_range();
        if position != Some(end) {
            // Recover parked bodies, sketches, datums and mates by their IDs
            // before looking up live indices. Never edit a truncated profile.
            let d = self.doc.build_at(end)?;
            if !self.apply_rebuilt_model(d) {
                return Err(self.message.clone().into());
            }
        }
        let row = |id| self.doc.row_id(id).ok_or("Тело шага не найдено");
        match event {
            Sketch(id) => {
                let k = self
                    .doc
                    .sketches
                    .iter()
                    .position(|p| p.model_id == id)
                    .ok_or("Эскиз не найден")?;
                self.edit_saved_sketch(k);
            }
            Datum(i) => {
                if i >= self.doc.views.datum_names().count() {
                    return Err("Построение не найдено".into());
                }
                self.edit_tree_datum(i);
            }
            Mate(id, k) => {
                let i = row(id)?;
                self.doc.parts[i]
                    .spec
                    .component
                    .mates
                    .get(k)
                    .ok_or("Соединение не найдено")?;
                self.select_mate(i, k, true);
            }
            Base(id) => {
                let i = row(id)?;
                self.focus_operation(i);
                let spec = &self.doc.parts[i].spec;
                if let Some(owner) = spec.pattern_owner() {
                    self.edit_pattern(owner)?;
                } else if spec.pull.is_some() {
                    self.begin_pull(Some((i, None)));
                } else {
                    self.edit(Some(i), spec.tool);
                }
            }
            Operation([id, stage]) => {
                let i = row(id)?;
                let s = &self.doc.parts[i].spec;
                if let Some(k) = s.features.iter().position(|f| f.id == stage) {
                    self.focus_operation(i);
                    self.revise(i, k, false)?;
                } else {
                    let k = s
                        .details
                        .iter()
                        .position(|d| d.id == stage)
                        .ok_or("Операция удалена")?;
                    self.detail_action(i, k, false)?;
                }
            }
        }
        Ok(())
    }

    pub(in crate::editor) fn event_menu(
        &mut self,
        ui: &mut Ui,
        event: BuildEvent,
        excluded: Option<(Step, bool)>,
        enabled: bool,
    ) {
        let key = event.step_key();
        if let Some(issue) = self
            .missing_binding()
            .filter(|_| event.flagged(self))
            .cloned()
        {
            if ui.button("Заменить потерянную опору…").clicked() {
                self.show_binding(issue);
                ui.close_menu();
            }
        }
        let label = match excluded {
            Some((_, true)) => "Исключить тело",
            Some((_, false)) => "Вернуть тело",
            None => "Редактировать…",
        };
        if ui.add_enabled(enabled, Button::new(label)).clicked() {
            if let Err(e) = self.edit_event(event) {
                self.message = e.to_string();
            }
            ui.close_menu();
            return;
        }
        if !enabled {
            ui.weak("Завершите текущую команду");
            return;
        }
        if let Some([id, step]) = key {
            let slots = self
                .doc
                .all_specs()
                .find(|s| s.model_id == id)
                .map(|s| s.binding_slots(step))
                .unwrap_or_default();
            if !slots.is_empty() {
                ui.menu_button("Заменить опору", |ui| {
                    for slot in slots {
                        if ui.button(slot.name()).clicked() {
                            self.replace_binding([id, step], slot);
                            ui.close_menu();
                        }
                    }
                });
            }
            if ui.button("Настроить конфигурации").clicked() {
                self.open_configuration("variants", Some(id));
                ui.close_menu();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn open(name: &str) -> Result<Editor> {
        let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
        e.navigate(WorkspaceMode::Model);
        e.doc = File::load(&home::sample_path(&format!("{name}.sldrcad")))?;
        Ok(e)
    }

    #[test]
    fn timeline_parked_pattern_cell_edits_original_definition() -> Result<()> {
        let mut e = open("array-rect")?;
        let (id, owner) = e
            .doc
            .parts
            .iter()
            .rev()
            .find_map(|p| Some((p.spec.model_id, p.spec.pattern_owner()?)))
            .unwrap();
        let n = e.doc.parts.len();
        e.roll_build(0)?;
        assert!(e.doc.parts.is_empty());
        e.edit_event(Base(id))?;
        assert_eq!(e.doc.parts.len(), n);
        assert_eq!(e.editing_pattern(), Some(owner));
        Ok(())
    }

    #[test]
    fn timeline_reaches_sketch_feature_repeat_and_mate_by_id() -> Result<()> {
        let mut e = open("sketch-history")?;
        let body = e
            .doc
            .parts
            .iter()
            .find(|p| !p.spec.features.is_empty())
            .unwrap();
        let id = body.spec.model_id;
        let feature = body.spec.features[0].id;
        let repeat = body
            .spec
            .details
            .iter()
            .find(|d| matches!(d.kind, Kind::Repeat { .. }))
            .unwrap()
            .id;
        e.edit_event(Operation([id, repeat]))?;
        assert!(matches!(e.controls.current, Some(Kind::Repeat { .. })));
        e.controls = Default::default();
        e.edit_event(Operation([id, feature]))?;
        assert!(e.draft.is_some() || e.pull.is_some());
        let mut e = open("array-sketch")?;
        let sk = e.doc.sketches[0].model_id;
        e.edit_event(Sketch(sk))?;
        assert_eq!(e.draft.as_ref().and_then(|d| d.saved), Some(0));
        let mut e = open("view3d-mates-result")?;
        let event = e
            .doc
            .build_order()
            .into_iter()
            .find(|q| matches!(q, Mate(..)))
            .unwrap();
        let Mate(id, index) = event else {
            unreachable!()
        };
        e.edit_event(event)?;
        assert_eq!(
            e.assembly.placement.active,
            Some((e.doc.row_id(id).unwrap(), index))
        );
        Ok(())
    }
}
