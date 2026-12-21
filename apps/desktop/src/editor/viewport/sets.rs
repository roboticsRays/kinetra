//! Named selections are model metadata. Applying one never edits the design.
use super::*;
use model3::SavedSurface;
use std::collections::{BTreeMap, BTreeSet};

const MAX_SETS: usize = 1000;
const MAX_NAME: usize = 128;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct SavedSet {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    automatic: Option<usize>,
    ids: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    face: Option<Box<SavedSurface>>,
    // Keep unavailable items in the count without holding a reusable body ID.
    #[serde(default)]
    lost: usize,
}

pub(super) fn read_sets<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<SavedSet>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Ordered(Vec<SavedSet>),
        Legacy(BTreeMap<String, Vec<u64>>),
    }
    Ok(match Stored::deserialize(d)? {
        Stored::Ordered(v) => v,
        Stored::Legacy(map) => map
            .into_iter()
            .map(|(name, ids)| SavedSet {
                name,
                ids,
                face: None,
                automatic: None,
                lost: 0,
            })
            .collect(),
    })
}

impl SavedSet {
    fn generated(&self, n: usize) -> String {
        if self.face.is_some() {
            format!("Набор {n} · грань")
        } else {
            format!("Набор {n} · тел {}", self.ids.len())
        }
    }
}
impl Views {
    pub(in crate::editor) fn has_sets(&self) -> bool {
        !self.sets.is_empty()
    }

    pub(super) fn set_uses(&self, id: u64) -> bool {
        self.sets.iter().any(|s| s.ids.contains(&id))
    }
    pub(super) fn forget_bodies(&mut self, removed: &BTreeSet<u64>) {
        for set in &mut self.sets {
            let before = set.ids.len();
            set.ids.retain(|id| !removed.contains(id));
            set.lost += before - set.ids.len();
            if set.ids.is_empty() {
                set.face = None;
            }
        }
    }
    pub(super) fn validate_sets(&self) -> Result<()> {
        if self.sets.len() > MAX_SETS {
            return Err("Допускается до 1000 наборов".into());
        }
        let mut names = BTreeSet::new();
        for set in &self.sets {
            if set.name.trim().is_empty()
                || set.name.chars().count() > MAX_NAME
                || !names.insert(&set.name)
            {
                return Err("Проверьте имена наборов".into());
            }
            if set.ids.is_empty() && set.lost == 0
                || set.ids.len().saturating_add(set.lost) > 100
                || set.ids.contains(&0)
                || set.ids.iter().collect::<BTreeSet<_>>().len() != set.ids.len()
                || set.automatic == Some(0)
                || set
                    .face
                    .as_ref()
                    .is_some_and(|f| set.ids.len() != 1 || set.lost != 0 || !f.valid())
            {
                return Err("Проверьте состав набора и привязку грани".into());
            }
        }
        Ok(())
    }
}

enum Edit<'a> {
    Save(&'a str),
    Update(&'a str),
    Rename(&'a str, &'a str),
    Remove(&'a str),
}

impl Editor {
    pub(super) fn commit_view_metadata(&mut self, d: Document) -> Result<()> {
        // The body list and its order are identical. Commit through normal
        // history, preserving even an explicitly empty selection and solo.
        let (picks, hit, face, solo) = (
            self.nav.picks.clone(),
            self.nav.hit,
            self.face.clone(),
            self.solo,
        );
        let revision = self.doc.revision;
        self.change(d);
        if self.doc.revision == revision {
            return Err(self.message.clone().into());
        }
        self.nav.picks = picks;
        self.nav.hit = hit;
        self.face = face;
        self.solo = solo;
        Ok(())
    }

    fn capture_set(&self, name: String, automatic: Option<usize>) -> Result<SavedSet> {
        let active = self.selected_bodies();
        if active.is_empty() {
            return Err("Сначала выберите тело или грань".into());
        }
        let mut face = None;
        if let Some(h) = self.selected_surface()
            && active.as_slice() == [h.body]
        {
            if h.is_cut() {
                return Err("Сечение не является гранью детали".into());
            }
            let normal = h.normal.ok_or("Не удалось определить нормаль грани")?;
            face = Some(Box::new(SavedSurface::capture(
                &self.doc.parts[h.body],
                h.id,
                h.point,
                normal,
            )?));
        }
        let ids = active
            .iter()
            .map(|&i| self.doc.parts[i].spec.model_id)
            .collect();
        Ok(SavedSet {
            name,
            automatic,
            ids,
            face,
            lost: 0,
        })
    }

    fn edit_set(&mut self, action: Edit<'_>) -> Result<()> {
        let mut d = self.doc.clone();
        let sets = &mut d.views.sets;
        let index = |name: &str| {
            sets.iter()
                .position(|v| v.name == name)
                .ok_or("Набор не найден")
        };
        let taken = |name: &str| sets.iter().any(|s| s.name == name);
        match action {
            Edit::Save(name) => {
                let name = name.trim();
                if taken(name) {
                    return Err("Имя занято".into());
                }
                let mut set = self.capture_set(name.to_owned(), None)?;
                if name.is_empty() {
                    let mut n = sets.len() + 1;
                    while taken(&set.generated(n)) {
                        n += 1;
                    }
                    set.automatic = Some(n);
                    set.name = set.generated(n);
                }
                sets.push(set);
            }
            Edit::Update(name) => {
                let i = index(name)?;
                let mut next = self.capture_set(name.to_owned(), sets[i].automatic)?;
                if let Some(n) = next.automatic
                    && !taken(&next.generated(n))
                {
                    next.name = next.generated(n);
                }
                sets[i] = next;
            }
            Edit::Rename(old, name) => {
                let i = index(old)?;
                let name = name.trim();
                if name != old && taken(name) {
                    return Err("Имя занято".into());
                }
                sets[i].name = name.to_owned();
                sets[i].automatic = None;
            }
            Edit::Remove(name) => {
                let i = index(name)?;
                sets.remove(i);
            }
        }
        d.views.validate_sets()?;
        if self.doc.views.sets != d.views.sets {
            self.commit_view_metadata(d)?;
        }
        self.nav.editing_set = None;
        self.nav.set_name.clear();
        Ok(())
    }

    pub(super) fn apply_set(&mut self, i: usize) {
        let set = &self.doc.views.sets[i];
        let mut rows: Vec<_> = set
            .ids
            .iter()
            .filter_map(|&id| self.doc.parts.iter().position(|p| p.spec.model_id == id))
            .filter(|j| !self.doc.hidden.contains(j))
            .collect();
        let face = set.face.as_ref().and_then(|surface| {
            let &row = rows.first()?;
            let part = &self.doc.parts[row];
            let (id, point) = surface.resolve(part).ok()?;
            Some(Hit::surface(row, part.pick_geometry().ok()?, id, point, 0.))
        });
        if set.face.is_some() && face.is_none() {
            rows.clear();
        }
        let missing = set.lost + set.ids.len() - rows.len();
        self.solo = false;
        self.nav.candidates.clear();
        self.nav.browser.hidden_at.clear();
        if let Some(hit) = face {
            self.nav.picks = None;
            self.select_hit(hit);
            self.message = format!("{} · {}", self.doc.name(hit.body), hit.caption());
        } else {
            self.pick_group(rows);
            if missing > 0 {
                self.message = format!(
                    "Выбрано тел · {}. Пропущено объектов · {missing}",
                    self.selected_bodies().len()
                );
            }
        }
    }

    pub(super) fn named_sets_menu(&mut self, ui: &mut Ui) {
        let active = !self.selected_bodies().is_empty();
        let editing = self.nav.editing_set.clone();
        let face = self.selected_surface().is_some() && self.selected_bodies().len() == 1;
        ui.label(if face {
            "Наборы · грань"
        } else {
            "Наборы · тела"
        });
        let field = ui.add(
            TextEdit::singleline(&mut self.nav.set_name)
                .hint_text(if editing.is_some() {
                    "Новое имя"
                } else {
                    "Имя или автонумерация"
                })
                .desired_width(175.)
                .char_limit(MAX_NAME),
        );
        let name = self.nav.set_name.trim().to_owned();
        let enabled = if editing.is_some() {
            !name.is_empty()
        } else {
            active
        };
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let mut action = None;
        let mut apply = None;
        ui.horizontal(|ui| {
            let title = if editing.is_some() {
                "Переименовать"
            } else {
                "Сохранить набор"
            };
            if ui.add_enabled(enabled, Button::new(title)).clicked() || (enter && enabled) {
                action = Some(if let Some(old) = editing.as_deref() {
                    Edit::Rename(old, &name)
                } else {
                    Edit::Save(&name)
                });
            }
            if editing.is_some() && ui.small_button("Отмена").clicked() {
                self.nav.editing_set = None;
                self.nav.set_name.clear();
            }
        });
        let mut change = None;
        let mut rename = None;
        ScrollArea::vertical()
            .id_salt("saved_selections")
            .max_height(150.)
            .show(ui, |ui| {
                for (i, s) in self.doc.views.sets.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            let summary = if s.face.is_some() {
                                format!("Грань тела B{}", s.ids[0])
                            } else {
                                format!("Тел · {}. Удалено · {}", s.ids.len(), s.lost)
                            };
                            if ui
                                .scope(|ui| {
                                    ui.set_max_width(110.);
                                    ui.add(Button::new(&s.name).truncate())
                                })
                                .inner
                                .on_hover_text(format!("{}\n{summary}", s.name))
                                .clicked()
                            {
                                apply = Some(i);
                            }
                            if ui
                                .small_button("…")
                                .on_hover_text("Переименовать")
                                .clicked()
                            {
                                rename = Some(s.name.clone());
                            }
                            if ui
                                .add_enabled(active, Button::new("↻"))
                                .on_hover_text("Заменить текущим выделением")
                                .clicked()
                            {
                                change = Some((s.name.clone(), false));
                            }
                            if ui
                                .small_button("×")
                                .on_hover_text("Удалить набор")
                                .clicked()
                            {
                                change = Some((s.name.clone(), true));
                            }
                        })
                    });
                }
            });
        if let Some(n) = rename {
            self.nav.set_name = n.clone();
            self.nav.editing_set = Some(n);
            field.request_focus();
        }
        if let Some((n, remove)) = &change {
            action = Some(if *remove {
                Edit::Remove(n)
            } else {
                Edit::Update(n)
            });
        }
        if let Some(i) = apply {
            self.apply_set(i);
            ui.close_menu();
        } else if let Some(edit) = action {
            match self.edit_set(edit) {
                Ok(()) => {
                    self.message = "Наборы обновлены".into();
                    ui.close_menu();
                }
                Err(e) => self.message = e.to_string(),
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(in crate::editor::viewport) fn sample() -> Result<Editor> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-nested.sldrcad"))?;
        Ok(e)
    }

    pub(in crate::editor::viewport) fn pick(
        e: &mut Editor,
        row: usize,
        point: [f64; 3],
        direction: [f64; 3],
    ) -> Result<()> {
        let b = e.doc.parts[row].pick_geometry()?;
        let p = b
            .face_hits_by_ray(point, direction)?
            .into_iter()
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
            .unwrap();
        let hit = Hit::surface(row, b, p.face, p.point, p.distance);
        e.nav.picks = None;
        e.select_hit(hit);
        Ok(())
    }

    #[test]
    fn named_sets_preserve_group_leader_empty_solo_and_history() -> Result<()> {
        let mut e = sample()?;
        e.pick_component(1, false)?;
        e.edit_set(Edit::Save("  50  "))?;
        assert_eq!(e.selected_bodies(), [0, 1]);
        assert_eq!(e.doc.selected, Some(1));
        e.select_visible(true);
        assert_eq!(e.selected_bodies(), [2]);
        e.apply_set(0);
        assert_eq!(e.selected_bodies(), [0, 1]);
        assert_eq!(e.undo.len(), 1);
        e.select_visible(true);
        e.solo = true;
        e.edit_set(Edit::Update("50"))?;
        assert!(e.solo);
        e.clear_model_selection();
        e.edit_set(Edit::Rename("50", "51"))?;
        assert!(e.selected_bodies().is_empty());
        assert!(e.edit_set(Edit::Save("пусто")).is_err());
        assert!(e.edit_set(Edit::Update("51")).is_err());
        assert_eq!(e.undo.len(), 3);
        e.apply_set(0);
        assert_eq!(e.selected_bodies(), [2]);
        e.edit_set(Edit::Remove("51"))?;
        assert!(!e.doc.views.has_sets());
        e.travel(false);
        assert_eq!(e.doc.views.sets[0].name, "51");
        e.travel(false);
        assert_eq!(e.doc.views.sets[0].name, "50");
        e.travel(false);
        e.apply_set(0);
        assert_eq!(e.selected_bodies(), [0, 1]);
        assert_eq!(e.redo.len(), 3);
        e.travel(true);
        e.apply_set(0);
        assert_eq!(e.selected_bodies(), [2]);
        Ok(())
    }

    #[test]
    fn named_sets_order_names_limits_hidden_and_reused_ids() -> Result<()> {
        let mut e = sample()?;
        e.pick_group(vec![0, 1]);
        e.edit_set(Edit::Save(" "))?;
        e.edit_set(Edit::Save("A"))?;
        let name = e.doc.views.sets[0].name.clone();
        assert_eq!(name, "Набор 1 · тел 2");
        assert!(e.edit_set(Edit::Save(" A ")).is_err());
        assert!(e.edit_set(Edit::Rename(&name, "A")).is_err());
        assert!(e.edit_set(Edit::Save(&"я".repeat(129))).is_err());
        assert_eq!(e.undo.len(), 2);
        e.pick_group(vec![2]);
        e.edit_set(Edit::Update(&name))?;
        assert_eq!(e.doc.views.sets[0].name, "Набор 1 · тел 1");
        e.edit_set(Edit::Rename("Набор 1 · тел 1", "Набор 1 · тел 1"))?;
        e.select_visible(false);
        e.edit_set(Edit::Update("Набор 1 · тел 1"))?;
        e.edit_set(Edit::Save(&"я".repeat(128)))?;
        e.doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert_eq!(e.doc.views.sets[0].name, "Набор 1 · тел 1");
        assert_eq!(e.doc.views.sets[1].name, "A");
        e.doc.hidden.push(0);
        e.apply_set(1);
        assert_eq!(e.selected_bodies(), [1]);
        e.doc.hidden.clear();
        let mut d = e.doc.clone();
        let old = d.parts[2].clone();
        d.erase_bodies(&[2])?;
        d.parts.push(old);
        e.doc = d;
        e.apply_set(0);
        assert_eq!(e.selected_bodies(), [0, 1]);
        assert!(e.message.contains("Пропущено объектов · 1"));
        Ok(())
    }

    #[test]
    fn named_planar_face_survives_reload_motion_height_and_reorder() -> Result<()> {
        let mut e = sample()?;
        pick(&mut e, 0, [12., 9., 40.], [0., 0., -1.])?;
        e.edit_set(Edit::Save("Верх"))?;
        assert!(e.current_hit().is_some() && e.face.is_some());
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/33");
        let bytes = e.doc.bytes()?;
        let mut d = File::restore(serde_json::from_slice(&bytes)?)?;
        let mut spec = d.parts[0].spec.clone();
        spec.component.pose.t = [7., 1., 3.];
        spec.base.as_mut().unwrap().args["height"] = serde_json::json!(12.);
        d.parts[0] = Rc::new(spec.make()?);
        d.reorder_parts(&[2, 0, 1])?;
        d.solve()?;
        e.doc = d;
        e.clear_model_selection();
        e.nav.filter = PickFilter::Body;
        e.apply_set(0);
        let hit = e.current_hit().unwrap();
        assert_eq!(hit.body, 1);
        assert_eq!(e.face.as_ref().unwrap().id, hit.id);
        for (u, v) in hit.point.into_iter().zip([19., 10., 15.]) {
            assert!((u - v).abs() < 1e-6);
        }
        e.doc.hidden.push(1);
        e.apply_set(0);
        assert!(e.selected_bodies().is_empty() && e.current_hit().is_none());
        e.doc.hidden.clear();
        let mut spec = e.doc.parts[1].spec.clone();
        spec.base.as_mut().unwrap().args["length"] = serde_json::json!(8.);
        e.doc.parts[1] = Rc::new(spec.make()?);
        e.apply_set(0);
        assert!(e.selected_bodies().is_empty() && e.face.is_none());
        Ok(())
    }

    #[test]
    fn named_round_face_tracks_radius_but_rejects_another_axis() -> Result<()> {
        let mut e = sample()?;
        pick(&mut e, 2, [50., 10., 45.], [-1., 0., 0.])?;
        e.edit_set(Edit::Save(""))?;
        assert_eq!(e.doc.views.sets[0].name, "Набор 1 · грань");
        e.doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        let mut spec = e.doc.parts[2].spec.clone();
        spec.component.pose.t = [11., 2., -3.];
        spec.base.as_mut().unwrap().args["radius"] = serde_json::json!(7.);
        e.doc.parts[2] = Rc::new(spec.make()?);
        e.clear_model_selection();
        e.apply_set(0);
        let hit = e.current_hit().unwrap();
        assert_eq!(hit.body, 2);
        for (u, v) in hit.point.into_iter().zip([38., 12., 42.]) {
            assert!((u - v).abs() < 1e-6);
        }
        spec.base.as_mut().unwrap().args["base"] = serde_json::json!([21, 10, 35]);
        e.doc.parts[2] = Rc::new(spec.make()?);
        e.apply_set(0);
        assert!(e.selected_bodies().is_empty() && e.current_hit().is_none());
        Ok(())
    }
}
