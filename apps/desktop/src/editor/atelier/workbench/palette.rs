use super::*;

pub(in crate::editor::atelier) fn line_types(ui: &mut Ui, a: &mut Studio2, b: &mut Book, h: f32) {
    let r = line(ui, h);
    left(ui, r.left_center(), "Тип линии", 14., false, ui.colors().ink);
    let cell = ((r.width() - 83.) / 4.).clamp(23., 34.);
    let group = Rect::from_center_size(
        r.right_center() - vec2(cell * 2., 0.),
        vec2(cell * 4., h.min(34.) - 2.),
    );
    outline(ui, group, 6., ui.colors().panel, ui.colors().line);
    let (active, straight) = a.line_style();
    let names = ["Основная", "Вспомогательная", "Осевая", "Бесконечная"];
    for (i, name) in names.into_iter().enumerate() {
        let enabled = i < 2 || straight;
        let c = group.left_center() + vec2((i as f32 + 0.5) * cell, 0.);
        let rect = Rect::from_center_size(c, vec2(cell - 2., group.height() - 4.));
        let res = hit(ui, rect, ("line-style", i), enabled);
        res.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::SelectableLabel,
                enabled,
                active == Some(i),
                name,
            )
        });
        if active == Some(i) || enabled && res.hovered() {
            ui.painter().rect_filled(rect, 4., ui.colors().active);
        }
        let color = if !enabled {
            OFF
        } else if active == Some(i) {
            ui.colors().accent
        } else {
            ui.colors().ink
        };
        let pen = Stroke::new(1.55, color);
        let v = vec2((cell * 0.35).min(10.), -5.5);
        let p = ui.painter();
        match i {
            0 => {
                p.line_segment([c - v, c + v], pen);
            }
            1 => p.extend(Shape::dashed_line(&[c - v, c + v], pen, 4., 3.)),
            2 => {
                p.line_segment([c - v, c - v * 0.33], pen);
                p.circle_filled(c, 1.15, color);
                p.line_segment([c + v * 0.33, c + v], pen);
            }
            _ => {
                p.text(
                    c,
                    Align2::CENTER_CENTER,
                    "∞",
                    FontId::proportional(21.),
                    color,
                );
            }
        }
        let tip = if enabled {
            name.to_owned()
        } else {
            format!("{name} · только для отрезков")
        };
        if res.on_hover_text(tip).clicked() {
            a.set_line_style(b, i);
        }
    }
    if a.tool == "@select" && !a.picks.is_empty() {
        if a.picks.len() == 1 && a.scene.lines.iter().any(|l| l.id == a.picks[0]) {
            if let Some(style) = a.line_style().0 {
                ui.label(format!("{} · {}", a.picks[0], names[style]));
            }
        } else if active.is_none() {
            ui.label("Выбраны разные типы линий");
        }
    }
}

fn line(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover())
        .0
}
fn tick(ui: &mut Ui, title: &str, h: f32, on: bool, enabled: bool) -> bool {
    let r = line(ui, h);
    let response = hit(ui, r, ("display", title), enabled);
    let c = r.right_center() - vec2(14., 0.);
    if response.hovered() && enabled {
        ui.painter().rect_filled(r, 4., ui.colors().wash);
    }
    left(
        ui,
        r.left_center(),
        title,
        if r.width() < 252. { 12.5 } else { 14. },
        false,
        if enabled { ui.colors().ink } else { OFF },
    );
    outline(
        ui,
        centered(c, 16.),
        4.,
        if on { BLUE } else { ui.colors().input },
        if on {
            ui.colors().accent
        } else {
            Color32::from_rgb(169, 189, 220)
        },
    );
    if on {
        ui.painter().add(Shape::line(
            vec![c + vec2(-4., 0.), c + vec2(-1., 3.), c + vec2(4., -3.)],
            Stroke::new(1.35, WHITE),
        ));
    }
    response.clicked()
}
impl Studio2 {
    pub(super) fn definition(&self, ui: &Ui) -> (&'static str, Color32) {
        if self.scene.error.is_some() {
            ("Ошибка эскиза", ui.colors().error)
        } else if self.scene.lines.is_empty() && self.scene.points.len() <= 1 {
            ("Пустой эскиз", ui.colors().muted)
        } else if !self.scene.redundant.is_empty() {
            ("Избыточные связи", ui.colors().warning)
        } else if self.scene.status.starts_with("Определён") {
            ("Полностью определён", ui.colors().good)
        } else {
            ("Не полностью определён", ui.colors().muted)
        }
    }
}
impl Editor {
    pub(super) fn sketch_palette(&mut self, ui: &mut Ui, m: Metrics) {
        let Some(a) = self.pen() else { return };
        let tool = a.tool.clone();
        let detail = self.sk_ui.details;
        let editing = !a.has_modify_dialog() && (tool != "@select" || !a.picks.is_empty() || !a.report.is_empty());
        let r = ui.available_rect_before_wrap();
        let (head, end, margin) = if m.small {
            (38., 48., 10.)
        } else {
            (60., 69., 16.)
        };
        let p = ui.painter();
        p.vline(r.left(), r.y_range(), Stroke::new(1., ui.colors().line));
        p.hline(r.x_range(), r.top() + head - 1., Stroke::new(1., ui.colors().line));
        p.hline(r.x_range(), r.bottom() - end, Stroke::new(1., ui.colors().line));
        let at = r.min + vec2(margin, head * 0.5);
        let title = match detail {
            "$history" => "История",
            "$filters" => "Фильтры выбора",
            "$params" => "Параметры",
            "dims" => "Размеры",
            "relations" => "Зависимости",
            "objects" => "Объекты",
            _ => "Палитра эскиза",
        };
        let icon = centered(at + vec2(12., 0.), 24.);
        if detail.is_empty() && tool != "@select" {
            tool_icon(ui, &tool, "PenTool", icon, true);
        } else {
            glyph(ui, "PenTool", icon.center(), 20., true);
        }
        left(
            ui,
            at + vec2(34., 0.),
            title,
            if m.small { 15. } else { 17. },
            true,
            ui.colors().ink,
        );
        if image_button(
            ui,
            centered(pos2(r.right() - 29., at.y), 28.),
            if detail.is_empty() { "PanelRight" } else { "X" },
            "Свернуть панель",
            false,
            true,
        )
        .clicked()
        {
            if detail.is_empty() {
                self.shell.hide_right = true;
            } else {
                self.reveal("");
            }
        }
        let ok = Rect::from_center_size(
            r.center_bottom() - vec2(0., end * 0.5),
            vec2(
                r.width() - 2. * margin - 2.,
                if m.small { 32. } else { 39. },
            ),
        );
        let enabled = self.ready_to_finish();
        let res = hit(ui, ok, "confirm-sketch", enabled);
        let col = if enabled { ui.colors().accent } else { OFF };
        outline(
            ui,
            ok,
            5.,
            if res.hovered() && enabled {
                ui.colors().active
            } else {
                ui.colors().panel
            },
            if enabled {
                ui.colors().pair(Color32::from_rgb(188, 214, 255), ui.colors().border)
            } else {
                ui.colors().line
            },
        );
        check(ui, ok.center() - vec2(62., 0.), col);
        center(
            ui,
            ok.center() + vec2(11., 0.),
            "Завершить эскиз",
            14.,
            true,
            col,
        );
        if res.clicked() {
            self.sk_command("$finish");
            return;
        }
        let rect = Rect::from_min_max(r.min + vec2(margin, head), r.max - vec2(margin, end));
        let mut list = ui.new_child(UiBuilder::new().max_rect(rect));
        list.shrink_clip_rect(rect);
        list.spacing_mut().text_edit_width = rect.width().min(190.);
        ScrollArea::vertical()
            .id_salt(("sk-options", detail, &tool, editing))
            .auto_shrink([false, false])
            .show(&mut list, |ui| {
                let Some(d) = &mut self.draft else { return };
                ui.add_space(if m.small { 6. } else { 14. });
                if !detail.is_empty() {
                    if let (Some(a), Some(b)) = (&mut d.studio, &mut d.spec.book) {
                        match detail {
                            "$history" => a.history_ui(ui, b),
                            "$params" => a.sketch_parameters(ui, b),
                            "$filters" => {
                                for (v, t) in a.filters.iter_mut().zip([
                                    "Точки",
                                    "Кривые",
                                    "Размеры",
                                    "Ограничения",
                                ]) {
                                    ui.checkbox(v, t);
                                }
                            }
                            "dims" | "relations" => {
                                let mut pick = None;
                                for (id, name, _) in &a.scene.rules {
                                    if a.scene.dimension_ids.contains(id) == (detail == "dims")
                                        && ui
                                            .selectable_label(
                                                a.picks.contains(id),
                                                format!("{name} · {id}"),
                                            )
                                            .clicked()
                                    {
                                        pick = Some(id.clone());
                                    }
                                }
                                if let Some(id) = pick {
                                    a.choose("@select");
                                    a.picks = vec![id];
                                    self.sk_ui.details = "";
                                }
                                if ui.button("Все объекты эскиза").clicked() {
                                    self.sk_ui.details = "objects";
                                }
                            }
                            _ => a.list(ui, b),
                        }
                    }
                    return;
                }
                if editing {
                    Studio2::panel(d, ui, &self.doc);
                    ui.separator();
                }
                let support = d.support_name.as_deref().unwrap_or_else(|| d.support_label());
                let Some(a) = d.studio.as_mut() else { return };
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let scale = if m.small {
                    0.715
                } else {
                    (rect.height() / 660.).clamp(0.85, 1.)
                };
                let card = line(ui, 70. * scale);
                outline(ui, card, 8., ui.colors().wash, ui.colors().pair(Color32::from_rgb(210, 228, 255), ui.colors().border));
                let x = if card.width() < 253. { 37. } else { 45. };
                glyph(
                    ui,
                    "Plane",
                    card.left_center() + vec2(x * 0.5, 0.),
                    22.,
                    true,
                );
                let full = format!("Эскиз {} · {support}", d.saved.unwrap_or(self.doc.sketches.len()) + 1);
                let mut title = full.clone();
                while !title.is_empty() && width(ui, &title, 14.5, true) > card.width() - x - 40. {
                    title.pop();
                }
                if title != full {
                    title.pop();
                    title.push('…');
                }
                left(
                    ui,
                    card.left_center() + vec2(x, -10.),
                    &title,
                    14.5,
                    true,
                    ui.colors().ink,
                );
                let (status, color) = a.definition(ui);
                let at = card.left_center() + vec2(x, 12.);
                if color == ui.colors().good {
                    ui.painter()
                        .circle_stroke(at + vec2(7., 0.), 6.4, Stroke::new(1., color));
                    check(ui, at + vec2(7., 0.), color);
                }
                left(
                    ui,
                    at + vec2(if color == ui.colors().good { 20. } else { 0. }, 0.),
                    status,
                    if card.width() < 255. { 11. } else { 12.5 },
                    false,
                    color,
                );
                hit(ui, card, "status", false).on_hover_text(format!("{full}\n{}", a.scene.status));
                if image_button(
                    ui,
                    centered(card.right_center() - vec2(22., 0.), 26.),
                    "RefreshCw",
                    "Пересчитать эскиз",
                    false,
                    true,
                )
                .clicked()
                {
                    if let Some(b) = &d.spec.book {
                        a.cache = None;
                        if let Err(e) = a.refresh(b) {
                            a.report = e.to_string();
                        }
                    }
                }
                let mut action = None;
                let mut fit = false;
                for (i, t) in ["Параметры", "Отображение", "Построение"]
                    .into_iter()
                    .enumerate()
                {
                    let head = line(ui, (if i == 0 { 49. } else { 46. }) * scale);
                    left(ui, head.left_center(), t, 15., true, ui.colors().ink);
                    chev(
                        ui,
                        head.right_center() - vec2(8., 0.),
                        !self.sk_ui.folded[i],
                        ui.colors().ink,
                    );
                    if hit(ui, head, t, true).clicked() {
                        self.sk_ui.folded[i] ^= true;
                    }
                    if !self.sk_ui.folded[i] {
                        let v = &a.scene.view;
                        let h = if m.small { 26. * scale } else { 31. * scale };
                        match i {
                            0 => {
                                if !editing && let Some(b) = &mut d.spec.book {
                                    line_types(ui, a, b, 39. * scale);
                                }
                                let v = &a.scene.view;
                                let r = line(ui, 40. * scale);
                                left(ui, r.left_center(), "Вид по нормали", 14., false, ui.colors().ink);
                                glyph(ui, "Plane", r.right_center() - vec2(15., 0.), 18., true);
                                if hit(ui, r, "normal", true).clicked() {
                                    fit = true;
                                }
                                if tick(ui, "Сетка эскиза", h, !v.hide_grid, true) {
                                    action = Some(("grid", v.hide_grid));
                                }
                                if tick(ui, "Привязка к сетке", h, d.snap && !v.no_snap, true)
                                {
                                    d.snap = !d.snap || v.no_snap;
                                    if v.no_snap {
                                        action = Some(("snap", true));
                                    }
                                }
                                if tick(
                                    ui,
                                    "Привязка к осям",
                                    h,
                                    a.palette.axes && a.magnet && !v.no_snap,
                                    !a.sketch_axes_hidden,
                                ) {
                                    a.palette.axes = !a.palette.axes || !a.magnet || v.no_snap;
                                    if a.palette.axes {
                                        a.magnet = true;
                                        if v.no_snap {
                                            action = Some(("snap", true));
                                        }
                                    }
                                }
                                if tick(ui, "Сечение", h, v.slice, d.on_face.is_some()) {
                                    action = Some(("slice", !v.slice));
                                }
                            }
                            1 => {
                                for (name, id, on) in [
                                    ("Профили", "show_profile", !v.hide_profile),
                                    ("Точки", "show_points", !v.hide_points),
                                    (
                                        "Размеры",
                                        "show_dimensions",
                                        a.show_dims && !v.hide_dimensions,
                                    ),
                                    (
                                        "Зависимости",
                                        "show_constraints",
                                        a.show && !v.hide_constraints,
                                    ),
                                    (
                                        "Спроецированная геометрия",
                                        "show_projected",
                                        !v.hide_projected,
                                    ),
                                    (
                                        "Вспомогательная геометрия",
                                        "show_construction",
                                        !v.hide_construction,
                                    ),
                                ] {
                                    if tick(ui, name, h, on, true) {
                                        action = Some((id, !on));
                                    }
                                }
                            }
                            _ => {
                                if tick(ui, "3D-эскиз", h, v.three_d, true) {
                                    action = Some(("sketch_3d", !v.three_d));
                                }
                            }
                        }
                        ui.add_space(10. * scale);
                    }
                    if i < 2 {
                        let y = ui.cursor().min.y;
                        ui.painter().hline(r.x_range(), y, Stroke::new(1., ui.colors().line));
                    }
                }
                if fit {
                    self.sk_command("$normal");
                }
                if let Some((id, v)) = action {
                    self.option(id, v);
                }
            });
    }
}
