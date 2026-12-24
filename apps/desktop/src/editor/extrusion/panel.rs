use super::*;
pub(super) use crate::editor::settings::value_box;
use crate::editor::settings::{Form, combo, field, number, section};

impl Command {
    fn target_checkboxes(&mut self, ui: &mut Ui, doc: &Document) {
        let join = self.input.mode == Mode::Join;
        let title = if join {
            "Тела для объединения"
        } else {
            "Тела для выреза"
        };
        let total = self.targets.len();
        if total == 0 {
            return;
        }
        let count = self
            .targets
            .iter()
            .filter(|&&i| self.includes(doc, i))
            .count();
        eframe::egui::Frame::new()
            .stroke(Stroke::new(1., ui.colors().line))
            .corner_radius(6)
            .inner_margin(eframe::egui::Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.;
                ui.spacing_mut().interact_size.y = 25.;
                ui.horizontal(|ui| {
                    let mut all = count == total;
                    let partial = count > 0 && !all;
                    if ui
                        .add(
                            Checkbox::new(&mut all, RichText::new(title).strong())
                                .indeterminate(partial),
                        )
                        .on_hover_text("Выбрать все тела или снять выделение")
                        .changed()
                    {
                        for &i in &self.targets {
                            self.input.set_included(doc, i, all);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.colored_label(ui.colors().accent, format!("{count} из {total}"));
                        if ui.available_width() > 38.
                            && small_icon(ui, "MousePointer2", "Переключить тело в 3D").clicked()
                        {
                            self.pick = Pick::Target;
                        }
                    });
                });
                ui.separator();
                ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                ScrollArea::vertical()
                    .id_salt("boolean-targets")
                    .max_height(160.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for &i in &self.targets {
                            let mut name = doc.name(i);
                            if doc.user_hidden(i) {
                                name.push_str(" · скрыто");
                            }
                            let mut checked = self.includes(doc, i);
                            if ui
                                .push_id(doc.parts[i].spec.model_id, |ui| {
                                    ui.checkbox(&mut checked, &name)
                                        .on_hover_text(&name)
                                        .changed()
                                })
                                .inner
                            {
                                self.input.set_included(doc, i, checked);
                            }
                        }
                    });
            });
    }
    fn side_panel(&mut self, ui: &mut Ui, doc: &Document, i: usize) {
        let data = &mut self.input;
        let symmetric = data.params.direction == Direction::Symmetric;
        let both = data.params.direction == Direction::Two;
        if !symmetric {
            let before = data.to[i];
            field(
                ui,
                if both {
                    ["Предел 1", "Предел 2"][i]
                } else {
                    "Предел"
                },
                |ui| {
                    combo(
                        ui,
                        "extent",
                        &mut data.to[i],
                        &[
                            (false, "На расстояние", true),
                            (true, "До объекта", !doc.parts.is_empty() || before),
                        ],
                    )
                },
            );
            if before != data.to[i] {
                data.params.limits[i] = None;
                self.pick = if data.to[i] {
                    Pick::End(i)
                } else {
                    Pick::Contours
                };
            }
        }
        if data.to[i] && !symmetric {
            let name = data.params.limits[i].as_ref().map_or_else(
                || "Выбрать грань".into(),
                |l| {
                    let target = doc
                        .parts
                        .iter()
                        .position(|p| p.spec.model_id == l.body)
                        .map_or("Плоскость".into(), |k| doc.name(k));
                    format!("{} · грань {}", target, l.face + 1)
                },
            );
            field(ui, "Объект", |ui| {
                if ui
                    .add_sized(
                        ui.available_size(),
                        Button::new(name)
                            .truncate()
                            .selected(self.pick == Pick::End(i)),
                    )
                    .clicked()
                {
                    self.pick = Pick::End(i);
                }
            });
            number(
                ui,
                "За грань",
                &mut data.params.beyond[i],
                false,
                false,
                true,
            );
        } else {
            let name = if symmetric {
                "Толщина"
            } else if both {
                ["Сторона 1", "Сторона 2"][i]
            } else {
                "Расстояние"
            };
            let mut distance = data.params.displayed_distance(i);
            let before = distance;
            let active = i != 0 || data.expressions[0].trim().is_empty();
            field(ui, name, |ui| {
                if !active {
                    ui.disable();
                }
                value_box(
                    ui,
                    ui.max_rect(),
                    &mut distance,
                    false,
                    both || symmetric,
                    active,
                );
            });
            if distance != before {
                data.params.set_distance(i, distance);
            }
        }
    }
    fn settings(&mut self, ui: &mut Ui, doc: &Document) -> Option<usize> {
        let mut switch = None;
        let h = ui.spacing().interact_size.y;
        if section(ui, "Профиль", &mut self.folded[0]) {
            let faces = self.using_faces();
            let face_mode = faces || self.faces_only;
            if self.edit.is_none()
                && (!doc.sketches.is_empty()
                    && (doc.sketches.len() > 1 || !self.is_revolve() && !doc.parts.is_empty()))
            {
                field(ui, "Источник", |ui| {
                    let name = |k: usize| {
                        format!("Эскиз {} · {}", k + 1, doc.plane_name(&doc.sketches[k]))
                    };
                    let label = if face_mode {
                        "Плоские грани".to_owned()
                    } else {
                        self.sketch.map(name).unwrap_or_default()
                    };
                    ComboBox::from_id_salt("pull_source")
                        .width(ui.available_width())
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            if !self.is_revolve()
                                && !doc.parts.is_empty()
                                && ui.selectable_label(face_mode, "Плоские грани").clicked()
                                && !face_mode
                            {
                                self.faces_only = true;
                                self.input.selected.clear();
                                self.pick = Pick::Contours;
                                self.render = None;
                                self.bounds = super::scene::bounds(doc, &[], self.frame);
                            }
                            for k in 0..doc.sketches.len() {
                                let on = !face_mode && self.sketch == Some(k);
                                if ui.selectable_label(on, name(k)).clicked() && !on {
                                    switch = Some(k);
                                }
                            }
                        });
                });
            }
            if !self.pick_message.is_empty() {
                ui.colored_label(ui.colors().error, &self.pick_message);
            }
            if self.faces_only && !faces {
                field(ui, "Грани", |ui| {
                    if ui
                        .selectable_label(self.pick == Pick::Contours, "Выбрать")
                        .clicked()
                    {
                        self.pick = Pick::Contours;
                    }
                });
            } else {
            field(ui, if faces {"Грани"}else{"Контур"}, |ui| {
                let n = self.input.selected.len();
                let text = match n {
                    0 => "Выбрать".into(),
                    1 if faces => "1 грань".into(),
                    1 => "1 профиль".into(),
                    _ => format!("Выбрано · {n}"),
                };
                let w = ui.available_width() - if n == 0 { 45. } else { 32. };
                ui.visuals_mut().widgets.inactive.weak_bg_fill = ui.colors().active;
                ui.visuals_mut().widgets.inactive.bg_stroke =
                    Stroke::new(1., Color32::from_rgb(159, 199, 255));
                let menu = ComboBox::from_id_salt("profiles")
                    .width(w)
                    .selected_text(RichText::new(text).color(ui.colors().accent))
                    .show_ui(ui, |ui| {
                        if ui.button("Все").clicked() {
                            self.input.selected = (0..self.profiles.len()).collect();
                            self.pick = Pick::Contours;
                            self.after_contours();
                        }
                        for i in 0..self.profiles.len() {
                            let mut check = self.input.selected.contains(&i);
                            if ui
                                .checkbox(
                                    &mut check,
                                    format!("{} · {:.2} мм²", i + 1, self.profiles[i].area),
                                )
                                .changed()
                            {
                                self.toggle(i);
                            }
                        }
                    });
                if menu.response.clicked() {
                    self.pick = Pick::Contours;
                }
                if n == 0 {
                    if ui.add_sized([40., h], Button::new("Все")).clicked() {
                        self.input.selected = (0..self.profiles.len()).collect();
                        self.pick = Pick::Contours;
                        self.after_contours();
                    }
                } else if ui
                    .add_sized([26., h], Button::new("×"))
                    .on_hover_text("Снять выбор контуров")
                    .clicked()
                {
                    self.input.selected.clear();
                    self.pick = Pick::Contours;
                }
            });
            }
            if self.profiles.is_empty() && !self.faces_only {
                ui.colored_label(
                    ui.colors().error,
                    "Нет замкнутых областей. Проверьте эскиз.",
                );
            }
            if self.is_revolve() {
                self.axis_picker(ui);
            } else {
                field(ui, "Начало", |ui| {
                    combo(
                        ui,
                        "start",
                        &mut self.offset_enabled,
                        &[
                            (
                                false,
                                if face_mode {
                                    "Плоскость грани"
                                } else {
                                    "Плоскость эскиза"
                                },
                                true,
                            ),
                            (true, "Смещение", true),
                        ],
                    );
                });
                if self.offset_enabled {
                    number(
                        ui,
                        "Смещение",
                        &mut self.input.params.start,
                        false,
                        false,
                        self.input.expressions[1].trim().is_empty(),
                    );
                } else {
                    self.input.params.start = 0.;
                    self.input.expressions[1].clear();
                }
            }
        }
        if section(ui, "Параметры", &mut self.folded[1]) {
            if self.is_revolve() {
                self.turn_settings(ui);
            } else {
                let d = &mut self.input;
                let old = d.params.direction;
                field(ui, "Направление", |ui| {
                    let width = ui.available_width() - h - 5.;
                    ui.allocate_ui_with_layout(
                        vec2(width, h),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            combo(
                                ui,
                                "dir",
                                &mut d.params.direction,
                                &[
                                    (Direction::One, "В одну сторону", true),
                                    (Direction::Two, "В две стороны", true),
                                    (Direction::Symmetric, "Симметрично", true),
                                ],
                            );
                        },
                    );
                    let enabled = d.params.direction != Direction::Symmetric;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(h), Sense::hover());
                    let toggle = ui.interact(
                        r,
                        Id::new("pull_reverse"),
                        if enabled {
                            Sense::click()
                        } else {
                            Sense::hover()
                        },
                    );
                    let on = enabled && (d.params.reverse || toggle.hovered());
                    ui.painter().rect(
                        r,
                        5.,
                        if on { ui.colors().active } else { ui.colors().panel },
                        Stroke::new(1., if on { BLUE } else { ui.colors().line }),
                        StrokeKind::Inside,
                    );
                    for s in [-1., 1.] {
                        let color = if !enabled {
                            ui.colors().line
                        } else if on {
                            ui.colors().accent
                        } else {
                            ui.colors().ink
                        };
                        let delta = vec2(0., s * (h * 0.22).min(7.));
                        ui.painter().arrow(
                            r.center() + vec2(-3.5 * s, 0.) - delta,
                            2. * delta,
                            Stroke::new(1.4, color),
                        );
                    }
                    if toggle.on_hover_text("Обратное направление").clicked() && enabled
                    {
                        d.params.reverse ^= true;
                        self.pick = Pick::Contours;
                    }
                });
                if old != d.params.direction {
                    self.pick = Pick::Contours;
                    for i in 0..2 {
                        if d.params.direction == Direction::Symmetric || i >= d.params.sides() {
                            d.to[i] = false;
                            d.params.limits[i] = None;
                        }
                    }
                }
                for i in 0..self.input.params.sides() {
                    ui.push_id(("side", i), |ui| self.side_panel(ui, doc, i));
                }
                number(
                    ui,
                    "Угол уклона",
                    &mut self.input.params.taper,
                    true,
                    false,
                    true,
                );
            }
        }
        if section(ui, "Результат", &mut self.folded[2]) {
            let before = self.input.mode;
            let mut choice = (!self.input.automatic).then_some(before);
            let auto_label = if self.delay.pending() && self.input.automatic {
                "Авто · Предпросмотр"
            } else if !self.input.automatic || self.input.selected.is_empty() {
                "Автоматически"
            } else {
                match before {
                    Mode::Join => "Авто · Присоединить",
                    Mode::Cut => "Авто · Вырезать",
                    _ => "Авто · Новое тело",
                }
            };
            let mut options = vec![];
            if self.edit.is_none_or(|(_, slot)| slot.is_some()) {
                options.push((None, auto_label, true));
            }
            for (mode, name) in [
                (Mode::Body, "Новое тело"),
                (Mode::Component, "Новый компонент"),
                (Mode::Join, "Присоединить"),
                (Mode::Cut, "Вырезать"),
            ] {
                let enabled = self
                    .edit
                    .is_none_or(|(_, slot)| slot.is_some() == mode.boolean())
                    && (!mode.boolean() || !doc.parts.is_empty());
                options.push((Some(mode), name, enabled));
            }
            field(ui, "Операция", |ui| {
                combo(ui, "operation", &mut choice, &options)
            });
            self.input.automatic = choice.is_none();
            let mode = choice.unwrap_or(before);
            self.input.mode = mode;
            if mode != before {
                if self.edit.is_none()
                    && !self.is_revolve()
                    && self.source.mount.is_some()
                    && self.input.params.direction == Direction::One
                    && !self.input.to[0]
                    && mode == Mode::Cut
                {
                    self.input.params.reverse = true;
                }
                self.pick = Pick::Contours;
                self.after_contours();
            }
            if mode == Mode::Component {
                field(ui, "Имя", |ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.input.name)
                            .hint_text("Имя компонента")
                            .desired_width(f32::INFINITY),
                    );
                });
            }
            if mode.boolean() {
                self.target_checkboxes(ui, doc);
            }
            ui.checkbox(&mut self.show_preview, "Предпросмотр");
            ui.collapsing("Дополнительно", |ui| {
                if self.sketch.is_some_and(|i| doc.sketches[i].book.is_some()) {
                    ui.checkbox(&mut self.input.linked, "Связать с эскизом");
                }
                if !self.is_revolve() && !self.input.to[0] {
                    ui.label("Формула глубины");
                    ui.add(
                        TextEdit::singleline(&mut self.input.expressions[0])
                            .hint_text("Например, W / 2")
                            .desired_width(f32::INFINITY),
                    );
                }
                if self.offset_enabled {
                    ui.label("Формула смещения");
                    ui.add(
                        TextEdit::singleline(&mut self.input.expressions[1])
                            .desired_width(f32::INFINITY),
                    );
                }
            });
        }
        switch
    }
}

impl Editor {
    pub(in crate::editor) fn pull_panel(&mut self, ui: &mut Ui) {
        let Some(mut cmd) = self.pull.take() else {
            return;
        };
        // The scene can change the signed depth after the last panel pass.
        // Resolve it before drawing the operation and target labels.
        cmd.refresh_interactive(&self.doc,ui.ctx());
        cmd.ensure_axes(&self.doc);
        let (icon, title) = if cmd.is_revolve() {
            ("Revol", "Вращение")
        } else {
            ("Ext", "Выдавливание")
        };
        let mut form = Form::begin(ui, icon, title, !cmd.error.is_empty());
        if form.reset {
            cmd.folded = [false; 3];
            let selected = cmd.input.selected.clone();
            cmd.input = cmd.initial.clone();
            if cmd.edit.is_none() {
                cmd.input.selected = selected;
            }
            cmd.offset_enabled =
                cmd.input.params.start != 0. || !cmd.input.expressions[1].trim().is_empty();
            cmd.show_preview = true;
            cmd.pick = Pick::Contours;
            cmd.grip = None;
            cmd.spin.grip = None;
            cmd.after_contours();
        }
        let switch = form.body(ui, "pull-settings", |ui| cmd.settings(ui, &self.doc));
        if let Some(index) = switch {
            if cmd.is_revolve() {
                self.begin_revolve(index)
            } else {
                self.open_pull(Some(index), None)
            }
            return;
        }
        if cmd.previous.as_ref() != Some(&cmd.input) {
            cmd.refresh_interactive(&self.doc,ui.ctx());
            if !cmd.delay.pending() { ui.ctx().request_repaint(); }
        }
        let enabled = cmd.preview.is_some() && cmd.previous.as_ref() == Some(&cmd.input);
        form.finish_or_repair(ui, enabled, &cmd.error, !enabled && cmd.missing.is_some());
        if form.apply && !enabled && let Some(issue)=cmd.missing.clone() {
            self.show_binding(issue);
            self.pull=Some(cmd);
            return;
        }
        if form.cancel {
            self.message.clear();
            return;
        }
        if enabled && form.apply
            && let Some(next) = cmd.preview.take()
        {
            let i = next.selected.unwrap();
            self.last_sketch = cmd.sketch.map(|k| next.sketches[k].model_id);
            self.change(next);
            self.message = if cmd.input.mode == Mode::Join && cmd.targets.len() > 1 {
                let count = cmd
                    .targets
                    .iter()
                    .filter(|&&j| cmd.includes(&self.doc, j))
                    .count();
                format!(
                    "Присоединение · выбрано тел {count} · {:.2} мм³",
                    self.doc.parts[i].volume
                )
            } else if cmd.input.mode == Mode::Cut {
                let count = cmd
                    .targets
                    .iter()
                    .filter(|&&j| cmd.includes(&self.doc, j))
                    .count();
                format!("Вырез выполнен · изменено тел {count}")
            } else {
                format!("{} · {:.2} мм³", self.doc.name(i), self.doc.parts[i].volume)
            };
            return;
        }
        self.pull = Some(cmd)
    }
}
