//! Atomic deletion of visible bodies selected in the viewport or browser.
use super::*;

impl Document {
    pub(in crate::editor) fn erase_bodies(&mut self, selected: &[usize]) -> Result<()> {
        self.unlink_group(selected)?;
        let mut removed = std::collections::BTreeSet::new();
        let mut rows = selected.to_vec();
        rows.sort_unstable();
        for &i in rows.iter().rev() {
            let id = self.parts.remove(i).spec.model_id;
            if id != 0 {
                if self.drawing.references_output(id) {
                    return Err(format!("На тело B{id} ссылается позиция чертежа").into());
                }
                self.views.items.remove(&id);
                removed.insert(id);
            }
            self.hidden.retain(|&j| j != i);
            for j in &mut self.hidden {
                if *j > i {
                    *j -= 1;
                }
            }
        }
        self.views
            .notes
            .retain(|note| !removed.contains(&note.body()));
        self.views.forget_bodies(&removed);
        self.views.local_edits.retain(|id| !removed.contains(id));
        self.selected = None;
        Ok(())
    }
}
impl Editor {
    pub(in crate::editor) fn delete_selection(&mut self) -> Result<()> {
        let mut selected = self.selected_bodies();
        selected.sort_unstable();
        let mut doc = self.doc.clone();
        doc.erase_bodies(&selected)?;
        doc.selected = (0..doc.parts.len()).rev().find(|i| !doc.hidden.contains(i));
        doc.sync_sequence(&self.doc);
        doc.solve()?;
        self.change(doc);
        self.message = format!("Удалено тел · {}", selected.len());
        Ok(())
    }

    pub(in crate::editor) fn selection_actions(&mut self, ui: &mut Ui) -> bool {
        let ids = self.selected_bodies();
        let n = ids.len();
        if self.nav.picks.is_some() {
            ui.collapsing(format!("Состав выделения · {n}"), |ui| {
                ScrollArea::vertical()
                    .max_height(136.)
                    .id_salt("picked_bodies")
                    .show(ui, |ui| {
                        for &i in &ids {
                            let p = &self.doc.parts[i];
                            ui.label(format!(
                                "B{} · {} · {:.3} мм³",
                                p.spec.model_id,
                                self.doc.name(i),
                                p.volume
                            ));
                        }
                    });
            });
        }
        let title = if n > 1 {
            format!("Удалить выбранные тела ({n})")
        } else {
            "Удалить тело".into()
        };
        if ui.add_enabled(n > 0, Button::new(title)).clicked() {
            if let Err(e) = self.delete_selection() {
                self.message = e.to_string();
            }
            return true;
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Result<Editor> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-beads-result.sldrcad"))?;
        Ok(e)
    }

    #[test]
    fn group_delete_checks_remaining_dependencies_then_has_one_undo() -> Result<()> {
        let mut e = sample()?;
        // Old projects stored a map of body IDs. Deletion keeps the named
        // groups and counts the missing items, even if an ID is reused later.
        e.doc.views.sets = sets::read_sets(serde_json::json!({"Копии":[3,4],"Состав":[1,3,4]}))?;
        e.doc
            .views
            .notes
            .push(review::Note::Legacy(3, [0.; 3], "Копия".into()));
        e.pick_group(vec![0, 1]);
        let bytes = e.doc.bytes()?;
        assert!(e.delete_selection().is_err());
        assert_eq!(e.doc.bytes()?, bytes);
        assert!(e.undo.is_empty());
        e.pick_group(vec![1, 2]);
        e.delete_selection()?;
        assert_eq!(e.doc.parts.len(), 1);
        assert_eq!(e.doc.parts[0].spec.model_id, 1);
        assert!(e.doc.views.notes.is_empty());
        assert_eq!(e.doc.views.sets.len(), 2);
        e.apply_set(0);
        assert!(e.selected_bodies().is_empty());
        assert!(e.message.contains("Пропущено объектов · 2"));
        e.apply_set(1);
        assert_eq!(e.selected_bodies(), [0]);
        assert_eq!(e.undo.len(), 1);
        let reopened = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert_eq!(reopened.parts.len(), 1);
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 3);
        e.apply_set(0);
        assert_eq!(e.selected_bodies(), [1, 2]);
        assert_eq!(e.doc.views.notes.len(), 1);
        e.travel(true);
        assert_eq!(e.doc.parts.len(), 1);
        Ok(())
    }
    #[test]
    fn delete_visible_group_keeps_hidden_seed_and_free_sketch() -> Result<()> {
        let mut e = sample()?;
        e.doc.hidden = vec![0];
        e.select_visible(false);
        e.delete_selection()?;
        assert_eq!(e.doc.parts.len(), 1);
        assert_eq!(e.doc.hidden, vec![0]);
        assert_eq!(e.doc.selected, None);
        assert_eq!(e.doc.sketches.len(), 1);
        assert!(e.delete_selection().is_err());
        e.travel(false);
        e.doc.hidden.clear();
        e.select_visible(false);
        e.delete_selection()?;
        assert!(e.doc.parts.is_empty());
        assert_eq!(e.doc.sketches.len(), 1);
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 3);
        Ok(())
    }
}
