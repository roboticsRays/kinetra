use super::*;

fn count_box(ui: &mut Ui, name: &str, v: &mut usize, min: usize) {
    let mut value = *v as f64;
    settings::field(ui, name, |ui| {
        settings::measure(
            ui,
            ui.max_rect(),
            &mut value,
            false,
            "",
            1.,
            min as f64..=100.,
        )
    });
    *v = value.round() as usize;
}
fn dimension(ui: &mut Ui, label: &str, v: &mut f64, unit: &str, lo: f64, hi: f64) {
    settings::field(ui, label, |ui| {
        settings::measure(ui, ui.max_rect(), v, false, unit, 1., lo..=hi)
    });
}
impl Form {
    fn reference_row(&mut self, ui: &mut Ui, i: usize) {
        let key = self.key;
        let name = match key {
            "radial" => "Ось вращения",
            "pattern.path" => "Траектория",
            _ => ["Направление 1", "Направление 2"][i],
        };
        let pick = Pick::Axis(i);
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.pattern.pick == pick, RichText::new(name).strong())
                .on_hover_text("Выбрать на модели")
                .clicked()
            {
                self.pattern.pick = pick;
                self.error.clear();
            }
            if key != "pattern.path" {
                for j in 0..3 {
                    let g = Guide::axis(j);
                    let active = self.pattern.confirmed
                        && self.direction(i) == g.dir
                        && self.pattern.refs[i]
                            .as_ref()
                            .is_none_or(|a| a.title == g.title);
                    if ui.selectable_label(active, &g.title).clicked() {
                        if let Err(err) = self.choose_guide(i, g, None) {
                            self.error = err.to_string()
                        } else if key == "radial" {
                            self.pattern.refs[0] = None;
                            self.v[1] = 0.;
                            self.v[2] = 0.;
                        }
                    }
                }
            }
        });
        if let Some(title) = self.pattern.refs[i].as_ref().map(|g| g.title.clone())
            && (title.len() > 1 || key == "pattern.path")
        {
            ui.horizontal(|ui| {
                if ui.small_button("×").on_hover_text("Убрать опору").clicked() {
                    self.pattern.refs[i] = None;
                    if i == 0 {
                        self.pattern.confirmed = false;
                        self.pattern.route = None;
                    } else {
                        self.count_y = 1;
                    }
                    self.pattern.pick = pick;
                } else {
                    ui.add(Label::new(RichText::new(&title).color(ui.colors().accent)).truncate())
                        .on_hover_text(&title);
                }
            });
            if self.pattern.refs[i]
                .as_ref()
                .is_some_and(|g| g.binding.is_none())
            {
                ui.small("Для автоматического пересчёта выберите опору заново.");
            }
        }
    }
    fn count_and_length(&mut self, ui: &mut Ui, i: usize) {
        let p = &mut self.pattern;
        let n = if i == 0 {
            &mut self.count
        } else {
            &mut self.count_y
        };
        count_box(
            ui,
            if i == 0 {
                "Количество"
            } else {
                "Рядов"
            },
            n,
            if i == 0 { 2 } else { 1 },
        );
        let path = self.key == "pattern.path";
        dimension(
            ui,
            if p.extent { "Длина" } else { "Шаг" },
            &mut self.v[i],
            "мм",
            -1e6,
            1e6,
        );
        ui.horizontal(|ui| {
            if ui
                .small_button("Развернуть")
                .on_hover_text("Изменить направление")
                .clicked()
            {
                self.v[i] = -self.v[i];
                if path && let Some(route) = &p.route {
                    p.start = route.length - p.start;
                }
            }
            if ui.checkbox(&mut p.both[i], "Симметрично").changed()
                && path
                && let Some(route) = &p.route
            {
                p.start = if p.both[i] {
                    route.length / 2.
                } else if self.v[i] < 0. {
                    route.length
                } else {
                    0.
                };
                let full = route.available(p.start, self.v[i] < 0., p.both[i]);
                self.v[i] = self.v[i].signum()
                    * if p.extent {
                        full
                    } else {
                        let seam = if !route.closed {
                            0.
                        } else if p.both[i] {
                            0.5
                        } else {
                            1.
                        };
                        full / ((*n - 1) as f64 + seam)
                    };
            }
        });
    }
    fn radial_fields(&mut self, ui: &mut Ui, e: &Editor) {
        self.reference_row(ui, 0);
        count_box(ui, "Количество", &mut self.count, 2);
        ui.horizontal(|ui| {
            let full = self.v[0].abs() == 360.;
            if ui.selectable_label(full, "Полный").clicked() {
                self.v[0] = 360.;
                self.pattern.both[0] = false;
            }
            if ui
                .selectable_label(!full && !self.pattern.both[0], "Часть")
                .clicked()
            {
                if full {
                    self.v[0] = 180.;
                }
                self.pattern.both[0] = false;
            }
            if ui
                .selectable_label(!full && self.pattern.both[0], "Симметрично")
                .clicked()
            {
                if self.v[0].abs() >= 180. {
                    self.v[0] = 90.;
                }
                self.pattern.both[0] = true;
            }
        });
        dimension(
            ui,
            if self.pattern.both[0] {
                "В каждую сторону"
            } else {
                "Угол"
            },
            &mut self.v[0],
            "°",
            -360.,
            360.,
        );
        if self.v[0].abs() == 360. {
            self.pattern.both[0] = false;
        }
        if ui.button("Сменить направление").clicked() {
            self.v[0] = -self.v[0];
        }
        if self.pattern.refs[0].is_none() {
            for j in 1..=2 {
                let a = (self.pattern.axes[0] + j) % 3;
                dimension(
                    ui,
                    ["Центр X", "Центр Y", "Центр Z"][a],
                    &mut self.v[j],
                    "мм",
                    -1e6,
                    1e6,
                );
            }
            if let Some(h) = e.current_hit()
                && ui.button("Через выбранную точку").clicked()
            {
                for j in 1..=2 {
                    self.v[j] = h.point[(self.pattern.axes[0] + j) % 3];
                }
                self.pattern.confirmed = true;
                self.pattern.pick = Pick::Ready;
                self.pattern.fit = true;
            }
        }
    }
    fn fields(&mut self, e: &mut Editor, ui: &mut Ui) -> bool {
        let mut ids = self.pattern.sources(e);
        let mut linked = false;
        ui.spacing_mut().interact_size.y = ui.spacing().interact_size.y.min(30.);
        ui.spacing_mut().item_spacing.y = ui.spacing().item_spacing.y.min(5.);
        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    self.pattern.pick == Pick::Bodies,
                    RichText::new("Тела").strong(),
                )
                .clicked()
            {
                self.pattern.pick = Pick::Bodies;
            }
            ui.label(format!("Выбрано · {}", ids.len()));
            if ui.small_button("Все").clicked() {
                ids = (0..e.doc.parts.len())
                    .filter(|&j| e.in_scene(j) && self.pattern.eligible(e, j))
                    .collect();
                e.pick_group(ids.clone());
                self.pattern.pick = if self.pattern.confirmed {
                    Pick::Ready
                } else {
                    Pick::Axis(0)
                };
            }
            if ui.small_button("Сбросить").clicked() {
                ids.clear();
                e.pick_group(vec![]);
                self.pattern.pick = Pick::Bodies;
            }
        });
        let text = match self.pattern.pick {
            Pick::Bodies => "Выберите тело на модели. Ctrl + щелчок добавляет или убирает тела.",
            Pick::Axis(_) if self.key == "pattern.path" => {
                "Укажите ребро тела или линию эскиза. Ctrl + щелчок меняет выбор тел."
            }
            Pick::Axis(_) if self.key == "radial" => {
                "Выберите ось, прямое или круглое ребро, цилиндрическую грань. Ctrl + щелчок добавляет тела."
            }
            Pick::Axis(_) => "Выберите ось, ребро или линию эскиза. Ctrl + щелчок добавляет тела.",
            Pick::Ready if self.pattern.show_checks => {
                "Снимите галочку на модели, чтобы исключить копию. Поставьте её снова, чтобы вернуть копию."
            }
            Pick::Ready => {
                "Тяните стрелку для размера, маркер × для количества. Ctrl + щелчок меняет выбор тел."
            }
        };
        ui.colored_label(ui.colors().accent, text);
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.pattern.preview, "Предпросмотр");
            if ui.small_button("Вписать массив").clicked() {
                self.pattern.fit = true;
            }
        });
        self.check_controls(ui);
        ui.separator();
        if self.key == "radial" {
            self.radial_fields(ui, e);
        } else {
            let old = self.pattern.extent;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.pattern.extent, false, "Шаг");
                ui.selectable_value(&mut self.pattern.extent, true, "Общая длина");
            });
            if old != self.pattern.extent {
                for (i, n) in [self.count, self.count_y].into_iter().enumerate() {
                    let mut k = (n - 1).max(1) as f64;
                    if i == 0
                        && let Some(route) = &self.pattern.route
                        && route.closed
                    {
                        let half = if self.pattern.both[0] { 0.5 } else { 1. };
                        let all = route.length * half;
                        let pitch = all / (k + half);
                        if (self.v[i].abs() - if old { all } else { pitch }).abs() < 1e-7 {
                            k += half;
                        }
                    }
                    self.v[i] *= if old { 1. / k } else { k };
                }
            }
            for i in 0..if self.key == "array" { 2 } else { 1 } {
                ui.push_id(i, |ui| {
                    self.reference_row(ui, i);
                    self.count_and_length(ui, i);
                });
            }
            if self.key == "pattern.path" {
                if self.pattern.refs[0]
                    .as_ref()
                    .is_some_and(|g| g.binding.is_none())
                {
                    ui.small("Сохранена форма пути. Выберите траекторию один раз для автоматического перестроения.");
                }
                if let Some(route) = &self.pattern.route {
                    let l = route.length;
                    dimension(ui, "Начало", &mut self.pattern.start, "мм", 0., l);
                    if ui.button(format!("Весь путь · {l:.2} мм")).clicked() {
                        self.pattern.extent = true;
                        self.pattern.start = if self.pattern.both[0] { l * 0.5 } else { 0. };
                        self.v[0] =
                            route.available(self.pattern.start, false, self.pattern.both[0]);
                    }
                }
                ui.checkbox(&mut self.pattern.follow, "Ориентация по пути");
                if self.pattern.edit.is_none() && !e.doc.sketches.is_empty() {
                    linked = ui
                        .button("Связанный массив по эскизу")
                        .on_hover_text(
                            "Открыть параметрический массив с выбором кривых эскиза по порядку",
                        )
                        .clicked();
                }
            }
        }
        ui.separator();
        if self.pattern.confirmed && self.placements(&e.doc, ids.len()).is_ok() {
            let count = self
                .layout()
                .cells()
                .filter(|cell| !self.pattern.excluded.contains(cell))
                .count();
            ui.small(format!(
                "Групп с оригиналом · {}    Копий · {}",
                count + 1,
                count * ids.len()
            ));
        }
        linked
    }
    pub(in super::super) fn pattern_panel(
        &mut self,
        e: &mut Editor,
        ui: &mut Ui,
        mut panel: settings::Form,
    ) -> bool {
        let initial = (self.v, self.count, self.count_y);
        let mut linked = false;
        panel.body(ui, ("pattern", self.key), |ui| {
            if self.pattern.edit.is_some() {
                ui.strong("Редактирование массива");
            }
            linked = self.fields(e, ui);
        });
        let ids = self.pattern.sources(e);
        if linked {
            self.pattern.restore_view(e);
            e.last_action = Some("pattern.path");
            e.repeat_model();
            return false;
        }
        if initial != (self.v, self.count, self.count_y) {
            self.error.clear();
        }
        let valid = self.placements(&e.doc, ids.len());
        let err = if !self.error.is_empty() {
            self.error.clone()
        } else if !self.pattern.confirmed || ids.is_empty() {
            String::new()
        } else {
            valid
                .as_ref()
                .err()
                .map(|s| s.to_string())
                .unwrap_or_default()
        };
        panel.finish(ui, valid.is_ok() && self.pattern.confirmed, &err);
        if panel.cancel {
            self.pattern.restore_view(e);
            return false;
        }
        if panel.apply {
            match self.run(e) {
                Ok(()) => {
                    e.camera.pan = [0.; 2];
                    e.camera.zoom = 1.;
                    return false;
                }
                Err(err) => { e.offer_binding(&*err); self.error = err.to_string(); },
            }
        }
        true
    }
}
