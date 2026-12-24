use super::*;

pub(super) fn field(ui: &mut Ui, label_text: &str, add: impl FnOnce(&mut Ui)) {
    let h = ui.spacing().interact_size.y;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let small = r.width() < 300.;
    let x: f32 = if small { 92. } else { 111. };
    let text_width = ui
        .painter()
        .layout_no_wrap(
            label_text.to_owned(),
            FontId::proportional(if small { 12. } else { 14. }),
            ui.colors().muted,
        )
        .size()
        .x;
    let x = x.max(text_width + 6.).min(r.width() - 98.);
    label(
        ui,
        r.left_center(),
        Align2::LEFT_CENTER,
        label_text,
        if small { 12. } else { 14. },
        ui.colors().muted,
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(Rect::from_min_max(r.min + vec2(x, 0.), r.max))
            .layout(Layout::left_to_right(Align::Center)),
        add,
    );
}
pub(super) fn combo<T: Copy + PartialEq>(
    ui: &mut Ui,
    key: &str,
    value: &mut T,
    choices: &[(T, &str, bool)],
) {
    let current = choices
        .iter()
        .find(|c| c.0 == *value)
        .map_or("Выбрать", |c| c.1);
    ComboBox::from_id_salt(key)
        .width(ui.available_width())
        .truncate()
        .selected_text(current)
        .show_ui(ui, |ui| {
            for &(id, name, enabled) in choices {
                ui.add_enabled_ui(enabled, |ui| {
                    ui.selectable_value(value, id, name);
                })
                .response
                .on_disabled_hover_text("Нужно существующее тело и совместимый тип операции");
            }
        });
}

pub(super) fn value_box(
    ui: &mut Ui,
    rect: Rect,
    value: &mut f64,
    angle: bool,
    positive: bool,
    active: bool,
) {
    let step = if angle { 0.5 } else { 1. };
    let range = if angle {
        -89.99..=89.99
    } else if positive {
        0.001..=100000.
    } else {
        -100000. ..=100000.
    };
    measure(
        ui,
        rect,
        value,
        active,
        if angle { "°" } else { "мм" },
        step,
        range,
    );
}
pub(super) fn measure(
    ui: &mut Ui,
    rect: Rect,
    value: &mut f64,
    active: bool,
    unit: &str,
    step: f64,
    range: std::ops::RangeInclusive<f64>,
) {
    let border = if active {
        ui.colors().accent
    } else {
        ui.colors().pair(Color32::from_rgb(201, 215, 234), ui.colors().border)
    };
    let buttons = if rect.width() >= 135. { 22. } else { 0. };
    ui.painter()
        .rect(rect, 5., ui.colors().input, Stroke::new(1., border), StrokeKind::Inside);
    let unit_at = rect.right_center() - vec2(buttons + 7., 0.);
    label(ui, unit_at, Align2::RIGHT_CENTER, unit, 13., ui.colors().muted);
    let reserve = if unit.is_empty() { 2. } else { 32. };
    let input = Rect::from_min_max(
        rect.min + vec2(2., 2.),
        rect.max - vec2(buttons + reserve, 2.),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(input)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().interact_size = vec2(24., input.height());
            ui.spacing_mut().button_padding = vec2(3., 1.);
            ui.visuals_mut().widgets.inactive.weak_bg_fill = ui.colors().input;
            ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
            let decimals = match unit {
                "°" => 1,
                "" if step < 1. => 2,
                "" => 0,
                _ => 2,
            };
            let drag = DragValue::new(value)
                .speed(0.1)
                .range(range.clone())
                .clamp_existing_to_range(false)
                .max_decimals(4)
                .custom_formatter(move |v, _| {
                    let mut s = format!("{v:.4}");
                    while s.ends_with('0') && s.len() - s.find('.').unwrap() - 1 > decimals {
                        s.pop();
                    }
                    s.trim_end_matches('.').replace('.', ",")
                })
                .custom_parser(|s| {
                    s.trim()
                        .replace(',', ".")
                        .replace('−', "-")
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite())
                });
            ui.add_sized(input.size(), drag)
                .on_hover_text("Щёлкните для ввода или тяните влево и вправо");
        },
    );
    if buttons > 0. {
        let start = rect.right() - buttons;
        let line = Stroke::new(1., ui.colors().line);
        ui.painter()
            .line_segment([pos2(start, rect.top()), pos2(start, rect.bottom())], line);
        ui.painter()
            .line_segment([pos2(start, rect.center().y), rect.right_center()], line);
        for sign in [1., -1.] {
            let at = rect.right_center() - vec2(buttons * 0.5, sign * rect.height() * 0.25);
            let area = Rect::from_center_size(at, vec2(buttons, rect.height() * 0.5));
            let res = ui.interact(
                area,
                ui.next_auto_id().with(("step", sign > 0.)),
                Sense::click(),
            );
            if res.clicked() {
                let delta = if !unit.is_empty() && ui.input(|i| i.modifiers.shift) {
                    step * 0.1
                } else {
                    step
                };
                *value = (*value + sign as f64 * delta).clamp(*range.start(), *range.end());
            }
            ui.painter().add(Shape::line(
                vec![
                    at + vec2(-3., sign),
                    at - vec2(0., 2. * sign),
                    at + vec2(3., sign),
                ],
                Stroke::new(1.25, if res.hovered() { ui.colors().accent } else { ui.colors().muted }),
            ));
        }
    }
}
pub(super) fn number(
    ui: &mut Ui,
    name: &str,
    v: &mut f64,
    angle: bool,
    positive: bool,
    enabled: bool,
) {
    field(ui, name, |ui| {
        if !enabled {
            ui.disable();
        }
        value_box(ui, ui.max_rect(), v, angle, positive, positive && enabled);
    });
}
pub(super) fn section(ui: &mut Ui, title: &str, closed: &mut bool) -> bool {
    let compact = ui.ctx().screen_rect().height() < 770.;
    if !compact {
        ui.separator();
    }
    let (rect, res) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            if compact {
                17.
            } else {
                ui.spacing().interact_size.y
            },
        ),
        Sense::click(),
    );
    if compact {
        ui.painter()
            .hline(rect.x_range(), rect.top() - 1., Stroke::new(1., ui.colors().line));
    }
    label(
        ui,
        rect.left_center(),
        Align2::LEFT_CENTER,
        title,
        if compact {
            13.
        } else if rect.width() < 300. {
            14.
        } else {
            16.
        },
        ui.colors().ink,
    );
    let o = rect.right_center() - vec2(9., 0.);
    let s = if *closed { -1. } else { 1. };
    ui.painter().add(Shape::line(
        vec![
            o + vec2(-4., 2. * s),
            o - vec2(0., 2. * s),
            o + vec2(4., 2. * s),
        ],
        Stroke::new(1.25, ui.colors().muted),
    ));
    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *closed = !*closed;
    }
    !*closed
}

/// Fixed chrome around the scrolling settings for an active modelling command.
pub(super) struct Form {
    pub reset: bool,
    pub cancel: bool,
    pub apply: bool,
    area: Rect,
    footer: f32,
    height: f32,
    alert: f32,
}

impl Form {
    pub fn begin(ui: &mut Ui, glyph: &str, title: &str, has_error: bool) -> Self {
        let compact = ui.ctx().screen_rect().height() < 770.;
        ui.spacing_mut().item_spacing.y = if compact { 2. } else { 6. };
        let mut reset = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
            icon(ui, glyph, r);
            let width = (ui.available_width() - 3. * ui.spacing().item_spacing.x - 60.).max(40.);
            let font = if compact { 16. } else { 18. };
            let text = RichText::new(title).color(ui.colors().ink).size(font).strong();
            if ui
                .painter()
                .layout_no_wrap(title.to_owned(), FontId::proportional(font), ui.colors().ink)
                .size()
                .x
                <= width
            {
                ui.label(text);
            } else {
                ui.allocate_ui_with_layout(
                    vec2(width, 30.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(Label::new(text).truncate()).on_hover_text(title);
                    },
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                cancel = small_icon(ui, "X", "Отменить (Esc)").clicked();
                reset = small_icon(ui, "RotateCcw", "Восстановить исходные параметры").clicked();
            });
        });
        let height = if compact { 32. } else { 39. };
        Self {
            alert: if !has_error {
                0.
            } else if compact {
                38.
            } else {
                54.
            },
            reset,
            cancel,
            apply: false,
            area: ui.available_rect_before_wrap(),
            footer: height + if compact { 11. } else { 23. },
            height,
        }
    }
    pub fn body<R>(
        &self,
        ui: &mut Ui,
        id: impl std::hash::Hash,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let rect = Rect::from_min_max(
            self.area.min,
            self.area.max - vec2(0., self.footer + self.alert),
        );
        let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect));
        child.shrink_clip_rect(rect);
        ScrollArea::vertical()
            .id_salt("fields")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let height = ui.ctx().screen_rect().height();
                let small = ui.available_width() < 300.;
                let (h, gap) = if height < 670. {
                    (22., 2.)
                } else if height < 770. {
                    (26., 3.)
                } else if height < 910. {
                    (30., 5.)
                } else {
                    (36., 8.)
                };
                ui.spacing_mut().item_spacing = vec2(5., gap);
                ui.spacing_mut().interact_size.y = h;
                ui.spacing_mut().button_padding = vec2(
                    if small { 4. } else { 8. },
                    if height < 770. { 2. } else { 4. },
                );
                ui.style_mut().override_font_id =
                    Some(FontId::proportional(if small { 12. } else { 14. }));
                ui.visuals_mut().widgets.inactive.weak_bg_fill = ui.colors().input;
                content(ui)
            })
            .inner
    }
    pub fn finish(&mut self, ui: &mut Ui, enabled: bool, message: &str) {
        self.finish_or_repair(ui,enabled,message,false);
    }
    pub fn finish_or_repair(&mut self, ui: &mut Ui, enabled: bool, message: &str, repair:bool) {
        let caption=if repair {"Заменить опору"} else {"Применить"};
        if self.alert > 0. {
            let rect = Rect::from_min_size(
                self.area.left_bottom() - vec2(0., self.footer + self.alert),
                vec2(self.area.width(), self.alert),
            );
            let mut alert = ui.new_child(UiBuilder::new().max_rect(rect));
            alert.shrink_clip_rect(rect);
            ScrollArea::vertical()
                .id_salt("error")
                .show(&mut alert, |ui| error(ui, message));
        } else if !message.is_empty() {
            ui.ctx().request_repaint();
        }
        let rect = Rect::from_min_size(
            self.area.left_bottom() - vec2(0., self.footer),
            vec2(self.area.width(), self.footer),
        );
        let mut actions = ui.new_child(UiBuilder::new().max_rect(rect));
        actions.separator();
        actions.horizontal(|ui| {
            let w = (ui.available_width() - ui.spacing().item_spacing.x) * 0.54;
            self.apply = ui
                .add_enabled(enabled || repair, primary(caption).min_size(vec2(w, self.height)))
                .clicked();
            self.cancel |= ui
                .add_sized(
                    [ui.available_width(), self.height],
                    Button::new("Отмена").fill(ui.colors().input),
                )
                .clicked();
        });
    }
}
pub(super) fn error(ui: &mut Ui, message: &str) {
    if !message.is_empty() {
        ui.colored_label(ui.colors().warning, message);
    }
}

pub(super) fn count(ui: &mut Ui, name: &str, v: &mut usize, min: usize) {
    let mut n = *v as f64;
    field(ui, name, |ui| {
        measure(ui, ui.max_rect(), &mut n, false, "", 1., min as f64..=64.)
    });
    *v = n.round() as usize;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspector_reference_keeps_palette_on_native_theme_events() {
        let ctx = Context::default();
        theme(&ctx);
        for system in [Theme::Light, Theme::Dark, Theme::Light] {
            let _ = ctx.run(
                RawInput {
                    system_theme: Some(system),
                    ..Default::default()
                },
                |ctx| {
                    let style = ctx.style();
                    assert!(!style.visuals.dark_mode);
                    assert_eq!(style.visuals.panel_fill, WHITE);
                    assert_eq!(style.visuals.widgets.inactive.fg_stroke.color, INK);
                    assert_eq!(style.visuals.widgets.inactive.bg_stroke.color, LINE);
                    assert_eq!(style.spacing.interact_size.y, 26.);
                },
            );
        }
    }
}
