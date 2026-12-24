use super::*;
const BANKS: [(&str, &str, f32, &str); 8] = [
    (
        "%create",
        "СОЗДАНИЕ",
        318.,
        "%sketch %extrude %revolve %meshbody >%patterns %auto",
    ),
    (
        "%modify",
        "ИЗМЕНЕНИЕ",
        306.,
        "%press_pull %fillet %shell %combine %split_body %offset_face %move",
    ),
    ("%assemble", "СБОРКА", 176., "%insert %new %joint"),
    ("%config", "КОНФИГУРАЦИИ", 174., "%new_config %config %variants"),
    ("%construct", "ПОСТРОЕНИЯ", 157., "%plane.offset %plane.at_angle %axis.through_cylinder"),
    ("%inspect", "АНАЛИЗ", 119., "%measure %section"),
    ("%insert", "ВСТАВКА", 144., "%step %stl"),
    ("%select", "ВЫБОР", 96., "%components"),
];
impl Editor {
    // Reserve the right end of the tab row, even when the tool strip is folded.
    // The scene and the drag projection must keep their size during the gesture.
    fn position_buttons(&mut self, ui: &Ui, row: Rect) -> f32 {
        if !self.position_pending() {
            return row.right();
        }
        let actions = [cat::CAPTURE_POSITION, cat::REVERT_POSITION];
        let size = if row.height() < 30. { 12. } else { 13.5 };
        let widths = actions.map(|(_, _, title)| width(ui, title, size, true) + 40.);
        let compact = widths[0] + widths[1] + 12. > row.width() - 80.;
        let mut right = row.right() - 5.;
        let mut clicked = None;
        for ((key, icon, title), w) in actions.into_iter().zip(widths).rev() {
            let w = if compact { 32. } else { w };
            let rect = box_at(right - w, row.top() + 2., w, row.height() - 5.);
            let response = hit(ui, rect, ("position", key), true).on_hover_text(title);
            let hover = response.hovered();
            let primary = key == cat::CAPTURE_POSITION.0;
            let at = if compact { rect.center() } else { rect.left_center() + vec2(16., 0.) };
            if primary {
                ui.painter().rect_filled(rect, 5., if hover { INK } else { BLUE });
                check(ui, at, WHITE);
            } else {
                outline(ui, rect, 5., if hover { ui.colors().active } else { ui.colors().panel }, if hover { ui.colors().accent } else { ui.colors().line });
                glyph(ui, icon, at, 17., true);
            }
            if !compact {
                left(ui, at + vec2(13., 0.), title, size, true, if primary { WHITE } else { ui.colors().ink });
            }
            if response.clicked() {
                clicked = Some(key);
            }
            right = rect.left() - 6.;
        }
        if let Some(key) = clicked {
            self.sk_command(key);
            ui.ctx().request_repaint();
        }
        right
    }

    pub(super) fn solid_strip(&mut self, ui: &mut Ui, m: Metrics) {
        let r = ui.available_rect_before_wrap();
        let tiny = r.width() < 1300.;
        let start = self.workspace_selector(ui, r.height());
        if self.edit_owner().is_some() {ui.disable();}
        let line = Stroke::new(1., ui.colors().line);
        let y = r.top() + m.tabs;
        let mut x = start;
        let h = if tiny { 12. } else { 14. };
        let visible = ribbon::model_tabs();
        if self.sk_ui.solid.tab >= visible.len() {
            self.sk_ui.solid.tab = 0;
        }
        let labels = visible.iter().map(|t| width(ui, t, h, true)).sum::<f32>();
        ui.painter().hline(start..=r.right(), y, line);
        let mut tabs = Rect::from_min_max(pos2(start, r.top()), pos2(r.right() - 45., y));
        tabs.max.x = self.position_buttons(ui, tabs);
        let spacing = ((tabs.width() - labels) / visible.len() as f32).clamp(10., 33.);
        ui.scope_builder(UiBuilder::new().max_rect(tabs), |ui| {
            ui.set_clip_rect(tabs.expand(2.));
            ScrollArea::horizontal()
                .id_salt("md-tabs")
                .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    x = ui.min_rect().left();
                    for (i, t) in visible.iter().enumerate() {
                        let w = width(ui, t, h, true) + spacing;
                        let a = box_at(x, r.top(), w, m.tabs);
                        let res = hit(ui, a, ("tab-md", i), true);
                        let on = i == self.sk_ui.solid.tab;
                        if res.hovered() {
                            ui.painter().rect_filled(a, 4., ui.colors().wash);
                        }
                        center(ui, a.center(), t, h, true, if on { ui.colors().accent } else { ui.colors().ink });
                        if on {
                            ui.painter()
                                .rect_filled(box_at(x + 3., y - 2., w - 6., 3.), 2., BLUE);
                        }
                        if res.clicked() {
                            self.sk_ui.close();
                            self.sk_ui.solid.tab = i;
                        }
                        x += w;
                    }
                    ui.set_min_width(x - ui.min_rect().left());
                });
        });
        if ib(
            ui,
            box_at(r.right() - 44., r.top(), 32., m.tabs),
            if m.tools == 0. {
                "ChevronDown"
            } else {
                "ChevronUp"
            },
            "md-fold",
            "Свернуть или развернуть ленту",
            false,
            16.,
        )
        .clicked()
        {
            self.sk_ui.ribbon_folded ^= true;
        }
        if m.tools == 0. {
            return;
        }
        let order: &[usize] = match self.sk_ui.solid.tab {
            1 => &[0, 1, 4, 5, 7],
            2 => &[6, 1, 5, 7],
            3 => &[0, 1, 4, 6],
            4 => &[0, 1, 5, 3],
            5 => &[3, 2, 6, 7],
            6 => &[5, 4, 6, 7],
            7 => &[5, 3, 2],
            8 => &[3, 0, 2, 5],
            _ => &[0, 1, 2, 3, 4, 5, 6, 7],
        };
        let available = r.width() - start;
        let scale = (available / 1492.).min(1.);
        let mut x = start;
        for &idx in order {
            let (id, t, w, pins) = BANKS[idx];
            let w = w * scale;
            let cap = if m.small { 20. } else { 26. };
            let rect = box_at(x + 4., r.bottom() - cap - 5., w - 8., cap);
            let mut list = Vec::new();
            for pin in pins.split_whitespace() {
                if let Some(row) = cat::group(id).iter().find(|row| row.0 == pin) {
                    list.push(*row);
                }
            }
            let step = (w - 10.) / list.len() as f32;
            for (j, (cmd, g, tip)) in list.into_iter().enumerate() {
                let a = box_at(
                    x + 5. + step * j as f32,
                    y + 6.,
                    step - 1.,
                    rect.top() - y - 7.,
                );
                let on = self.solid_status().0 == g && !matches!(g, "box" | "Boxes");
                let hint = cat::hint(cmd);
                let name = if hint.is_empty() {
                    tip.into()
                } else {
                    format!("{tip} ({hint})")
                };
                if ib(
                    ui,
                    a,
                    g,
                    (id, cmd),
                    &name,
                    on,
                    31_f32.min(a.height() - 3.).min(step - 2.),
                )
                .clicked()
                {
                    if let Some(key) = cmd.strip_prefix('>') {
                        self.sk_ui.toggle(key, a.left_bottom());
                    } else {
                        self.sk_command(cmd);
                    }
                }
            }
            let res = hit(ui, rect, ("group", id), true);
            let open = self.sk_ui.menu.is_some_and(|(k, _)| k == id);
            if res.hovered() || open {
                ui.painter().rect_filled(rect, 5., ui.colors().active);
            }
            let color = if open { ui.colors().accent } else { ui.colors().ink };
            let f = (12. * scale.sqrt()).max(10.);
            let short = [
                "СОЗДАНИЕ",
                "ПРАВКА",
                "СБОРКА",
                "КОНФИГ.",
                "ОПОРЫ",
                "АНАЛИЗ",
                "ВСТАВКА",
                "ВЫБОР",
            ];
            let t = if width(ui, t, f, true) + 19. > rect.width() {
                short[idx]
            } else {
                t
            };
            let arrow = width(ui, t, f, true) + 16. < rect.width();
            let pt = rect.center() - vec2(if arrow { 9. } else { 0. }, 0.);
            center(ui, pt, t, f, true, color);
            if arrow {
                chev(
                    ui,
                    pt + vec2(width(ui, t, f, true) / 2. + 13., 0.),
                    open,
                    color,
                );
            }
            if res.clicked() {
                let left = if r.width() >= 1710. {
                    match idx {
                        0 => x + 13.,
                        5 => r.right() - 522.,
                        6 => r.right() - 481.,
                        _ => x,
                    }
                } else {
                    x
                };
                self.sk_ui.toggle(id, pos2(left, r.bottom() + 1.));
            }
            x += w;
            ui.painter().vline(x, y + 6. ..=r.bottom() - 6., line);
        }
    }
}
