use super::*;
use modify::{edge_at, screen};

#[derive(Default)]
pub(in crate::editor) struct State {
    recipe: Recipe,
    index: Option<usize>,
    started: bool,
    edit: Option<u64>,
    last: Option<(u64, Recipe)>,
    mesh: Option<Rc<Mesh>>,
    error: String,
    delay: PreviewDelay,
    preview: bool,
    picking: u8,
    export: String,
    hide: bool,
}
impl State {
    pub(in crate::editor) fn source(&self, i: usize) -> bool {
        self.index == Some(i)
    }
    pub(in crate::editor) fn visible(&self, i: usize) -> Option<Rc<Mesh>> {
        if self.index == Some(i) && self.preview && self.picking == 0 {
            self.mesh.clone()
        } else {
            None
        }
    }
    pub(in crate::editor) fn replacing(&self, id: u64) -> bool {
        self.edit == Some(id) && self.index.is_some()
    }
    fn select(&mut self, e: &mut Editor, index: Option<usize>) {
        self.index = index;
        self.recipe.faces.clear();
        self.picking = 0;
        self.error.clear();
        self.mesh = None;
        self.last = None;
        if let Some(i) = index {
            self.recipe.source = e.doc.parts[i].spec.model_id;
        }
        e.texture = None;
    }
    fn load(&mut self, e: &mut Editor, id: Option<u64>) {
        self.edit = id;
        self.recipe = Recipe::default();
        self.preview = true;
        self.hide = true;
        if let Some(m) = e.doc.views.meshes.iter().find(|m| Some(m.id) == id)
            && let Some(r) = m.lattice.clone()
        {
            let i = e.doc.parts.iter().position(|p| p.spec.model_id == r.source);
            self.select(e, i);
            self.recipe = r;
            self.hide = i.is_some_and(|j| e.doc.hidden.contains(&j));
            if i.is_none() {
                self.error = "Исходное тело удалено. Выберите другое тело.".into();
            }
        } else {
            self.select(e, e.selected_bodies().first().copied());
        }
    }
    fn commit(&self, e: &mut Editor) -> Result<()> {
        let i = self.index.ok_or("Выберите тело")?;
        let mesh = self.mesh.as_ref().ok_or("Дождитесь расчёта решётки")?;
        let mut d = e.doc.clone();
        let meshes = &mut d.views.meshes;
        let id = match self.edit {
            Some(n) => n,
            None => meshes
                .iter()
                .map(|m| m.id)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or("Недопустимый номер сетки")?,
        };
        let label = |shape: usize| {
            format!(
                "Решётка {id} · {}",
                ["Гироид", "Крест", "Алмаз"].get(shape).unwrap_or(&"Ячейка")
            )
        };
        let name = meshes
            .iter()
            .find(|m| m.id == id)
            .filter(|m| {
                m.lattice
                    .as_ref()
                    .is_none_or(|old| m.name != label(old.shape))
            })
            .map_or_else(|| label(self.recipe.shape), |m| m.name.clone());
        let data = binary(mesh)?;
        let item = exchange::Stl::generated(id, name, &data, self.recipe.clone())?;
        d.views.tree.shown.insert(item.key(), true);
        if let Some(p) = meshes.iter_mut().find(|m| m.id == id) {
            *p = item;
        } else {
            meshes.push(item);
        }
        exchange::validate(meshes)?;
        d.hidden.retain(|&j| j != i);
        if self.hide {
            d.hidden.push(i);
        }
        d.selected = (0..d.parts.len()).find(|j| !d.hidden.contains(j));
        let rev = e.doc.revision;
        e.solo = false;
        e.change(d);
        if rev == e.doc.revision {
            return Err(e.message.clone().into());
        }
        e.message = format!("Объёмная решётка · {} треугольников", mesh.triangles.len());
        Ok(())
    }
    fn export(&self) -> Result<()> {
        use std::io::Write;
        let data = binary(self.mesh.as_ref().ok_or("Нет сетки")?)?;
        let mut path = std::path::PathBuf::from(self.export.trim());
        path.set_extension("stl");
        let mut f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)?;
        f.write_all(&data)?;
        f.flush()?;
        Ok(())
    }
    pub(in crate::editor) fn panel(&mut self, e: &mut Editor, ui: &mut Ui) -> bool {
        if !self.started {
            self.started = true;
            let id = e.selected_stl().filter(|id| {
                e.doc
                    .views
                    .meshes
                    .iter()
                    .any(|m| m.lattice.is_some() && m.id == *id)
            });
            self.load(e, id);
        }
        let mut panel =
            settings::Form::begin(ui, "cell3", "Объёмная решётка", !self.error.is_empty());
        if panel.reset {
            self.load(e, None);
        }
        let mut save = false;
        let picking = self.picking;
        panel.body(ui, "lattice", |ui| {
            let mut id = self.edit;
            let mut meshes = vec![(None, "Новая решётка", true)];
            for m in &e.doc.views.meshes {
                if m.lattice.is_some() {
                    meshes.push((Some(m.id), m.name.as_str(), true));
                }
            }
            if meshes.len() > 1 {
                settings::field(ui, "Изменить", |ui| {
                    settings::combo(ui, "lattice-id", &mut id, &meshes)
                });
                if id != self.edit {
                    self.load(e, id);
                }
            }
            let mut chosen = self.index;
            let names: Vec<_> = (0..e.doc.parts.len())
                .map(|i| e.doc.name(i).to_string())
                .collect();
            let mut bodies = vec![(None, "Выбрать тело", true)];
            bodies.extend(
                names
                    .iter()
                    .enumerate()
                    .map(|(i, name)| (Some(i), name.as_str(), true)),
            );
            settings::field(ui, "Тело", |ui| {
                settings::combo(ui, "lattice-body", &mut chosen, &bodies)
            });
            if chosen != self.index {
                self.select(e, chosen);
            }
            let r = &mut self.recipe;
            settings::field(ui, "Ячейка", |ui| {
                settings::combo(
                    ui,
                    "cell-type",
                    &mut r.shape,
                    &[(0, "Гироид", true), (1, "Крест", true), (2, "Алмаз", true)],
                )
            });
            num(ui, "Размер", &mut r.pitch, "мм", 0.001..=1e6);
            ui.collapsing("Смещение и поворот", |ui| {
                ui.checkbox(&mut r.local_axes, "В осях тела")
                    .on_hover_text("Поворачивать ячейки и градиент вместе с деталью");
                for (j, k) in ["X", "Y", "Z"].iter().enumerate() {
                    num(ui, &format!("Сдвиг {k}"), &mut r.shift[j], "мм", -1e6..=1e6);
                }
                for (j, k) in ["X", "Y", "Z"].iter().enumerate() {
                    num(
                        ui,
                        &format!("Вокруг {k}"),
                        &mut r.rotation[j],
                        "°",
                        -360. ..=360.,
                    );
                }
            });
            ui.separator();
            ui.strong("Заполнение");
            settings::field(ui, "Плотность", |ui| {
                settings::combo(
                    ui,
                    "distribution",
                    &mut r.gradient,
                    &[(false, "Равномерно", true), (true, "Градиент", true)],
                )
            });
            num(
                ui,
                if r.gradient {
                    "В начале"
                } else {
                    "Объёмная доля"
                },
                &mut r.density,
                "%",
                1. ..=100.,
            );
            if r.gradient {
                num(ui, "В конце", &mut r.end, "%", 1. ..=100.);
                ui.horizontal(|ui| {
                    for (j, k) in ["X", "Y", "Z"].iter().enumerate() {
                        let mut axis = [0.; 3];
                        axis[j] = 1.;
                        if ui.selectable_value(&mut r.along, axis, *k).clicked() {
                            self.picking = 0;
                        }
                    }
                    if ui.selectable_label(self.picking == 1, "По ребру").clicked() {
                        self.picking = if self.picking == 1 { 0 } else { 1 };
                    }
                    if ui
                        .button("↔")
                        .on_hover_text("Обратить направление")
                        .clicked()
                    {
                        r.along = r.along.map(|x| -x);
                    }
                });
            } else if self.picking == 1 {
                self.picking = 0;
            }
            num(ui, "Оболочка", &mut r.shell, "мм", 0. ..=1e6);
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(
                        self.picking == 2,
                        format!("Зона у граней · {}", r.faces.len()),
                    )
                    .clicked()
                {
                    self.picking = if self.picking == 2 { 0 } else { 2 };
                }
                if !r.faces.is_empty() && ui.small_button("Сбросить").clicked() {
                    r.faces.clear();
                    self.picking = 0;
                }
            });
            if self.picking != 0 {
                ui.small(if self.picking == 1 {
                    "Выберите прямое ребро на исходном теле."
                } else {
                    "Укажите грани на теле. Повторный щелчок снимает выбор."
                });
                if ui.button("Завершить выбор").clicked() {
                    self.picking = 0;
                }
            }
            if !r.faces.is_empty() {
                num(ui, "В зоне", &mut r.local, "%", 1. ..=100.);
                num(ui, "Глубина", &mut r.depth, "мм", 0. ..=1e6);
                num(ui, "Переход", &mut r.blend, "мм", 0. ..=1e6);
            }
            ui.separator();
            settings::field(ui, "Качество", |ui| {
                settings::combo(
                    ui,
                    "precision",
                    &mut r.resolution,
                    &[
                        (8, "Черновое", true),
                        (12, "Стандартное", true),
                        (16, "Высокое", true),
                        (24, "Точное", true),
                    ],
                )
            });
            if ui
                .checkbox(&mut self.preview, "Предпросмотр на модели")
                .changed()
            {
                e.texture = None;
            }
            ui.checkbox(&mut self.hide, "Скрыть исходное тело");
            if let Some(m) = &self.mesh {
                ui.small(format!("Сетка STL · {} треугольников", m.triangles.len()));
            }
            ui.collapsing("Сохранить копию STL", |ui| {
                ui.add(TextEdit::singleline(&mut self.export).hint_text("Путь к новому файлу STL"));
                save = ui
                    .add_enabled(
                        self.mesh.is_some() && !self.export.trim().is_empty(),
                        Button::new("Записать STL"),
                    )
                    .clicked();
            });
        });
        if picking != self.picking {
            e.texture = None;
        }
        if self.index.is_some_and(|i| {
            e.doc
                .parts
                .get(i)
                .is_none_or(|p| p.spec.model_id != self.recipe.source)
        }) {
            self.select(e, None);
        }
        if let Some(i) = self.index {
            let key = (e.doc.revision, self.recipe.clone());
            if self.last.as_ref() != Some(&key) {
                self.mesh = None;
                self.error.clear();
                e.texture = None;
                if !self.delay.defer(ui.ctx(), true) {
                    self.last = Some(key);
                    match generate(&e.doc.parts[i], &self.recipe) {
                        Ok(m) => self.mesh = Some(Rc::new(m)),
                        Err(err) => self.error = err.to_string(),
                    }
                    ui.ctx().request_repaint();
                }
            }
        }
        if save {
            match self.export() {
                Ok(()) => {
                    self.error.clear();
                    e.message = "Файл STL сохранён".into();
                }
                Err(err) => self.error = err.to_string(),
            }
        }
        let enabled = self.mesh.is_some() && self.picking == 0;
        panel.finish(ui, enabled, &self.error);
        if panel.cancel {
            return false;
        }
        if enabled && panel.apply {
            match self.commit(e) {
                Ok(()) => return false,
                Err(err) => self.error = err.to_string(),
            }
        }
        true
    }
    pub(in crate::editor) fn overlay(
        &mut self,
        e: &mut Editor,
        ui: &mut Ui,
        res: &Response,
        p: &Painter,
        fit: bool,
        handle: &mut modify::Handle,
    ) {
        let rect = res.rect;
        let Some(proj) = e.scene_projection(rect) else {
            return;
        };
        let xy = |q| screen(q, proj, rect);
        if let Some(i) = self.index
            && let Some(part) = e.doc.parts.get(i)
            && let Some((lo, hi)) = part.world_box()
        {
            if self.picking == 0 {
                let base = [lo[0], lo[1], hi[2]];
                let d = [1., 0., 0.];
                let end = add(base, d, self.recipe.pitch);
                p.line_segment([xy(base), xy(end)], Stroke::new(2., ui.colors().accent));
                if handle.show(
                    ui,
                    res,
                    xy(end),
                    xy(add(end, d, 1.)) - xy(end),
                    &mut self.recipe.pitch,
                    "мм",
                    0.001..=1e6,
                ) {
                    return;
                }
            } else {
                for (j, f) in part.mesh.edge_faces.iter().enumerate() {
                    if f.iter().any(|k| self.recipe.faces.contains(k)) {
                        p.add(Shape::line(
                            part.mesh.edges[j]
                                .iter()
                                .map(|q| xy([q.x, q.y, q.z]))
                                .collect(),
                            Stroke::new(2., ui.colors().accent),
                        ));
                    }
                }
            }
        }
        if fit {
            return;
        }
        let Some(q) = res.hover_pos() else {
            return;
        };
        let Some(h) = e
            .hits_at(rect, q)
            .ok()
            .and_then(|v| v.into_iter().find(|h| !h.is_cut()))
        else {
            return;
        };
        if self.picking != 0 && Some(h.body) != self.index {
            return;
        }
        if self.picking == 1 {
            let m = &e.doc.parts[h.body].mesh;
            if let Some(id) = edge_at(m, h.id, q, rect, proj)
                && let Ok(k) = detail::EdgeKey::from(m, id)
                && let [a, b] = k.ends
                && let Some(d) = unit(add(b, a, -1.))
            {
                p.line_segment([xy(a), xy(b)], Stroke::new(3., ui.colors().accent));
                if res.clicked() {
                    if m.edges[id].iter().any(|q| {
                        let v = cross(d, add([q.x, q.y, q.z], a, -1.));
                        dot(v, v) > 1e-10
                    }) {
                        self.error = "Выберите прямое ребро".into();
                        return;
                    }
                    self.recipe.along = if self.recipe.local_axes
                        && let Some(i) = self.index
                    {
                        assembly::Pose::default()
                            .relative(e.doc.parts[i].spec.component.pose)
                            .dir(d)
                    } else {
                        d
                    };
                    self.picking = 0;
                    e.texture = None;
                }
            }
        } else {
            if self.picking == 2 || self.index != Some(h.body) {
                e.preview_hit(res, h);
            }
            if res.clicked() {
                if self.picking == 2 {
                    if let Some(j) = self.recipe.faces.iter().position(|f| *f == h.id) {
                        self.recipe.faces.remove(j);
                    } else if self.recipe.faces.len() < 128 {
                        self.recipe.faces.push(h.id);
                    }
                } else {
                    self.select(e, Some(h.body));
                }
                ui.ctx().request_repaint();
            }
        }
    }
}
fn num(ui: &mut Ui, name: &str, v: &mut f64, unit: &str, range: std::ops::RangeInclusive<f64>) {
    settings::field(ui, name, |ui| {
        settings::measure(ui, ui.max_rect(), v, true, unit, 1., range)
    })
}
