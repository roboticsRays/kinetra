//! Selection filters are view settings. The active body is the hit, even
//! when the top-level component has a different root in the browser.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::editor) enum PickFilter {
    #[default]
    Face,
    Body,
    Component,
}

impl Document {
    // A linked occurrence can be interleaved with other instances of the
    // same file. Only the occurrence's own body IDs define membership.
    pub(super) fn pick_root(&self, mut i: usize) -> Result<usize> {
        for _ in 0..self.parts.len() {
            let p = &self.parts.get(i).ok_or("Потерян компонент")?.spec;
            if p.component.source.is_some() {
                return Ok(self.occurrence(i)?[0]);
            }
            if let Some(parent) = p.parent_row() {
                i = parent;
            } else {
                return Ok(i);
            }
        }
        Err("Цикл вложенных компонентов".into())
    }
}
impl Navigation {
    pub(in crate::editor) fn group_leader(&self, clicked: usize) -> usize {
        match &self.picks {
            Some(group) if !group.contains(&clicked) => group.last().copied().unwrap_or(clicked),
            _ => clicked,
        }
    }
}

impl Editor {
    pub(in crate::editor) fn context_targets_group(&self, i: usize) -> bool {
        self.assembly.picking.is_none()
            && self
                .nav
                .picks
                .as_ref()
                .is_some_and(|group| group.len() > 1 && group.contains(&i))
    }
    pub(in crate::editor) fn finish_group_toggle(&mut self, i: usize) {
        let leader = self.nav.group_leader(i);
        self.doc.selected = Some(leader);
        self.plane = self.doc.parts[leader].spec.plane;
        self.message = format!("Выбрано тел · {}", self.selected_bodies().len());
    }

    pub(in crate::editor) fn pick_component(&mut self, hit: usize, add: bool) -> Result<()> {
        let root = self.doc.pick_root(hit)?;
        let mut branch = Vec::new();
        for i in 0..self.doc.parts.len() {
            if self.doc.hidden.contains(&i) || (self.solo && i != hit) {
                continue;
            }
            if self.doc.pick_root(i).ok() == Some(root) {
                branch.push(i);
            }
        }
        if !branch.contains(&hit) {
            return Err("Компонент скрыт".into());
        }
        let mut active = if add {
            self.selected_bodies()
        } else {
            Vec::new()
        };
        if self.solo {
            active.retain(|i| *i == hit);
        }
        let removing = add && branch.iter().all(|i| active.contains(i));
        active.retain(|i| !branch.contains(i));
        if !removing {
            active.extend(branch);
        }
        self.pick_group(active);
        if !removing {
            self.doc.selected = Some(hit);
        }
        Ok(())
    }
    pub(in crate::editor) fn body_highlighted(&self, i: usize) -> bool {
        if self.controls.picking() {
            return self.doc.selected == Some(i);
        }
        !self.doc.hidden.contains(&i)
            && (!self.solo || self.doc.selected == Some(i))
            && self
                .nav
                .picks
                .as_ref()
                .map_or(self.doc.selected == Some(i), |v| v.contains(&i))
    }
    pub(in crate::editor) fn clear_model_selection(&mut self) {
        self.pick_group(vec![]);
        self.nav.candidates.clear();
        self.nav.browser.hidden_at.clear();
    }
    pub(super) fn filter_menu(&mut self, ui: &mut Ui) {
        use PickFilter::*;
        let filter = &mut self.nav.filter;
        ui.radio_value(filter, Face, "Грани");
        let body = ui.radio_value(filter, Body, "Тела").changed();
        let component = ui
            .radio_value(filter, Component, "Компоненты")
            .on_hover_text("Видимые тела компонента верхнего уровня или одного внешнего экземпляра")
            .changed();
        if body || component {
            self.face = None;
            self.nav.hit = None;
            self.texture = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Result<Editor> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-rays.sldrcad"))?;
        e.nav.filter = PickFilter::Component;
        Ok(e)
    }

    #[test]
    fn component_pick_overlaps_filter_and_visibility() -> Result<()> {
        let mut e = sample()?;
        e.doc.nest(&[1], Some(0))?;
        e.doc.solve()?;
        e.doc.selected = Some(0);
        let original = e.doc.bytes()?;
        if let Some(dir) = std::env::var_os("PICK_EXAMPLE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("Вложение.sldrcad"),
                &original,
            )?;
        }
        let r = Rect::from_min_size(pos2(32., 44.), vec2(720., 600.));
        for dpi in [1., 1.5, 2.] {
            let view = Rect::from_min_size(r.min, r.size() * dpi);
            e.camera = Camera::default().turned(0., 0.);
            let hits = e.hits_at(view, view.center())?;
            let back = hits.iter().find(|h| h.body == 0).copied().unwrap();
            e.choose_other(back);
            assert_eq!(e.selected_bodies(), [0, 1]);
            assert!(e.body_highlighted(0) && e.body_highlighted(1) && !e.body_highlighted(2));
            assert_eq!(e.doc.selected, Some(0));
            assert!(e.face.is_none() && e.nav.hit.is_none());
            e.pick_component(2, true)?;
            assert_eq!(e.selected_bodies(), [0, 1, 2]);
            e.pick_component(1, true)?;
            assert_eq!(e.selected_bodies(), [2]);
            e.pick_component(1, false)?;
            assert_eq!(e.doc.selected, Some(1));
            e.pick_group(vec![0]);
            e.pick_component(1, true)?;
            assert_eq!(e.selected_bodies(), [0, 1]);
            e.select_visible(true);
            assert_eq!(e.selected_bodies(), [2]);
            e.select_visible(false);
            assert_eq!(e.selected_bodies(), [0, 1, 2]);
            e.clear_model_selection();
            assert!(e.selected_bodies().is_empty());
            assert!((0..3).all(|i| !e.body_highlighted(i)));
            assert!(e.delete_selection().is_err());
        }
        assert!(e.undo.is_empty() && e.redo.is_empty());
        assert_eq!(e.doc.bytes()?, original);
        e.doc.hidden.push(0);
        e.pick_component(1, false)?;
        assert_eq!(e.selected_bodies(), [1]);
        assert!(e.pick_component(0, false).is_err());
        assert_eq!(e.selected_bodies(), [1]);
        e.doc.hidden.clear();
        e.solo = true;
        e.pick_component(1, false)?;
        assert_eq!(e.selected_bodies(), [1]);
        e.solo = false;
        e.doc.nest(&[2], Some(1))?;
        e.doc.solve()?;
        e.pick_component(2, false)?;
        assert_eq!(e.selected_bodies(), [0, 1, 2]);
        Ok(())
    }

    #[test]
    fn component_pick_uses_instance_ids_after_reorder() -> Result<()> {
        let mut e = sample()?;
        for i in 0..3 {
            let mut s = e.doc.parts[i].spec.clone();
            s.component.source = Some(folder::Link {
                file: "Support.sldrcad".into(),
                members: if i < 2 { vec![1, 2] } else { vec![3] },
                bodies: if i < 2 { vec![1, 2] } else { vec![1] },
                offset: usize::from(i == 1),
            });
            e.doc.parts[i] = Rc::new(s.make()?);
        }
        e.doc.reorder_parts(&[1, 2, 0])?;
        e.pick_component(0, false)?;
        assert_eq!(e.selected_bodies(), [0, 2]);
        e.pick_component(1, false)?;
        assert_eq!(e.selected_bodies(), [1]);
        let mut s = e.doc.parts[0].spec.clone();
        s.component.source.as_mut().unwrap().members = vec![999, 2];
        e.doc.parts[0] = Rc::new(s.make()?);
        assert!(e.pick_component(0, false).is_err());
        assert_eq!(e.selected_bodies(), [1]);
        Ok(())
    }
}
