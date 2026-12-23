use super::*;
impl Tools {
    pub(super) fn components(&mut self, ui: &mut Ui, d: &Document) {
        if self.key == "insert" {
            ui.strong("Файл компонента");
            self.picker.choose(ui);
            if !self.picker.error.is_empty() {
                ui.colored_label(Color32::DARK_RED, &self.picker.error);
            }
            if !self.picker.path.is_empty()
                && !self.picker.path.to_lowercase().ends_with(".sldrcad")
            {
                ui.small("Для STEP и сеток откроется окно импорта.");
                return;
            }
            ui.checkbox(&mut self.linked, "Сохранить связь с файлом");
            ui.checkbox(&mut self.fixed, "Закрепить в сборке");
            ui.separator();
            ui.strong("Начальное положение");
            for (j, axis) in ["X", "Y", "Z"].iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.strong(*axis);
                    ui.add(
                        DragValue::new(&mut self.distance[j])
                            .speed(0.1)
                            .suffix(" мм"),
                    );
                    ui.add(DragValue::new(&mut self.angles[j]).speed(0.5).suffix("°"));
                });
            }
            if ui.button("Сбросить положение").clicked() {
                self.distance = [0.; 3];
                self.angles = [0.; 3];
            }
            return;
        }
        ui.label("Имя компонента");
        ui.add(
            TextEdit::singleline(&mut self.name)
                .char_limit(90)
                .desired_width(f32::INFINITY),
        );
        ui.checkbox(&mut self.from_bodies, "Из выбранных тел");
        if self.from_bodies {
            ui.small("Для каждого выбранного тела будет создан отдельный компонент.");
            self.choose_members(ui, d);
        } else {
            ui.label("Родительский компонент");
            ComboBox::from_id_salt("new-parent")
                .width(motion::WIDTH)
                .selected_text(self.parent.map_or_else(
                    || "Документ".into(),
                    |id| d.scope_title(Scope::Component(id)),
                ))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.parent, None, "Документ");
                    for id in d
                        .views
                        .tree
                        .containers
                        .keys()
                        .chain(d.parts.iter().map(|p| &p.spec.model_id))
                    {
                        ui.selectable_value(
                            &mut self.parent,
                            Some(*id),
                            d.scope_title(Scope::Component(*id)),
                        );
                    }
                });
            ui.checkbox(&mut self.activate, "Активировать компонент");
            ui.small("Новые эскизы и тела попадут в активный компонент. Сменить его можно через контекстное меню дерева.");
        }
    }
    pub(super) fn create(&self, d: &mut Document) -> Result<()> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Введите имя компонента".into());
        }
        if self.from_bodies {
            if self.selection.is_empty() {
                return Err("Выберите тела".into());
            }
            for (n, &i) in self.selection.iter().enumerate() {
                let id = d.parts[i].spec.model_id;
                if d.parts[i].spec.component.source.is_some() {
                    return Err("Нельзя разделить внешний компонент".into());
                }
                let tree = &mut d.views.tree;
                tree.instances.insert(id);
                tree.owners.remove(&id);
                tree.labels.insert(
                    Scope::Component(id).key(),
                    if self.selection.len() == 1 {
                        name.into()
                    } else {
                        format!("{name} {}", n + 1)
                    },
                );
            }
        } else {
            let mut id = u64::MAX;
            while d.views.tree.containers.contains_key(&id) || d.row_id(id).is_some() {
                id -= 1;
            }
            if let Some(parent) = self.parent
                && d.row_id(parent).is_some()
            {
                d.views.tree.instances.insert(parent);
            }
            let tree = &mut d.views.tree;
            tree.containers.insert(id, self.parent);
            tree.labels.insert(Scope::Component(id).key(), name.into());
            if self.activate {
                tree.active = Some(id);
            }
            d.selected = None;
        }
        Ok(())
    }
    pub(super) fn insert(&self, d: &mut Document) -> Result<()> {
        let path = self.picker.path.trim().trim_matches('"');
        let source = std::path::Path::new(path);
        if !source.is_file() {
            return Err("Выберите файл компонента".into());
        }
        let base = d.parts.len();
        let data = File::load(path)?;
        let mut transform = Pose::default();
        for j in 0..3 {
            transform.rotate(BASIS[j], self.angles[j].to_radians(), [0.; 3]);
        }
        transform.t = self.distance;
        transform.validate()?;
        let absolute = std::path::absolute(source)?.to_string_lossy().to_string();
        d.append_components(data, self.linked.then_some(absolute.as_str()))?;
        for i in base..d.parts.len() {
            let mut s = d.parts[i].spec.clone();
            let c = &mut s.component;
            c.pose = transform.compose(c.pose);
            for m in &mut c.mates {
                m.before = m.before.map(|q| transform.compose(q));
            }
            c.fixed = self.fixed && !c.mates.iter().any(|m| !m.disabled);
            d.views.tree.instances.insert(s.model_id);
            d.parts[i] = Rc::new(d.parts[i].with_joint_spec(s)?);
        }
        d.solve()
    }
    pub(super) fn rigid(&self, d: &mut Document) -> Result<()> {
        let members = self.members(d);
        if members.len() < 2 {
            return Err("Выберите не менее двух компонентов".into());
        }
        let anchor = members
            .iter()
            .copied()
            .find(|&i| d.grounded(i))
            .or_else(|| {
                members.iter().copied().find(|&i| {
                    d.parts[i]
                        .spec
                        .component
                        .mates
                        .iter()
                        .any(|m| !m.disabled && !members.contains(&m.target))
                })
            })
            .unwrap_or(members[0]);
        let parent = d.parts[anchor].spec.component.pose;
        let mut count = 0;
        for &i in &members {
            if i == anchor {
                continue;
            }
            let mut spec = d.parts[i].spec.clone();
            let c = &mut spec.component;
            if d.grounded(i) {
                return Err("В группе может быть только одна неподвижная опора".into());
            }
            if c.mates.iter().any(|m| {
                !m.disabled && matches!(m.kind, Parent | Rigid) && members.contains(&m.target)
            }) {
                continue;
            }
            if c.mates.iter().any(|m| !m.disabled && m.kind.is_pair()) {
                return Err(format!("{} уже имеет подвижную связь", d.name(i)).into());
            }
            c.mates.push(Mate {
                info: placed::JointInfo {
                    name: format!("Жёсткая группа · {}", d.name(anchor)),
                    ..Default::default()
                },
                disabled: false,
                before: Some(c.pose),
                supports: None,
                relative: c.pose.relative(parent),
                target: anchor,
                a: 0,
                b: 0,
                kind: Rigid,
                value: 0.,
                flip: false,
            });
            d.parts[i] = Rc::new(d.parts[i].with_joint_spec(spec)?);
            count += 1;
        }
        if count == 0 {
            return Err("Эти компоненты уже соединены".into());
        }
        d.selected = Some(anchor);
        d.solve()
    }
}
