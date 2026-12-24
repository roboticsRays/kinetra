use super::*;
impl Editor {
    pub(super) fn solid_controls(&mut self, ui: &mut Ui, r: Rect, m: Metrics, tools: bool) {
        self.solid_cube(ui, r);
        let y = r.top() + if m.small { 22. } else { 31. };
        let mut x = r.left() + 16.;
        let style = match self.camera.style {
            view::Style::Edges => "С рёбрами",
            view::Style::Shaded => "Тонированный",
            view::Style::Wire => "Каркас",
            view::Style::Hidden => "Скрытые линии",
        };
        for (id, g, t, w) in [
            ("%toggle", "PanelLeft", "", 33.),
            ("%home", "House", "", 33.),
            ("%look", "", "Общий вид", 115.),
            (
                "%style",
                "box",
                style,
                if style == "С рёбрами" {
                    136.
                } else {
                    165.
                },
            ),
        ] {
            if id == "%toggle" && !self.shell.hide_left {
                continue;
            }
            if x + w > r.right() - 121. {
                break;
            }
            let a = box_at(x, y - 15., w, 31.);
            let res = hit(ui, a, id, true);
            outline(ui, a, 6., if res.hovered() { ui.colors().active } else { ui.colors().panel }, ui.colors().line);
            if !g.is_empty() {
                solid_icon(ui, g, a.left_center() + vec2(17., 0.), 16.);
            }
            if !t.is_empty() {
                left(
                    ui,
                    a.left_center() + vec2(if g == "" { 11. } else { 35. }, 0.),
                    t,
                    13.5,
                    false,
                    ui.colors().ink,
                );
                chev(ui, a.right_center() - vec2(18., 0.), false, ui.colors().ink);
            }
            if res.clicked() {
                match id {
                    "%home" => self.go_home(),
                    "%toggle" => self.shell.hide_left = false,
                    _ => self.sk_ui.toggle(id, a.left_bottom() + vec2(0., 3.)),
                }
            }
            x += w + 7.;
        }
        let h = if r.height() < 520. { 30. } else { 38. };
        let rail = box_at(
            r.right() - 60.,
            r.bottom() - h * 5. - 34.,
            44.,
            h * 5. + 14.,
        );
        if r.height() > 310. && self.nav.toolbar {
            outline(ui, rail, 9., ui.colors().panel, ui.colors().line);
            for (j, (g, t)) in [
                ("Orbit", "Орбита"),
                ("Hand", "Панорама"),
                ("ZoomIn", "Приблизить"),
                ("ZoomOut", "Отдалить"),
                ("Scan", "Вписать"),
            ]
            .into_iter()
            .enumerate()
            {
                let at = pos2(
                    rail.center().x,
                    rail.top() + 4. + (j as f32 + 0.5) * h + if j > 1 { 6. } else { 0. },
                );
                if ib(
                    ui,
                    centered(at, h - 3.),
                    g,
                    ("md-rail", j),
                    t,
                    j == self.sk_ui.pan as usize,
                    19.,
                )
                .clicked()
                {
                    match j {
                        0 | 1 => {
                            self.sk_ui.pan = j == 1;
                            self.set_pan(j == 1);
                        }
                        2 => self.camera.scale(1.25),
                        3 => self.camera.scale(0.8),
                        _ => self.camera.fit(),
                    }
                }
            }
        }
        let mid = r.center().x;
        let y = r.bottom() - if m.small { 26. } else { 43. };
        let max = (r.width() - 158.).max(60.);
        if let Some(label) = self.placement_prompt()
            .or_else(|| self.sk_ui.solid.direct.as_ref().map(|d| d.prompt())) {
            let w = (width(ui, label, 14., false) + 100.).min(max);
            if w > 190. {
                let b = box_at(mid - w / 2., y - 20., w, 42.);
                outline(ui, b, 8., ui.colors().panel, ui.colors().line);
                solid_icon(ui, "MousePointer2", b.left_center() + vec2(23., 0.), 16.);
                if width(ui, label, 14., false) + 85. <= w {
                    left(ui, b.left_center() + vec2(41., 0.), label, 14., false, ui.colors().ink);
                }
                let esc = Rect::from_center_size(b.right_center() - vec2(31., 0.), vec2(31., 23.));
                outline(ui, esc, 4., ui.colors().wash, ui.colors().line);
                center(ui, esc.center(), "Esc", 12., true, ui.colors().muted);
                if hit(ui, b, "md-esc", true).clicked() {
                    if self.placing(){
                        self.assembly.clear();
                        self.clear_model_selection();
                    } else {
                        self.stop_direct();
                    }
                }
            }
        } else if !tools && max >= 140. && self.edit_owner().is_none() {
            let edit = self
                .doc
                .selected
                .is_some_and(|i| self.doc.parts.get(i).is_some_and(|p| p.spec.pull.is_some()));
            let quick = if self.folder.is_some() {
                [
                    if self.is_assembly() {
                        ("%joint", "joint3", "Соединение", 148.)
                    } else {
                        ("%send_assembly", "Boxes", "В сборку", 112.)
                    },
                    ("%make_sheet", "DraftingCompass", "Создать чертёж", 162.),
                    ("%sketch", "addsketch", "Создать эскиз", 166.),
                ]
            } else if self.doc.parts.is_empty()
                || (!self.is_assembly() && (!self.doc.sketches.is_empty() || edit))
            {
                [
                    ("%sketch", "addsketch", "Создать эскиз", 149.),
                    ("%extrude", "extrude", "Выдавливание", 150.),
                    if edit {
                        let spin = self.doc.selected.and_then(|i| self.doc.parts[i].spec.pull.as_ref()).is_some_and(|p| p.is_revolve());
                        ("%edit_pull", "FileCog", if spin { "Изменить вращение" } else { "Изменить выдавливание" }, 220.)
                    } else {
                        ("%revolve", "revolve", "Вращение", 142.)
                    },
                ]
            } else {
                [
                    ("%offset_face", "face", "Смещение грани", 160.),
                    ("%shell", "shell", "Оболочка", 122.),
                    ("%plane.at_angle", "angled", "Плоскость под углом", 186.),
                ]
            };
            let full = quick.iter().map(|t| t.3).sum::<f32>() + 12.;
            let w = full.min(max);
            let b = box_at(mid - w / 2., y - 21., w, 42.);
            outline(ui, b, 9., ui.colors().panel, ui.colors().line);
            let mut x = b.left() + 6.;
            for (i, (cmd, g, t, len)) in quick.into_iter().enumerate() {
                let len = if w < full { (w - 12.) / 3. } else { len };
                let a = box_at(x, y - 17., len, 34.);
                let res = hit(ui, a, ("quick", cmd), true).on_hover_text(t);
                if res.hovered() {
                    ui.painter().rect_filled(a, 5., ui.colors().active);
                }
                if i > 0 {
                    ui.painter()
                        .vline(x, y - 10. ..=y + 10., Stroke::new(1., ui.colors().line));
                }
                if w >= full {
                    solid_icon(ui, g, a.left_center() + vec2(19., 0.), 18.);
                    left(ui, a.left_center() + vec2(36., 0.), t, 13.5, false, ui.colors().ink);
                } else {
                    solid_icon(ui, g, a.center(), 19.);
                }
                if res.clicked() {
                    self.sk_command(cmd);
                }
                x += len;
            }
        }
        let now = ui.input(|s| s.time);
        let notice = &mut self.sk_ui.solid.notice;
        if notice.0 != self.message {
            *notice = (self.message.clone(), now);
        }
        if !self.message.is_empty()
            && now - notice.1 < 4.
            && !self.message.starts_with("Выбрано тел")
            && self.sk_ui.solid.direct.is_none()
        {
            let mut text = self.message.clone();
            while width(ui, &text, 13., false) > max - 26. && !text.is_empty() {
                text.pop();
            }
            if text != self.message {
                text.push('…');
            }
            let b = Rect::from_center_size(
                pos2(mid, y - 46.),
                vec2(width(ui, &text, 13., false) + 22., 31.),
            );
            outline(ui, b, 6., ui.colors().panel, ui.colors().line);
            center(ui, b.center(), &text, 13., false, ui.colors().ink);
            hit(ui, b, "md-msg", true).on_hover_text(&self.message);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(4));
        }
    }
}
