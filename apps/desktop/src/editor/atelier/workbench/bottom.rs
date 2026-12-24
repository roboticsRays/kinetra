use super::*;
fn divider(ui: &Ui, x: f32, y: f32) {
    ui.painter()
        .vline(x, (y - 11.)..=(y + 11.), Stroke::new(1., ui.colors().line));
}
impl Editor {
    pub(super) fn sketch_footer(&mut self, ui: &mut Ui, m: Metrics) {
        let r = ui.available_rect_before_wrap();
        let y = r.center().y;
        ui.painter()
            .hline(r.x_range(), r.top(), Stroke::new(1., ui.colors().line));
        let compact = r.width() < 1150.;
        let mut x = r.left() + if compact { 6. } else { 16. };
        let size = if m.small { 13. } else { 15. };
        let active = self.mode();
        for (mode, g, name) in workspace::MODES {
            let on = mode == active;
            let with_name = !compact || on;
            let w = if with_name {
                width(ui, name, size, true) + if compact { 40. } else { 61. }
            } else {
                40.
            };
            let rect = box_at(x, r.top() + 1., w, m.foot - 1.);
            let res = hit(ui, rect, ("mode", name), true).on_hover_text(name);
            if on || res.hovered() {
                ui.painter().rect_filled(
                    rect,
                    0.,
                    if on {
                        ui.colors().canvas
                    } else {
                        ui.colors().wash
                    },
                );
            }
            if on {
                ui.painter()
                    .rect_filled(box_at(x, r.bottom() - 3., w, 3.), 0., BLUE);
            }
            let at = pos2(x + if compact { 18. } else { 25. }, y);
            glyph(ui, g, at, 18., true);
            if with_name {
                left(
                    ui,
                    at + vec2(19., 0.),
                    name,
                    size,
                    true,
                    if on { ui.colors().accent } else { ui.colors().ink },
                );
            }
            if res.clicked() {
                self.navigate(mode);
            }
            x += w;
        }
        let sketch = self.draft.is_some();
        let step = self.draft.as_ref().map_or(5., |d| d.grid);
        let zoom = self
            .draft
            .as_ref()
            .map_or(self.camera.zoom / self.doc.home_zoom().unwrap_or(1.).max(0.001), |d| d.zoom / 4.);
        let model = active==Model && !self.picking_plane;
        let snap = if model {!self.sk_ui.solid.free} else {self.pen().is_some_and(|a| a.magnet)};
        let grid = self.pen().map_or(self.nav.grid, |a| a.grid_visible());
        let mut right = r.right() - 8.;
        for (key, g, t, w) in [
            ("fit", "Scan", String::new(), 50.),
            ("zoom", "", format!("{:.0}%", zoom * 100.), 98.),
            ("units", "", "мм".to_string(), 42.),
            ("snap", "Magnet", "Привязки".to_string(), 118.),
            ("grid", "Grid2x2", if model {"Сетка".into()}else{format!("Сетка {step} мм")}, if model{94.}else{149.}),
        ] {
            let mini = compact && matches!(key, "snap" | "grid");
            let w = if mini { 48. } else { w };
            right -= w;
            if right < x {
                break;
            }
            divider(ui, right, y);
            let area = box_at(right + 2., y - 15., w - 4., 30.);
            let enabled = model && key == "snap" || key == "fit" || key == "grid" || sketch && key != "units";
            let res = hit(ui, area, ("foot", key), enabled);
            if res.hovered() && enabled {
                ui.painter().rect_filled(area, 4., ui.colors().wash);
            }
            let active = key == "grid" && grid || key == "snap" && snap;
            let ink = if !enabled {
                ui.colors().muted
            } else if active {
                ui.colors().accent
            } else {
                ui.colors().ink
            };
            if !g.is_empty() {
                glyph(
                    ui,
                    g,
                    pos2(right + if mini { 23. } else { 25. }, y),
                    17.,
                    enabled,
                );
            }
            if !mini {
                if !t.is_empty() {
                    center(
                        ui,
                        area.center()
                            + vec2(
                                match key {
                                    "zoom" => -8.,
                                    "snap" => 11.,
                                    "grid" => 7.,
                                    _ => 0.,
                                },
                                0.,
                            ),
                        &t,
                        13.5,
                        false,
                        ink,
                    );
                }
                if !model && matches!(key, "zoom" | "grid") {
                    chev(ui, pos2(area.right() - 20., y), false, ink);
                }
            }
            if res.clicked() {
                match key {
                    "fit" => self.sk_command("$fit"),
                    "grid" if model => self.nav.grid^=true,
                    "snap" if model => self.sk_ui.solid.free^=true,
                    "snap" => {
                        if let Some(a) = self.pen_mut() {
                            a.magnet ^= true;
                        }
                    }
                    "grid" | "zoom" => self.sk_ui.toggle(
                        key,
                        pos2(
                            right - 100.,
                            r.top() - if key == "grid" { 158. } else { 155. },
                        ),
                    ),
                    _ => {}
                }
            }
        }
        if model {
            let (g,t)=self.solid_status();
            let at=pos2(right-width(ui,t,13.5,false)-18.,y);
            if at.x>x+28.{solid_icon(ui,g,at-vec2(17.,0.),17.);left(ui,at,t,13.5,false,ui.colors().muted);}
            return
        }
        let (state, col) = self
            .pen()
            .map_or(("Выбор плоскости", ui.colors().muted), |a| a.definition(ui));
        let t = if col == ui.colors().good {
            "Эскиз определён"
        } else {
            state
        };
        let start = right - width(ui, t, 13.5, true) - 24.;
        if start > x + 25. {
            left(ui, pos2(start, y), t, 13.5, true, col);
            if col == ui.colors().good {
                ui.painter()
                    .circle_stroke(pos2(start - 17., y), 7., Stroke::new(1., col));
                check(ui, pos2(start - 17., y), col);
            } else {
                glyph(
                    ui,
                    if sketch { "PenTool" } else { "Plane" },
                    pos2(start - 17., y),
                    15.,
                    true,
                );
            }
        }
    }
    pub(super) fn sketch_timeline(&mut self, ui: &mut Ui, m: Metrics) {
        let r = ui.available_rect_before_wrap();
        let y = r.center().y;
        ui.painter()
            .hline(r.x_range(), r.top(), Stroke::new(1., ui.colors().line));
        let mut x = r.left() + 28.;
        let draft = self.draft.is_some();
        if self.sk_ui.playing {
            let now = ui.input(|i| i.time);
            if self.can_step(true) && draft {
                if now - self.sk_ui.last_tick > 0.42 {
                    self.rewind_ui(true);
                    self.sk_ui.last_tick = now;
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(70));
            } else {
                self.sk_ui.playing = false;
            }
        }
        for (i, (g, t)) in [
            ("SkipBack", "В начало"),
            ("StepBack", "Шаг назад"),
            (
                if self.sk_ui.playing { "Pause" } else { "Play" },
                "Воспроизвести",
            ),
            ("StepForward", "Шаг вперёд"),
            ("SkipForward", "В конец"),
        ]
        .into_iter()
        .enumerate()
        {
            let forward = i >= 2;
            if image_button(
                ui,
                centered(pos2(x, y), m.time.min(27.)),
                g,
                t,
                false,
                draft && self.can_step(forward),
            )
            .clicked()
            {
                if i == 2 {
                    self.sk_ui.playing ^= true;
                } else {
                    self.sk_ui.playing = false;
                    let count = self.draft.as_ref().map_or(1, |d| match i {
                        0 => d.past.len() + 1,
                        4 => d.future.len(),
                        _ => 1,
                    });
                    for _ in 0..count {
                        if !self.can_step(forward) {
                            break;
                        }
                        self.rewind_ui(forward);
                    }
                }
            }
            x += 34.;
        }
        divider(ui, x - 6., y);
        if draft {
            x += 24.;
            if image_button(
                ui,
                centered(pos2(x, y), m.time.min(30.)),
                "PenTool",
                "История эскиза",
                true,
                true,
            )
            .clicked()
            {
                self.reveal("$history");
            }
            x += 27.;
        }
        ui.painter()
            .vline(x, (y - 12.)..=(y + 13.), Stroke::new(1.7, ui.colors().muted));
        ui.painter().add(Shape::convex_polygon(
            vec![
                pos2(x - 5., y - 13.),
                pos2(x + 5., y - 13.),
                pos2(x, y - 7.),
            ],
            ui.colors().muted,
            Stroke::NONE,
        ));
        if image_button(
            ui,
            centered(pos2(r.right() - 28., y), m.time.min(26.)),
            "Settings",
            "Настройки эскиза",
            false,
            draft,
        )
        .clicked()
        {
            self.sk_command("options");
        }
        divider(ui, r.right() - 55., y);
        let c = pos2(r.right() - 161., y);
        let res = hit(
            ui,
            Rect::from_center_size(c, vec2(191., m.time - 2.)),
            "commands",
            draft,
        );
        glyph(ui, "SquareTerminal", c - vec2(73., 0.), 15., draft);
        center(
            ui,
            c + vec2(6., 0.),
            "Текстовые команды",
            13.,
            false,
            if draft { ui.colors().ink } else { OFF },
        );
        chev(ui, c + vec2(77., 0.), true, ui.colors().muted);
        if res.clicked() {
            self.sk_command("$search");
        }
        if draft && !self.message.is_empty() && x + 64. < c.x - 110. {
            let clip = Rect::from_min_max(pos2(x + 20., r.top()), pos2(c.x - 110., r.bottom()));
            ui.painter().with_clip_rect(clip).text(
                clip.left_center(),
                Align2::LEFT_CENTER,
                &self.message,
                font(ui, 12., false),
                ui.colors().muted,
            );
            hit(ui, clip, "message", false).on_hover_text(&self.message);
        }
    }
}
