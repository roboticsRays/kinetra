use super::*;
fn unit_for(d: &Document, (i, k, j): AxisId) -> &'static str {
    if d.parts[i].spec.component.mates[k].kind.angular(j) {
        "°"
    } else {
        " мм"
    }
}
impl Tools {
    pub(super) fn defaults(&mut self, d: &Document, j: usize, id: AxisId) {
        self.values[j] = if unit_for(d, id) == "°" { 360. } else { 10. };
    }
    pub(super) fn add_track(&mut self, d: &Document, id: AxisId) {
        if self.tracks.iter().any(|(x, _)| *x == id) {
            return;
        }
        let (i, k, j) = id;
        let v = d.coordinate(id);
        let range = d.parts[i].spec.component.mates[k].ranges()[j];
        let dv = if unit_for(d, id) == "°" { 90. } else { 10. };
        let end = if range.clamp(v + dv) > v {
            range.clamp(v + dv)
        } else {
            range.clamp(v - dv)
        };
        self.tracks.push((id, vec![(0, v), (100, end)]));
    }
    fn axis_select(&mut self, ui: &mut Ui, d: &Document, j: usize) {
        let old = self.axes[j];
        ComboBox::from_id_salt(("coordinate", j))
            .width(motion::WIDTH)
            .selected_text(old.map_or_else(|| "Выберите соединение".into(), |id| d.axis_name(id)))
            .truncate()
            .show_ui(ui, |ui| {
                for id in d.channels() {
                    ui.selectable_value(&mut self.axes[j], Some(id), d.axis_name(id));
                }
            });
        if old != self.axes[j]
            && let Some(id) = self.axes[j]
        {
            self.defaults(d, j, id);
        }
    }
    pub(super) fn link(&self, d: &mut Document) -> Result<()> {
        let [Some(a), Some(b)] = self.axes else {
            return Err("Выберите две координаты движения".into());
        };
        let [x, y] = self.values;
        if x <= 0. || y <= 0. {
            return Err("Оба значения должны быть больше нуля".into());
        }
        d.add_motion_link(a, b, if self.reverse { -y / x } else { y / x })
    }
    pub(super) fn save_study(&self, d: &mut Document) -> Result<()> {
        if self.tracks.is_empty() || self.name.trim().is_empty() {
            return Err("Укажите имя и добавьте соединение".into());
        }
        let mut study = Study {
            name: self.name.trim().into(),
            tracks: vec![],
        };
        for (axis, points) in &self.tracks {
            if points.len() < 2 || points.windows(2).any(|p| p[0].0 >= p[1].0) {
                return Err("Для каждой координаты нужны разные шаги".into());
            }
            let (i, k, j) = *axis;
            let range = d.parts[i].spec.component.mates[k].ranges()[j];
            if points
                .iter()
                .any(|&(_, v)| !v.is_finite() || v.abs() > 1e6 || range.clamp(v) != v)
            {
                return Err(format!("{} · проверьте пределы", d.axis_name(*axis)).into());
            }
            study.tracks.push((d.bind_channel(*axis)?, points.clone()));
        }
        let studies = &mut d.views.mechanism.studies;
        if let Some(k) = self.study {
            studies[k] = study;
        } else {
            studies.push(study);
        }
        Ok(())
    }
    fn edit_study(&mut self, ui: &mut Ui, d: &Document) -> bool {
        let previous = self.study;
        ComboBox::from_id_salt("saved-studies")
            .width(motion::WIDTH)
            .selected_text(previous.map_or("Новое исследование", |k| {
                self.config.studies[k].name.as_str()
            }))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.study, None, "Новое исследование");
                for (i, s) in self.config.studies.iter().enumerate() {
                    ui.selectable_value(&mut self.study, Some(i), &s.name);
                }
            });
        if previous != self.study {
            self.playing = None;
            self.preview = false;
            self.step = 0.;
            self.tracks.clear();
            self.error.clear();
            if let Some(k) = self.study {
                let s = &self.config.studies[k];
                self.name = s.name.clone();
                for (ch, points) in &s.tracks {
                    if let Some(id) = ch.resolve(d) {
                        self.tracks.push((id, points.clone()));
                    } else {
                        self.error = "Часть соединений недоступна".into();
                    }
                }
            } else {
                self.name = format!("Движение {}", self.config.studies.len() + 1);
            }
        }
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.name)
                    .char_limit(90)
                    .desired_width(218.),
            );
            if let Some(k) = self.study
                && ui.button("Удалить").clicked()
            {
                self.config.studies.remove(k);
                self.study = None;
                return true;
            }
            false
        })
        .inner
    }
    pub(super) fn timeline(&mut self, ui: &mut Ui, d: &Document, now: f64) -> bool {
        if d.channels().is_empty() {
            ui.label("Создайте подвижное соединение для управления движением.");
        }
        if self.key == "link" {
            for j in 0..2 {
                ui.strong(["Первое движение", "Второе движение"][j]);
                self.axis_select(ui, d, j);
                if let Some(id) = self.axes[j] {
                    ui.add(
                        DragValue::new(&mut self.values[j])
                            .speed(0.1)
                            .range(0.0001..=1e6)
                            .suffix(unit_for(d, id)),
                    );
                }
            }
            ui.checkbox(&mut self.reverse, "Обратить направление");
            if self.values[0] > 0. {
                ui.label(format!(
                    "Отношение   1  :  {:.5}",
                    self.values[1] / self.values[0]
                ));
            }
            ui.separator();
            for (k, l) in self.config.links.iter().enumerate() {
                let [a, b] = l.ends.map(|ch| {
                    ch.resolve(d)
                        .map_or_else(|| "Недоступно".into(), |id| d.axis_name(id))
                });
                if ui
                    .horizontal_wrapped(|ui| {
                        let remove = ui
                            .small_button("×")
                            .on_hover_text("Удалить связь")
                            .clicked();
                        ui.label(format!("{a}  ↔  {b}  ({:.4})", l.ratio));
                        remove
                    })
                    .inner
                {
                    self.config.links.remove(k);
                    return true;
                }
            }
        } else {
            if self.edit_study(ui, d) {
                return true;
            }
            self.axis_select(ui, d, 0);
            if ui.button("Добавить движение").clicked()
                && let Some(id) = self.axes[0]
            {
                self.add_track(d, id);
            }
            let mut drop = None;
            for (idx, (id, points)) in self.tracks.iter_mut().enumerate() {
                ui.push_id(idx, |ui| {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("×").clicked() {
                            drop = Some(idx);
                        }
                        ui.strong(d.axis_name(*id));
                    });
                    if let Some(step) = track_curve(ui, points, self.step) {
                        self.step = step;
                        self.playing = None;
                        self.preview = true;
                    }
                    let mut remove = None;
                    for (n, (step, value)) in points.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label("Шаг");
                            ui.add(DragValue::new(step).range(0..=100));
                            ui.add(DragValue::new(value).speed(0.1).suffix(unit_for(d, *id)));
                            if ui.small_button("−").clicked() {
                                remove = Some(n);
                            }
                        });
                    }
                    if let Some(n) = remove {
                        points.remove(n);
                    }
                    points.sort_by_key(|p| p.0);
                    if ui.small_button("+ Точка на текущем шаге").clicked() {
                        let n = self.step.round() as u32;
                        let v =
                            interpolate(points, self.step).unwrap_or_else(|_| d.coordinate(*id));
                        if !points.iter().any(|p| p.0 == n) {
                            points.push((n, v));
                            points.sort_by_key(|p| p.0);
                        }
                    }
                });
            }
            if let Some(i) = drop {
                self.tracks.remove(i);
            }
        }
        ui.separator();
        ui.spacing_mut().slider_width = 220.;
        if ui
            .add(
                eframe::egui::Slider::new(&mut self.step, 0.0..=100.)
                    .text("Шаг")
                    .fixed_decimals(0),
            )
            .changed()
        {
            self.preview = true;
            self.playing = None;
        }
        ui.horizontal(|ui| {
            if ui
                .button(if self.playing.is_some() {
                    "Пауза"
                } else {
                    "Пуск"
                })
                .clicked()
            {
                if self.playing.is_some() {
                    self.playing = None;
                } else {
                    if self.step >= 100. {
                        self.step = 0.;
                    }
                    self.playing = Some(now - self.step / 20.);
                    self.preview = true;
                }
            }
            if ui.button("Сброс").clicked() {
                self.step = 0.;
                self.playing = None;
                self.preview = false;
                self.error.clear();
            }
            ui.checkbox(&mut self.repeat, "Повторять");
        });
        false
    }
    pub(super) fn sample(&mut self, d: &Document, now: f64) -> Result<Document> {
        if let Some(t) = self.playing {
            self.step = (now - t) * 20.;
            if self.step >= 100. {
                if self.repeat {
                    self.playing = Some(now);
                    self.step = 0.;
                } else {
                    self.step = 100.;
                    self.playing = None;
                }
            }
        }
        if self.key == "link" {
            let mut temp = d.clone();
            self.link(&mut temp)?;
            let id = self.axes[0].unwrap();
            temp.sample_axes(&[(id, temp.coordinate(id) + self.values[0] * self.step / 100.)])
        } else {
            let samples = self
                .tracks
                .iter()
                .map(|(id, points)| Ok((*id, interpolate(points, self.step)?)))
                .collect::<Result<Vec<_>>>()?;
            d.sample_axes(&samples)
        }
    }
}

// One strip per coordinate: angle and length deliberately use independent scales.
fn track_curve(ui: &mut Ui, points: &[(u32, f64)], step: f64) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    let (r, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 68.), Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(r, 5., ui.colors().pair(Color32::from_rgb(241, 246, 254), ui.colors().wash));
    let graph = r.shrink(8.);
    let lo = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let hi = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let x = |t: f64| graph.left() + graph.width() * (t / 100.).clamp(0., 1.) as f32;
    let y = |v: f64| {
        if hi - lo < 1e-8 {
            graph.center().y
        } else {
            graph.bottom() - graph.height() * ((v - lo) / (hi - lo)) as f32
        }
    };
    for k in 0..=4 {
        p.vline(
            x(k as f64 * 25.),
            graph.y_range(),
            Stroke::new(1., ui.colors().pair(Color32::from_rgb(211, 225, 249), ui.colors().border)),
        );
    }
    for pair in points.windows(2) {
        let at = |(k, v): (u32, f64)| pos2(x(k as f64), y(v));
        p.line_segment([at(pair[0]), at(pair[1])], Stroke::new(2., motion::BLUE));
    }
    for &(k, v) in points {
        p.circle_filled(pos2(x(k as f64), y(v)), 3.5, motion::BLUE);
    }
    p.vline(
        x(step),
        r.y_range(),
        Stroke::new(1.5, Color32::from_rgb(12, 143, 119)),
    );
    if let Ok(q) = interpolate(points, step) {
        let at = pos2(x(step), y(q));
        p.circle_filled(at, 5., Color32::WHITE);
        p.circle_stroke(at, 4., Stroke::new(2., Color32::from_rgb(12, 143, 119)));
    }
    if response.dragged() || response.clicked() {
        let v = response.interact_pointer_pos()?;
        return Some((((v.x - graph.left()) / graph.width()).clamp(0., 1.) * 100.).round() as f64);
    }
    None
}
