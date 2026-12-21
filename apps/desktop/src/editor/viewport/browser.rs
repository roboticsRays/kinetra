//! Browser operations use the same component IDs and constraint graph as the assembly.
use super::*;

#[derive(Default)]
pub(super) struct Browser {
    name: String,
    slot: usize,
    pub(super) hidden_at: Vec<usize>,
}
enum Action {
    Assign(String),
    Reparent(Option<usize>),
    Rename(String, String),
    Move(usize),
    Sort,
    Reverse,
}

impl Document {
    pub(in crate::editor) fn component_rows(&self) -> Vec<(usize, usize)> {
        fn visit(d: &Document, parent: Option<usize>, depth: usize, out: &mut Vec<(usize, usize)>) {
            for (i, p) in d.parts.iter().enumerate() {
                if p.spec.parent_row() == parent {
                    out.push((i, depth));
                    visit(d, Some(i), depth + 1, out);
                }
            }
        }
        let mut rows = vec![];
        visit(self, None, 0, &mut rows);
        rows
    }
    fn organize(&self, selected: &[usize], action: Action) -> Result<Self> {
        if !self.deferred.is_empty() {
            return Err("Сначала восстановите отложенные тела".into());
        }
        let mut d = self.clone();
        let mut order = (0..d.parts.len()).collect::<Vec<_>>();
        let mut picked = selected.to_vec();
        picked.sort_unstable();
        picked.dedup();
        if picked.iter().any(|&i| i >= order.len()) {
            return Err("Состав сборки изменился".into());
        }
        let mut changed = false;
        match action {
            Action::Reparent(parent) => {
                changed = d.nest(&picked, parent)?;
            }
            Action::Move(at) => {
                if picked.is_empty() || at > order.len() - picked.len() {
                    return Err("Проверьте позицию в дереве".into());
                }
                order.retain(|i| !picked.contains(i));
                order.splice(at..at, picked);
            }
            Action::Reverse => order.reverse(),
            Action::Sort => order.sort_by_cached_key(|&i| {
                (
                    d.parts[i].spec.component.group.to_lowercase(),
                    d.name(i).to_lowercase(),
                )
            }),
            Action::Assign(_) | Action::Rename(_, _) => {
                let name = match action {
                    Action::Rename(from, to) => {
                        if from.is_empty() {
                            return Err("Сначала выберите группу".into());
                        }
                        if !to.trim().is_empty()
                            && d.parts.iter().any(|p| {
                                p.spec.component.group == to.trim()
                                    && p.spec.component.group != from
                            })
                        {
                            return Err("Группа с этим именем уже есть".into());
                        }
                        picked = order
                            .iter()
                            .copied()
                            .filter(|&i| d.parts[i].spec.component.group == from)
                            .collect();
                        to
                    }
                    Action::Assign(name) => name,
                    _ => unreachable!(),
                };
                if picked.is_empty() {
                    return Err("Выберите тела".into());
                }
                let name = name.trim();
                if name.chars().count() > 80 || name.chars().any(char::is_control) {
                    return Err("Проверьте имя группы".into());
                }
                for i in picked {
                    let mut s = d.parts[i].spec.clone();
                    if s.component.group != name {
                        s.component.group = name.into();
                        d.parts[i] = Rc::new(s.make()?);
                        changed = true;
                    }
                }
            }
        }
        if !order.iter().copied().eq(0..order.len()) {
            d.reorder_parts(&order)?;
            changed = true;
        }
        if !changed {
            return Err("Состав и порядок тел не изменились".into());
        }
        d.solve()?;
        Ok(d)
    }
}

impl Editor {
    pub(in crate::editor) fn expand_key(&self, i: usize) -> Id {
        let id = self.doc.parts[i].spec.model_id;
        Id::new(("expand", &self.path, id, if id == 0 { i } else { 0 }))
    }
    pub(in crate::editor) fn browser_menu(&mut self, ui: &mut Ui) {
        let mut action = None;
        let mut select = None;
        ui.menu_button("Дерево", |ui| {
            ui.horizontal(|ui| {
                for (value, label) in [(true, "Развернуть всё"), (false, "Свернуть всё")]
                {
                    if ui.button(label).clicked() {
                        ui.data_mut(|d| {
                            for i in 0..self.doc.parts.len() {
                                d.insert_temp(self.expand_key(i), value);
                            }
                        });
                        ui.close_menu();
                    }
                }
            });
            ui.checkbox(&mut self.nav.work.hidden, "Скрыть построения");
            ui.checkbox(
                &mut self.nav.work.hide_planes,
                "Скрыть плоскости построений",
            );
            self.project_link_menu(ui);
            if self.doc.parts.is_empty() {
                return;
            }
            ui.separator();
            self.number_menu(ui);
            let picked = self.selected_bodies();
            ui.menu_button("Перенести в компонент", |ui| {
                ui.small("Тела сохранят положение и будут двигаться с родителем.");
                if ui.button("В корень сборки").clicked() {
                    action = Some(Action::Reparent(None));
                }
                for (i, p) in self.doc.parts.iter().enumerate() {
                    if !picked.contains(&i)
                        && ui
                            .button(format!("B{} · {}", p.spec.model_id, self.doc.name(i)))
                            .clicked()
                    {
                        action = Some(Action::Reparent(Some(i)));
                    }
                }
            });
            let groups = self
                .doc
                .parts
                .iter()
                .map(|p| p.spec.component.group.clone())
                .filter(|g| !g.is_empty())
                .collect::<std::collections::BTreeSet<_>>();
            let current = self
                .doc
                .selected
                .map(|i| self.doc.parts[i].spec.component.group.to_owned())
                .unwrap_or_default();
            if !groups.is_empty() {
                ui.menu_button("Выбрать группу", |ui| {
                    for g in groups {
                        if ui.button(&g).clicked() {
                            select = Some(g);
                            ui.close_menu();
                        }
                    }
                });
            }
            ui.small(format!(
                "Выбрано тел · {}. Для нескольких используйте Ctrl",
                picked.len()
            ));
            let b = &mut self.nav.browser;
            ui.add(
                TextEdit::singleline(&mut b.name)
                    .hint_text("Имя группы")
                    .char_limit(80)
                    .desired_width(200.),
            );
            if ui
                .add_enabled(
                    !picked.is_empty() && !b.name.trim().is_empty(),
                    Button::new("В группу"),
                )
                .clicked()
            {
                action = Some(Action::Assign(b.name.clone()));
            }
            if ui.button("Убрать выбранные из группы").clicked() {
                action = Some(Action::Assign(String::new()));
            }
            if !current.is_empty() {
                ui.label(format!("Группа · {current}"));
                if ui
                    .add_enabled(
                        !b.name.trim().is_empty(),
                        Button::new("Переименовать группу"),
                    )
                    .clicked()
                {
                    action = Some(Action::Rename(current.clone(), b.name.clone()));
                }
                if ui.button("Разгруппировать все тела группы").clicked()
                {
                    action = Some(Action::Rename(current, String::new()));
                }
            }
            ui.separator();
            let max = self.doc.parts.len().saturating_sub(picked.len()) + 1;
            ui.horizontal(|ui| {
                ui.label("Позиция");
                ui.add(DragValue::new(&mut b.slot).range(1..=max));
                if ui.button("Переместить").clicked() {
                    action = Some(Action::Move(b.slot.saturating_sub(1)));
                }
            });
            if ui.button("Упорядочить по группе и имени").clicked() {
                action = Some(Action::Sort);
            }
            if ui.button("Обратный порядок").clicked() {
                action = Some(Action::Reverse);
            }
            if action.is_some() {
                ui.close_menu();
            }
        });
        if let Some(g) = select {
            let ids = self
                .doc
                .parts
                .iter()
                .enumerate()
                .filter(|(i, p)| p.spec.component.group == g && self.in_scene(*i))
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            if !ids.is_empty() {
                self.pick_group(ids)
            } else {
                self.message = "Все тела группы скрыты".into();
            }
        }
        if let Some(a) = action {
            match self.doc.organize(&self.selected_bodies(), a) {
                Ok(doc) => {
                    self.change(doc);
                    self.message = "Дерево обновлено".into();
                }
                Err(e) => self.message = e.to_string(),
            }
        }
    }

    fn hidden_under(&self, r: Rect, at: Pos2) -> Result<Vec<usize>> {
        let Some(proj) = self.scene_projection(r) else {
            return Ok(vec![]);
        };
        let (origin, dir) = proj.ray((at - r.min).into());
        let mut hits = vec![];
        for &i in &self.doc.hidden {
            let b = self.doc.parts.get(i).ok_or("Скрытое тело не найдено")?;
            if let Some(depth) = b
                .pick_geometry()?
                .face_hits_by_ray(origin, dir)?
                .into_iter()
                .filter(|h| {
                    !proj.clip.is_some_and(|(k, pos, rev)| {
                        if rev {
                            h.point[k] < pos
                        } else {
                            h.point[k] > pos
                        }
                    })
                })
                .map(|h| h.distance)
                .min_by(|a, b| a.total_cmp(b))
            {
                hits.push((depth, i));
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(hits.into_iter().map(|(_, i)| i).collect())
    }
    pub(super) fn collect_hidden(&mut self, res: &Response) {
        if res.secondary_clicked() {
            self.nav.browser.hidden_at.clear();
            if !self.doc.hidden.is_empty()
                && let Some(p) = res.interact_pointer_pos()
            {
                match self.hidden_under(res.rect, p) {
                    Ok(ids) => self.nav.browser.hidden_at = ids,
                    Err(e) => self.message = e.to_string(),
                }
            }
        }
    }
    pub(super) fn reveal_menu(&mut self, ui: &mut Ui) {
        if !self.nav.browser.hidden_at.is_empty() {
            ui.menu_button("Скрытые под указателем", |ui| {
                for i in self.nav.browser.hidden_at.clone() {
                    if self.doc.hidden.contains(&i) && ui.button(self.doc.name(i)).clicked() {
                        self.toggle_visibility(i);
                        ui.close_menu();
                        break;
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene() -> Editor {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        for (i, name) in ["B", "A", "C"].into_iter().enumerate() {
            let mut s = Profile {
                model_id: (i + 1) as u64,
                tool: Tool::Rect,
                points: vec![[-10., -10.], [10., 10.]],
                depth: 8.,
                ..Default::default()
            };
            s.component.name = name.into();
            e.doc.parts.push(Rc::new(s.make().unwrap()));
        }
        e.doc.selected = Some(0);
        e.doc.hidden = vec![1];
        e
    }
    #[test]
    fn parent_change_preserves_placement_and_refuses_cycles() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-motion.sldrcad"))?;
        let mut d = d.organize(&[0], Action::Reparent(Some(1)))?;
        assert_eq!(d.component_rows(), vec![(1, 0), (0, 1)]);
        assert_eq!(d.file_format(), "solidarcad.sketch/27");
        let mut legacy = d.clone();
        let mut v25 = legacy.parts[0].spec.clone();
        assert!(v25.component.mates[0].before.take().is_some());
        legacy.parts[0] = Rc::new(v25.make()?);
        assert_eq!(legacy.file_format(), "solidarcad.sketch/25");
        assert!(d.build_at(2)?.parts[0].spec.parent_row().is_none());
        let mut p = d.parts[1].spec.clone();
        p.component.fixed = false;
        p.component.pose.t[2] = 9.;
        d.parts[1] = Rc::new(p.make()?);
        d.solve()?;
        assert_eq!(d.parts[0].spec.component.pose.t, [0., 0., 9.]);
        let before = d.bytes()?;
        assert!(d.organize(&[1], Action::Reparent(Some(0))).is_err());
        assert_eq!(d.bytes()?, before);
        let d = File::restore(serde_json::from_slice(&before)?)?.organize(&[], Action::Reverse)?;
        assert_eq!(d.parts[1].spec.parent_row(), Some(0));
        let d = d.organize(&[1], Action::Reparent(None))?;
        assert!(d.parts[1].spec.parent_row().is_none());
        assert_eq!(d.parts[1].spec.component.pose.t, [0., 0., 9.]);
        Ok(())
    }
    #[test]
    fn tree_groups_order_preserve_ids_and_visibility() {
        let mut e = scene();
        let indices = |d: &Document| d.parts.iter().map(|p| p.spec.model_id).collect::<Vec<_>>();
        let mut d = e
            .doc
            .organize(&[2, 0], Action::Assign("Узел".into()))
            .unwrap();
        d = d
            .organize(&[], Action::Rename("Узел".into(), "Опоры".into()))
            .unwrap();
        d = d.organize(&[2, 0], Action::Move(1)).unwrap();
        assert_eq!(indices(&d), vec![2, 1, 3]);
        assert_eq!(d.selected, Some(1));
        assert_eq!(d.hidden, vec![0]);
        e.change(d);
        e.travel(false);
        assert_eq!(indices(&e.doc), vec![1, 2, 3]);
        e.travel(true);
        let d = File::restore(serde_json::from_slice(&e.doc.bytes().unwrap()).unwrap()).unwrap();
        assert_eq!(d.parts[2].spec.component.group, "Опоры");
        assert_eq!(d.parts[1].spec.component.group, "Опоры");
        assert!(d.organize(&[0], Action::Move(4)).is_err());
        let d = d
            .organize(&[], Action::Rename("Опоры".into(), String::new()))
            .unwrap();
        assert!(d.parts.iter().all(|p| p.spec.component.group.is_empty()));
        let mut d = d.organize(&[], Action::Reverse).unwrap();
        assert_eq!(indices(&d), vec![3, 1, 2]);
        assert!(d.reorder_parts(&[1, 1, 0]).is_err());
        let d = d.organize(&[], Action::Sort).unwrap();
        assert_eq!(indices(&d), vec![2, 1, 3]);
        assert_eq!(d.hidden, vec![0]);
    }

    #[test]
    fn exact_hidden_pick_only_returns_masked_parts() {
        let mut e = scene();
        for lens in [Lens::Perspective, Lens::Parallel] {
            e.camera.lens = lens;
            for k in [1., 1.5, 2.] {
                let r = Rect::from_min_size(pos2(40., 22.), vec2(406., 300.) * k);
                assert_eq!(e.hidden_under(r, r.center()).unwrap(), vec![1]);
                assert!(e.hidden_under(r, r.min).unwrap().is_empty());
                assert!(
                    e.hits_at(r, r.center())
                        .unwrap()
                        .iter()
                        .all(|h| h.body != 1)
                );
            }
        }
        e.toggle_visibility(1);
        assert!(e.doc.hidden.is_empty());
        assert_eq!(e.doc.selected, Some(1));
    }
}
