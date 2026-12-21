use super::*;

pub(super) struct Sketch {
    pub index: usize,
    pub id: u64,
    pub curves: Vec<Curve>,
    pub lines: Vec<Vec<[f32; 3]>>,
}
impl Sketch {
    fn new(index: usize, p: &Profile) -> Result<Self> {
        let book = p.book.as_ref().ok_or("Нет журнала эскиза")?;
        let curves = curves(book, &p.variables, Pose::from_frame(p.sketch_frame()), None)?;
        let lines = curves
            .iter()
            .map(|c| {
                Ok(kernel::path_polyline(&c.spans)?
                    .into_iter()
                    .map(|p| [p.x as f32, p.y as f32, p.z as f32])
                    .collect())
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            index,
            id: p.model_id,
            curves,
            lines,
        })
    }
}

#[derive(Clone)]
pub(in crate::editor::model3) struct State {
    pub(super) sketches: Rc<Vec<Sketch>>,
    revision: Option<u64>,
    seed: Option<String>,
    auto: bool,
    wall: V,
    cached: Option<(Op, Target, u64)>,
    pub(super) trial: Option<Rc<Document>>,
    pub(super) render: Option<(Camera, [usize; 2], TextureHandle)>,
    pub(super) guide: Rc<Vec<[f32; 3]>>,
    pub(super) preview: bool,
}
impl State {
    pub(in crate::editor::model3) fn new(op: &Op) -> Self {
        let ids = op.args["curves"].as_array();
        Self {
            sketches: Default::default(),
            revision: None,
            seed: op.args["curves"][0].as_str().map(str::to_owned),
            auto: ids.is_none_or(|a| a.len() != 1),
            wall: op.args.get("wall").cloned().unwrap_or(V::Null),
            cached: None,
            trial: None,
            render: None,
            preview: true,
            guide: Rc::default(),
        }
    }

    pub(super) fn select(
        &mut self,
        op: &mut Op,
        doc: &Document,
        index: usize,
        seed: usize,
        extend: bool,
    ) -> Result<()> {
        let sk = self
            .sketches
            .iter()
            .find(|s| s.index == index)
            .ok_or("Эскиз потерян")?;
        let c = &sk.curves[seed];
        let same = op.sections.first().is_some_and(|s| s.id == sk.id);
        let ids = if same && extend {
            let mut ids = serde_json::from_value::<Vec<String>>(op.args["curves"].clone())?;
            if ids.contains(&c.id) {
                ids.retain(|v| v != &c.id)
            } else {
                ids.push(c.id.clone())
            }
            self.auto = false;
            ids
        } else if self.auto {
            chain(&sk.curves, seed)
                .iter()
                .map(|(i, _)| sk.curves[*i].id.clone())
                .collect()
        } else {
            vec![c.id.clone()]
        };
        if !same {
            op.set_section(&doc.sketches[index], Pose::default(), 0)?;
        }
        self.seed = Some(c.id.clone());
        if op.args.get("section").is_none() {
            op.args["section"] = json!("circle");
        }
        op.args["curves"] = json!(ids);
        if ids.is_empty() {
            op.sections.clear();
        }
        Ok(())
    }

    fn path_ui(&mut self, ui: &mut Ui, panel: &mut Panel, e: &Editor) {
        let op = &mut panel.op;
        let mut pick = None;
        let src = op.sections.first().map(|s| s.id);
        let current = self.sketches.iter().find(|s| Some(s.id) == src);
        let count = op.args["curves"].as_array().map_or(0, Vec::len);
        let title = match current {
            Some(s) => format!("Эскиз {} · {}", s.index + 1, count),
            None if src == Some(0) => "Снимок эскиза".into(),
            _ => "Выбрать кривую".into(),
        };
        let mut clear = false;
        settings::field(ui, "Траектория", |ui| {
            ComboBox::from_id_salt("pipe-path")
                .width((ui.available_width() - if src.is_some() { 34. } else { 0. }).max(75.))
                .truncate()
                .selected_text(title)
                .show_ui(ui, |ui| {
                    for sk in self.sketches.iter() {
                        ui.strong(format!(
                            "Эскиз {} · {}",
                            sk.index + 1,
                            e.doc.plane_name(&e.doc.sketches[sk.index])
                        ));
                        for (i, c) in sk.curves.iter().enumerate() {
                            let on = Some(sk.id) == src
                                && op.args["curves"]
                                    .as_array()
                                    .is_some_and(|a| a.iter().any(|id| id == &c.id));
                            if ui
                                .selectable_label(on, format!("Кривая {} · {}", i + 1, c.id))
                                .clicked()
                            {
                                pick = Some((sk.index, i));
                            }
                        }
                    }
                });
            if src.is_some() {
                clear = ui
                    .button("×")
                    .on_hover_text("Снять выбор траектории")
                    .clicked();
            }
        });
        if clear {
            op.sections.clear();
            op.args.as_object_mut().unwrap().remove("curves");
            self.seed = None;
        }
        if ui.checkbox(&mut self.auto, "Выбирать цепочку").changed()
            && let Some(sk) = current
            && let Some(i) = sk
                .curves
                .iter()
                .position(|c| Some(&c.id) == self.seed.as_ref())
        {
            pick = Some((sk.index, i));
        }
        if let Some((index, i)) = pick {
            if let Err(err) = self.select(op, &e.doc, index, i, false) {
                panel.error = err.to_string();
            }
        }
        if self.sketches.is_empty() && op.sections.is_empty() {
            ui.small("Завершите эскиз с линией или дугой.");
        } else if op.sections.is_empty() {
            ui.small("Щёлкните по кривой эскиза в 3D-виде или выберите её из списка.");
        } else {
            ui.small(format!(
                "Кривых в пути — {count}. Ctrl + щелчок меняет выбор."
            ));
        }
        let mut fraction = op.args["fraction"].as_f64().unwrap_or(1.);
        let before = fraction;
        settings::field(ui, "Доля пути", |ui| {
            settings::measure(
                ui,
                ui.max_rect(),
                &mut fraction,
                false,
                "",
                0.05,
                0.001..=1.,
            );
        });
        if before != fraction {
            op.args["fraction"] = json!(fraction);
        }
        let mut reverse = op.args["reverse"] == true;
        if ui.checkbox(&mut reverse, "Обратное направление").changed() {
            op.args["reverse"] = json!(reverse);
        }
    }

    fn profile_ui(&mut self, ui: &mut Ui, op: &mut Op) {
        let mut section = op.args["section"].as_str().unwrap_or("circle");
        let before = section;
        settings::field(ui, "Профиль", |ui| {
            settings::combo(
                ui,
                "pipe-section",
                &mut section,
                &[
                    ("circle", "Круг", true),
                    ("square", "Квадрат", true),
                    ("triangle", "Треугольник", true),
                    ("hexagon", "Шестигранник", true),
                ],
            );
        });
        let name = match section {
            "circle" => "Диаметр",
            "hexagon" => "Между гранями",
            _ => "Сторона",
        };
        if section != before {
            op.args["section"] = json!(section);
        }
        dimension(ui, name, &mut op.args["diameter"]);
        let mut hollow = op.args.get("wall").is_some();
        if ui.checkbox(&mut hollow, "Полая труба").changed() {
            if hollow {
                op.args["wall"] = if self.wall.is_null() {
                    json!(op.args["diameter"].as_f64().unwrap_or(4.) * 0.25)
                } else {
                    self.wall.clone()
                };
            } else {
                self.wall = op.args.as_object_mut().unwrap().remove("wall").unwrap();
            }
        }
        if hollow {
            dimension(ui, "Толщина стенки", &mut op.args["wall"]);
            if let (Some(size), Some(w)) = (op.args["diameter"].as_f64(), op.args["wall"].as_f64())
            {
                let factor = if op.args["section"] == "triangle" {
                    2. * 3_f64.sqrt()
                } else {
                    2.
                };
                let before = (size - factor * w).max(0.);
                let mut inside = before;
                let name = match op.args["section"].as_str().unwrap_or("circle") {
                    "circle" => "Ø отверстия",
                    _ => "Отверстие",
                };
                settings::number(ui, name, &mut inside, false, true, true);
                if inside != before {
                    op.args["wall"] = json!((size - inside) / factor);
                }
            }
        }
    }

    fn refresh(&mut self, panel: &mut Panel, e: &Editor) {
        let key = (panel.op.clone(), panel.target, e.doc.revision);
        if self.cached.as_ref() == Some(&key) {
            return;
        }
        self.cached = Some(key);
        self.render = None;
        self.trial = None;
        self.guide = Rc::default();
        panel.error.clear();
        if panel.op.sections.is_empty() {
            return;
        }
        let mut op = panel.op.clone();
        if op.sync_sections(Some(&e.doc), Pose::default()).is_ok()
            && let Ok(path) = op.pipe_path()
            && let Ok(points) = kernel::path_polyline(&path)
        {
            let pose = match panel.target {
                Target::Edit(i, None) => e
                    .doc
                    .parts
                    .get(i)
                    .map(|p| p.spec.component.pose)
                    .unwrap_or_default(),
                _ => Pose::default(),
            };
            self.guide = Rc::new(
                points
                    .into_iter()
                    .map(|q| pose.point([q.x, q.y, q.z]).map(|v| v as f32))
                    .collect(),
            );
        }
        match panel.clone().compute(e.doc.clone()) {
            Ok(doc) => self.trial = Some(Rc::new(doc)),
            Err(err) => panel.error = err.to_string(),
        }
    }
}

fn dimension(ui: &mut Ui, name: &str, v: &mut V) {
    if let Some(mut n) = v.as_f64() {
        let before = n;
        settings::number(ui, name, &mut n, false, true, true);
        if n != before {
            *v = json!(n);
        }
    } else {
        settings::field(ui, name, |ui| field(ui, v, ui.available_width() - 6.));
    }
}

impl Panel {
    pub(in crate::editor::model3) fn pipe_trial(&self, revision: u64) -> Option<Document> {
        let state = self.pipe.as_ref()?;
        let (op, target, version) = state.cached.as_ref()?;
        if *version != revision || *target != self.target || *op != self.op {
            return None;
        }
        state.trial.as_deref().cloned()
    }

    pub(in crate::editor::model3) fn pipe_ready(&self) -> bool {
        self.pipe
            .as_ref()
            .is_none_or(|p| p.trial.is_some() && self.error.is_empty())
    }

    pub(in crate::editor::model3) fn pipe_settings(&mut self, ui: &mut Ui, e: &Editor) {
        let mut state = self.pipe.take().unwrap();
        if state.revision != Some(e.doc.revision) {
            state.sketches = Rc::new(
                e.doc
                    .sketches
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| Sketch::new(i, p).ok())
                    .filter(|s| !s.curves.is_empty())
                    .collect(),
            );
            state.revision = Some(e.doc.revision);
        }
        let before = self.op.args.clone();
        let spacing = ui.spacing_mut();
        spacing.interact_size.y = spacing.interact_size.y.min(30.);
        spacing.item_spacing.y = spacing.item_spacing.y.min(5.);
        state.path_ui(ui, self, e);
        ui.separator();
        state.profile_ui(ui, &mut self.op);
        ui.separator();
        self.result_ui(ui, e);
        if ui.checkbox(&mut state.preview, "Предпросмотр").changed() {
            state.render = None;
        }
        if self.op.args != before && self.op.args.get("section").is_none() {
            self.op.args["section"] = json!("circle");
        }
        state.refresh(self, e);
        self.pipe = Some(state);
    }
}
