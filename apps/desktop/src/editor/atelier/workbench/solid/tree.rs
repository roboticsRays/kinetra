use super::*;
pub(super) fn node(
    ui: &mut Ui,
    depth: usize,
    g: &str,
    name: &str,
    expand: Option<bool>,
    badge: Option<usize>,
    visible: Option<bool>,
    active: bool,
    grounded: bool,
    h: f32,
) -> (Response, bool) {
    let (a, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let mut r = a.shrink2(vec2(9., 0.));
    let eye = visible.map(|on| {
        let area = centered(r.right_center() - vec2(15., 0.), 24.);
        r.max.x -= 28.;
        (on, area)
    });
    let res = ui.interact(r, ui.next_auto_id().with("node"), Sense::click());
    if active || res.hovered() {
        ui.painter().rect_filled(
            a.shrink2(vec2(9., 0.)),
            5.,
            if active { ui.colors().active } else { ui.colors().wash },
        );
    }
    let at = r.left_center()
        + vec2(
            12. + depth.min(5) as f32 * (if a.width() < 250. { 10. } else { 14. }),
            0.,
        );
    if let Some(open) = expand {
        solid_icon(
            ui,
            if open { "ChevronDown" } else { "ChevronRight" },
            at,
            13.,
        );
    }
    solid_icon(ui, g, at + vec2(24., 0.), 17.);
    if grounded {
        let c = r.right_center() - vec2(11., 0.);
        let pen = Stroke::new(1.7, ui.colors().accent);
        let p = ui.painter();
        p.circle_stroke(c + vec2(0., -5.5), 2., pen);
        p.line_segment([c - vec2(0., 3.5), c + vec2(0., 7.)], pen);
        p.line_segment([c + vec2(-4., -1.), c + vec2(4., -1.)], pen);
        for side in [-1., 1.] {
            let pt = |x: f32, y| c + vec2(side * x, y);
            p.line_segment([c + vec2(0., 7.), pt(5., 5.)], pen);
            p.line_segment([pt(5., 5.), pt(7., 1.)], pen);
            p.line_segment([pt(7., 1.), pt(3.5, 2.)], pen);
        }
        r.max.x -= 24.;
    }
    if let Some(n) = badge {
        let pill = Rect::from_center_size(r.right_center() - vec2(18., 0.), vec2(23., 20.));
        ui.painter().rect_filled(pill, 4., ui.colors().wash);
        center(ui, pill.center(), &n.to_string(), 11.5, false, ui.colors().muted);
        r.max.x -= 33.;
    }
    let h = if h < 25. { 12.5 } else { 14. };
    let mut title = name.to_owned();
    let max = (r.right() - at.x - 44.).max(5.);
    while !title.is_empty() && width(ui, &title, h, active) > max {
        title.pop();
    }
    if title != name {
        title.push('…');
    }
    left(
        ui,
        at + vec2(41., 0.),
        &title,
        h,
        active || depth == 0,
        if active {
            ui.colors().accent
        } else if visible == Some(false) {
            ui.colors().muted
        } else {
            ui.colors().ink
        },
    );
    let toggle = eye.is_some_and(|(on, area)| {
        ib(
            ui,
            area,
            if on { "Eye" } else { "EyeOff" },
            res.id.with("eye"),
            "Видимость",
            false,
            15.,
        )
        .clicked()
    });
    (
        if title != name {
            res.on_hover_text(name)
        } else {
            res
        },
        toggle,
    )
}
pub(super) fn icon(p: &Part) -> &'static str {
    match p.spec.base.as_ref().map(|op| op.key.as_str()) {
        Some("cylinder" | "sphere" | "torus" | "coil" | "cone") => {
            match p.spec.base.as_ref().unwrap().key.as_str() {
                "sphere" => "sphere",
                "torus" => "torus",
                "coil" => "coil",
                _ => "cylinder",
            }
        }
        Some("pipe" | "sweep") => "pipe",
        Some("loft") => "loft",
        Some("revolve") => "revolve",
        Some("rib") => "rib",
        _ => {
            if let Some(pull) = &p.spec.pull {
                return if pull.is_revolve() { "revolve" } else { "extrude" };
            }
            p.geometry_icon()
        }
    }
}
impl Editor {
    pub(super) fn solid_tree(&mut self, ui: &mut Ui, m: Metrics) {
        let r = ui.available_rect_before_wrap();
        let top = r.top();
        let y = top + if m.small { 20. } else { 30. };
        let off = if m.small { 10. } else { 17. };
        let x = r.left() + off;
        let y2 = y + if m.small { 36. } else { 46. };
        let end = y2 + if m.small { 24. } else { 35. };
        let bottom = r.bottom() - if m.small { 34. } else { 49. };
        let l = Stroke::new(1., ui.colors().line);
        left(
            ui,
            pos2(x, y),
            "Дерево построений",
            if r.width() < 231. { 14. } else { 17. },
            true,
            ui.colors().ink,
        );
        if ib(
            ui,
            centered(pos2(r.right() - 26., y), 27.),
            "PanelLeft",
            "md-hide",
            "Скрыть дерево",
            false,
            16.,
        )
        .clicked()
        {
            self.shell.hide_left = true;
        }
        let h = if m.small { 29. } else { 36. };
        let field = box_at(x, y2 - h / 2., r.width() - 2. * off - h - 8., h);
        outline(ui, field, 6., ui.colors().input, ui.colors().line);
        solid_icon(ui, "Search", field.left_center() + vec2(18., 0.), 17.);
        ui.put(
            Rect::from_min_max(field.min + vec2(34., 2.), field.max - vec2(4., 2.)),
            TextEdit::singleline(&mut self.sk_ui.query)
                .frame(false)
                .font(font(ui, if m.small { 12. } else { 14. }, false))
                .hint_text("Поиск по дереву")
                .vertical_align(Align::Center),
        );
        let a = centered(pos2(r.right() - off - h / 2., y2), h);
        outline(ui, a, 6., ui.colors().panel, ui.colors().line);
        if ib(
            ui,
            a,
            "ListFilter",
            "md-filter",
            "Фильтр видимости",
            self.sk_ui.solid.filter != 0,
            18.,
        )
        .clicked()
        {
            self.sk_ui.toggle("%filter", pos2(x, a.bottom()));
        }
        for v in [end, bottom] {
            ui.painter().hline(r.x_range(), v, l);
        }
        let bar = Rect::from_min_max(pos2(r.left(), bottom), r.max);
        solid_icon(ui, "MessageSquare", bar.left_center() + vec2(26., 0.), 16.);
        left(
            ui,
            bar.left_center() + vec2(44., 0.),
            "Комментарии",
            14.,
            true,
            ui.colors().ink,
        );
        solid_icon(ui, "Plus", bar.right_center() - vec2(26., 0.), 16.);
        if hit(ui, bar, "comments", true).clicked() {
            self.viewport_action("comments");
        }
        let a = Rect::from_min_max(pos2(r.left(), end + 6.), pos2(r.right(), bottom - 4.));
        ui.scope_builder(UiBuilder::new().max_rect(a), |ui| {
            ui.set_clip_rect(a);
            ScrollArea::vertical().id_salt("md-list").show(ui, |ui| {
                if let Some(issue)=self.missing_binding().cloned() {
                    let button=Button::new(RichText::new(format!("!  {}\nЗаменить опору…",self.binding_title(&issue))).color(Color32::from_rgb(171,48,13)).strong())
                        .fill(Color32::from_rgb(255,230,215)).wrap();
                    let row=ui.add_sized([ui.available_width(),50.],button).on_hover_text(&issue.text);
                    if row.clicked(){self.show_binding(issue.clone());}
                    row.context_menu(|ui|{
                        if ui.button("Заменить опору…").clicked(){self.show_binding(issue);ui.close_menu();}
                    });
                    ui.add_space(5.);
                }
                if self.sk_ui.solid.details {
                    if ui.button("Вернуться к дереву построений").clicked()
                    {
                        self.sk_ui.solid.details = false;
                    }
                    self.tree_contents(ui, false);
                    return;
                }
                ui.spacing_mut().item_spacing.y = 0.;
                let h = if m.small { 23. } else { 26.5 };
                self.model_outline(ui, h);
            });
        });
    }
    pub(super) fn solid_steps(&mut self, ui: &mut Ui, m: Metrics) {
        let a = ui.available_rect_before_wrap();
        let y = a.center().y;
        let step = if m.small { 28. } else { 34. };
        let mut x = a.left() + 12.;
        let now = ui.input(|i| i.time);
        let (at, n) = self.doc.build_range();
        let k = at.unwrap_or(n);
        let playing = self.sk_ui.solid.stepping.is_some();
        let mut target = None;
        let enabled = self.model_tool.is_none()
            && self.pull.is_none()
            && self.sk_ui.solid.direct.is_none()
            && self.controls.current.is_none()
            && self.sk_ui.solid.extra.is_none()
            && !self.joint_interaction();
        if !enabled {
            self.sk_ui.solid.stepping = None;
        }
        for (j, (g, t, to)) in [
            ("SkipBack", "В начало", 0),
            ("StepBack", "Назад", k.saturating_sub(1)),
            (
                if playing { "Pause" } else { "Play" },
                "Воспроизвести или приостановить",
                if k == n { 0 } else { k },
            ),
            ("StepForward", "Вперёд", (k + 1).min(n)),
            ("SkipForward", "В конец", n),
        ]
        .into_iter()
        .enumerate()
        {
            if ib(
                ui,
                centered(pos2(x + step / 2., y), step - 2.),
                g,
                ("play", j),
                t,
                false,
                16.,
            )
            .clicked()
                && enabled
                && n > 0
            {
                self.sk_ui.solid.stepping = if j == 2 && !playing { Some(now) } else { None };
                target = Some(to);
            }
            x += step;
        }
        if let Some(t) = self.sk_ui.solid.stepping {
            if now - t > 0.55 {
                if k < n {
                    target = Some(k + 1);
                    self.sk_ui.solid.stepping = Some(now);
                } else {
                    self.sk_ui.solid.stepping = None;
                }
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(55));
        }
        ui.painter()
            .vline(x + 8., y - 10. ..=y + 10., Stroke::new(1., ui.colors().line));
        if ib(
            ui,
            centered(pos2(a.right() - 28., y), step - 2.),
            "Settings",
            "md-timeline-settings",
            "История и порядок операций",
            false,
            17.,
        )
        .clicked()
        {
            self.solid_action("history");
        }
        let end = a.right() - if m.small { 86. } else { 250. };
        let b = box_at(end, a.top(), a.right() - end - 52., m.time);
        solid_icon(ui, "SquareTerminal", b.left_center() + vec2(15., 0.), 16.);
        if !m.small {
            left(
                ui,
                b.left_center() + vec2(31., 0.),
                "Текстовые команды",
                13.5,
                false,
                ui.colors().ink,
            );
            chev(ui, b.right_center() - vec2(24., 0.), true, ui.colors().ink);
        }
        if hit(ui, b, "md-console", true).clicked() {
            self.sk_ui.solid.command = true;
        }
        let area = box_at(x + 18., a.top(), end - x - 25., m.time);
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ui.set_clip_rect(area);
            ScrollArea::horizontal().id_salt("md-track").show(ui, |ui| {
                let mut x = ui.min_rect().left();
                let w = step + 4.;
                let events=self.doc.build_order();
                for (j, ((id, g, t, excluded),event)) in self.ribbon_events().into_iter().zip(events).enumerate() {
                    if k == j {
                        ui.painter()
                            .vline(x, y - 13. ..=y + 13., Stroke::new(2., ui.colors().muted));
                    }
                    let i =
                        id.and_then(|id| self.doc.parts.iter().position(|p| p.spec.model_id == id));
                    let g = i.map_or(g, |i| icon(&self.doc.parts[i]));
                    let res = ib(
                        ui,
                        centered(pos2(x + w / 2., y), step - 3.),
                        g,
                        ("step", j),
                        &t,
                        i.is_some_and(|i| self.body_highlighted(i)),
                        20.,
                    );
                    if event.flagged(self) {
                        ui.painter().circle_filled(res.rect.right_top()+vec2(-3.,4.),4.5,Color32::from_rgb(219,70,25));
                    }
                    if res.secondary_clicked() { self.sk_ui.solid.stepping=None; target=None; }
                    res.context_menu(|ui| self.event_menu(ui,event,excluded,enabled));
                    if res.clicked() && enabled {
                        if let Some(i) = i {
                            self.pick_group(vec![i]);
                        } else {
                            target = Some(j + 1);
                        }
                    }
                    if res.double_clicked() && enabled {
                        target = Some(j + 1);
                    }
                    x += w;
                }
                if k == n {
                    ui.painter()
                        .vline(x, y - 13. ..=y + 13., Stroke::new(2., ui.colors().muted));
                }
                left(
                    ui,
                    pos2(x + 10., y),
                    &format!("{k} / {n}"),
                    13.,
                    false,
                    ui.colors().muted,
                );
                x += 92.;
                if let Some(i) = self.doc.selected
                    && self.doc.parts[i].spec.pull.is_some()
                    && self.pull.is_none()
                    && !self.joint_interaction()
                {
                    let spin = self.doc.parts[i].spec.pull.as_ref().is_some_and(|p| p.is_revolve());
                    let label = if spin { "Вращение" } else { "Выдавливание" };
                    let title = format!("{label} {}", i + 1);
                    let w = width(ui, &title, 13., false) + 40.;
                    let button = box_at(x, y - 14., w, 28.);
                    let action = hit(ui, button, "edit-current-pull", enabled)
                        .on_hover_text(format!("Изменить операцию «{label}»"));
                    if action.hovered() {
                        ui.painter().rect_filled(button, 4., ui.colors().active);
                    }
                    solid_icon(ui, if spin { "revolve" } else { "extrude" }, button.left_center() + vec2(14.,0.), 16.);
                    left(ui, button.left_center() + vec2(28.,0.), &title, 13., false, ui.colors().accent);
                    if enabled && action.clicked() {
                        self.begin_pull(Some((i, None)));
                    }
                    x += w;
                }
                ui.set_min_width(x - ui.min_rect().left());
            });
        });
        if let Some(to) = target
            && to != k
            && let Err(e) = self.roll_build(to)
        {
            self.message = e.to_string();
            self.sk_ui.solid.stepping = None;
        }
    }
}
