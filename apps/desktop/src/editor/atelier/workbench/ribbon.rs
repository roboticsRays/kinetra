use super::*;

const MODEL_TABS: &[&str] = &[
    "Тела",
    "Поверхности",
    "Сетка",
    "Листовой металл",
    "Пластик",
    "Управление",
    "Утилиты",
    "Описание 3D-модели",
    "Автоматизация",
];

pub(super) fn model_tabs() -> &'static [&'static str] {
    // Keep the other tool sets hidden in both ribbons until they are ready.
    &MODEL_TABS[..1]
}

impl Editor {
    pub(super) fn sketch_header(&mut self, ui: &mut Ui, m: Metrics) {
        let r = ui.available_rect_before_wrap();
        let c = r.center().y;
        let tight = r.width() < 1350.;
        let name_w = if tight { 151. } else { 212. };
        let brand = box_at(0., 0., name_w, m.head);
        if hit(ui, brand, "brand", true).clicked() {
            self.navigate(Home);
        }
        let pad = if tight { 10. } else { 18. };
        workspace::draw_brand(ui, brand.shrink2(vec2(pad, 4.)));
        ui.painter()
            .vline(name_w, c - 15. ..=c + 15., Stroke::new(1., ui.colors().line));
        let mut x = name_w + if tight { 7. } else { 20. };
        let h = if tight { 13. } else { 14.5 };
        for (i, (key, t)) in [
            ("file", "Файл"),
            ("edit", "Правка"),
            ("view", "Вид"),
            ("insert", "Вставка"),
            ("tools", "Инструменты"),
            ("help", "Справка"),
        ]
        .into_iter()
        .enumerate()
        {
            if r.width() < 1090. && (i == 3 || i == 5) {
                continue;
            }
            let w = width(ui, t, h, false) + if tight { 12. } else { 21. };
            let rect = box_at(x, c - 16., w, 32.);
            let key = if self.mode()==Model && !self.picking_plane { match key {"insert"=>"%insert", "tools"=>"%tools", "file"=>"%file","edit"=>"%edit","view"=>"%view","help"=>"%help", _=>key} } else {key};
            let res = hit(ui, rect, key, true);
            if res.hovered() || self.sk_ui.menu.is_some_and(|(k, _)| k == key) {
                ui.painter().rect_filled(rect, 5., ui.colors().active);
            }
            center(ui, rect.center(), t, h, false, ui.colors().ink);
            if res.clicked() {
                self.sk_ui.toggle(key, rect.left_bottom());
            }
            x += w;
        }
        let mut right = r.right() - if tight { 7. } else { 20. };
        for (key, g, tip) in [
            ("$about", "CircleHelp", "Справка"),
            ("theme", "", ""),
            ("tools", "Settings", "Настройки"),
            ("projects", "FolderOpen", "Проекты"),
            ("$redo", "Redo2", "Повторить"),
            ("$undo", "Undo2", "Отменить"),
            ("$save", "Save", "Сохранить"),
        ] {
            let wide = key == "projects" && !tight;
            let w = if wide {
                116.
            } else if tight {
                32.
            } else {
                40.
            };
            let rect = box_at(right - w, c - 17., w, 34.);
            if key == "theme" {
                self.shell.next_theme = appearance::switch(ui, rect);
                right -= w;
                continue;
            }
            let enabled = matches!(key, "tools" | "projects") || self.available(key);
            let res = hit(ui, rect, ("hdr", key), enabled).on_hover_text(tip);
            let on = key == "projects" && self.sk_ui.projects;
            if on || enabled && res.hovered() {
                ui.painter().rect_filled(rect, 5., ui.colors().active);
            }
            glyph(
                ui,
                g,
                if wide {
                    rect.left_center() + vec2(22., 0.)
                } else {
                    rect.center()
                },
                19.,
                enabled,
            );
            if wide {
                left(
                    ui,
                    rect.left_center() + vec2(40., 0.),
                    "Проекты",
                    15.,
                    true,
                    if on { ui.colors().accent } else { ui.colors().ink },
                );
            }
            if res.clicked() {
                match key {
                    "projects" => self.sk_ui.projects ^= true,
                    "tools" if self.mode()==Model && !self.picking_plane => self.sk_ui.toggle("%tools",rect.left_bottom()),
                    "tools" => self.sk_ui.toggle("tools", rect.left_bottom()),
                    _ => self.sk_command(key),
                }
            }
            right -= w;
            if matches!(key, "$undo" | "projects") && !tight {
                right -= 15.;
                ui.painter()
                    .vline(right, c - 11. ..=c + 11., Stroke::new(1., ui.colors().line));
                right -= 15.;
            }
        }
        let real = (r.center().x).clamp(x.min(right), right);
        let space = (right - x).max(0.);
        if space > 100. {
            let cx = real.clamp(x + space.min(200.) / 2., right - space.min(200.) / 2.);
            let name = self.active_name();
            let saved = !self.path.is_empty()
                && !self.project.dirty
                && self
                    .draft
                    .as_ref()
                    .is_none_or(|d| d.past.is_empty() && d.saved.is_some());
            let mut shown = name.clone();
            while width(ui, &shown, 16., true) > space.min(230.) - 32. {
                shown.pop();
            }
            if shown != name {
                shown.push('…');
            }
            let y = if m.small { c } else { c - 9. };
            center(ui, pos2(cx - 9., y), &shown, 16., true, ui.colors().ink);
            chev(
                ui,
                pos2(cx + width(ui, &shown, 16., true) * 0.5 + 7., y),
                false,
                ui.colors().ink,
            );
            if hit(ui, box_at(cx - 60., 0., 120., m.head), "title", true)
                .on_hover_text(name)
                .clicked()
            {
                self.sk_ui.projects ^= true;
            }
            if !m.small {
                if self.mode()==Model && !self.picking_plane {
                    let n=self.doc.finished_parts().count();
                    let suffix = match (n%100,n%10){(11..=14,_)=>"ов",(_,1)=>"",(_,2..=4)=>"а",_=>"ов"};
                    let sub=if self.is_assembly() || n>1 {format!("Сборка · {n} компонент{suffix}")} else {"Деталь".into()};
                    let pt=pos2(cx-width(ui,&sub,12.5,false)/2.-6.,c+12.);
                    if space>width(ui,&sub,12.5,false)+30.{
                        solid_icon(ui,"Boxes",pt,15.);
                        left(ui,pt+vec2(12.,0.),&sub,12.5,false,ui.colors().muted);
                    }
                    return;
                }
                let t = if saved {
                    "Сохранено"
                } else {
                    "Не сохранено"
                };
                let w = width(ui, t, 12., false);
                let pt = pos2(cx - w / 2. - 6., c + 12.);
                ui.painter().circle_stroke(pt, 6., Stroke::new(1., ui.colors().good));
                if saved {
                    glyph(ui, "Check", pt, 9., true);
                } else {
                    ui.painter().circle_filled(pt, 1.3, ui.colors().good);
                }
                left(ui, pt + vec2(12., 0.), t, 12., false, ui.colors().muted);
            }
        }
    }

    pub(in crate::editor) fn workspace_selector(&mut self, ui: &mut Ui, height: f32) -> f32 {
        let (_, icon, name) = match self.mode() {
            Home => ("$home", "House", "Главное меню"),
            Model if self.legacy => ("", "Box", "Пластина"),
            Model | Sketch => DESIGN,
            Drawing => DRAWING,
            Code => PROGRAMMING,
            Sim => SIMULATION,
        };
        let screen = ui.ctx().screen_rect().width();
        let side = ui
            .available_width()
            .min(if screen >= 1530. { 268. } else { 198. });
        let (slot, _) = ui.allocate_exact_size(vec2(side, height), Sense::hover());
        let full = side >= 260. && height > 48.;
        let tile = Rect::from_center_size(
            slot.center(),
            vec2(side - if full { 32. } else { 10. }, (height - 6.).min(79.)),
        );
        let res = hit(ui, tile, "workspace", true);
        if res.clicked() {
            self.sk_ui.toggle("workspace", tile.left_bottom());
        }
        if let Some(("workspace", anchor)) = &mut self.sk_ui.menu {
            *anchor = tile.left_bottom();
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
                || ui.input(|i| {
                    i.pointer.any_pressed()
                        && i.pointer
                            .hover_pos()
                            .is_some_and(|p| p.y < tile.bottom() && !tile.contains(p))
                })
            {
                self.sk_ui.close();
            }
        }
        let open = self.sk_ui.menu.is_some_and(|(key, _)| key == "workspace");
        outline(
            ui,
            tile,
            7.,
            if res.hovered() || open { ui.colors().wash } else { ui.colors().panel },
            ui.colors().line,
        );
        glyph(
            ui,
            icon,
            tile.left_center() + vec2(if full { 30. } else { 17. }, 0.),
            tile.height().min(if full { 32. } else { 22. }),
            true,
        );
        let base = tile.left_center() + vec2(if full { 59. } else { 34. }, 0.);
        let arrow = tile.right_center() - vec2(if full { 19. } else { 14. }, 0.);
        let size = if full { 15. } else { 13. };
        let scale = ((arrow.x - base.x - 10.) / width(ui, name, size, true)).min(1.);
        let offset = if tile.height() < 42. {
            0.
        } else {
            (tile.height() * 0.21).min(11.)
        };
        if offset > 0. {
            left(ui, base - vec2(0., offset + 1.), "Рабочая среда", 12., false, ui.colors().muted);
        }
        left(
            ui,
            base + vec2(0., offset),
            name,
            size * scale,
            true,
            ui.colors().ink,
        );
        chev(ui, arrow, false, ui.colors().ink);
        side
    }

    pub(super) fn sketch_ribbon(&mut self, ui: &mut Ui, m: Metrics) {
        let r = ui.available_rect_before_wrap();
        let sketch = self.draft.is_some();
        let full = r.width() >= 1530.;
        let side = self.workspace_selector(ui, r.height());
        let line = r.top() + m.tabs;
        let xr = box_at(r.right() - 45., r.top(), 35., m.tabs);
        if hit(ui, xr, "fold", true).clicked() {
            self.sk_ui.ribbon_folded ^= true;
        }
        chev(ui, xr.center(), !self.sk_ui.ribbon_folded, ui.colors().muted);
        let settings_width = if r.width() >= 1030. { 159. } else { 32. };
        if sketch {
            let settings = box_at(xr.left() - settings_width - 5., r.top(), settings_width, m.tabs);
            let res = hit(ui, settings, "edit-toolbar", true);
            if res.hovered() {
                ui.painter().rect_filled(settings.shrink(1.), 4., ui.colors().wash);
            }
            glyph(ui, "Settings", settings.left_center() + vec2(15., 0.), 16., true);
            if settings_width > 100. {
                left(ui, settings.left_center() + vec2(30., 0.), "Настроить панель", 12.5, false, ui.colors().ink);
            }
            if res.on_hover_text("Настроить панель инструментов").clicked() {
                self.sk_command("$toolbar");
            }
        }
        ui.painter()
            .hline(side..=r.right(), line - 0.5, Stroke::new(1., ui.colors().line));
        let mut x = side + 3.;
        let model = model_tabs();
        let tabs = model.iter().copied().chain(sketch.then_some("Эскиз"));
        for (i, t) in tabs.enumerate() {
            let sketch_tab = i == model.len();
            let sel = if sketch { sketch_tab } else { i == 0 };
            let enabled = i == 0 || sketch_tab;
            let h = if full { 14. } else { 11.5 };
            let w = width(ui, t, h, true)
                + if full { 31. } else { 17. }
                + if sketch_tab { 22. } else { 0. };
            if !sel && x + w > xr.left() - if sketch { settings_width + 104. } else { 0. } {
                continue;
            }
            let tr = box_at(x, r.top(), w, m.tabs);
            let res = hit(ui, tr, ("tabs", i), enabled);
            if res.clicked() && !sel {
                self.navigate(Model);
            }
            if sel {
                ui.painter()
                    .rect_filled(box_at(x + 6., line - 3., w - 12., 3.), 2., BLUE);
            }
            if sketch_tab {
                glyph(ui, "PenTool", tr.left_center() + vec2(20., 0.), 17., true);
            }
            center(
                ui,
                tr.center() + vec2(if sketch_tab { 10. } else { 0. }, 0.),
                t,
                h,
                true,
                if sel {
                    ui.colors().accent
                } else if !enabled {
                    OFF
                } else {
                    ui.colors().muted
                },
            );
            x += w;
        }
        if m.tools == 0. {
            return;
        }
        let finish = if sketch {
            if full { 165. } else { 116. }
        } else {
            0.
        };
        let (names, keys, widths) = if sketch {
            (NAMES, KEYS, WIDTHS)
        } else {
            (MODEL_NAMES, MODEL_KEYS, MODEL_WIDTHS)
        };
        let end = r.right() - finish;
        let factor = (end - side) / widths.iter().sum::<f32>();
        let mut x = side;
        for i in 0..8 {
            let w = widths[i] * factor;
            let key = keys[i];
            let h = if m.small { 20. } else { 26. };
            let cap = box_at(x + 4., r.bottom() - h - 6., w - 8., h);
            if i > 0 {
                ui.painter()
                    .vline(x, line + 6. ..=r.bottom() - 7., Stroke::new(1., ui.colors().line));
            }
            let max = ((w - 4.) / if m.small { 21. } else { 25. }).floor().max(1.) as usize;
            let pinned = if sketch {
                self.sk_ui.toolbar.pins(i)
            } else {
                vec![]
            };
            let more = pinned.len() > max;
            let page = max.saturating_sub(usize::from(more)).max(1);
            let first = if more {
                self.sk_ui.toolbar.first[i].min(pinned.len() - 1)
            } else {
                0
            };
            let pins: Vec<_> = if sketch {
                pinned
                    .iter()
                    .skip(first)
                    .take(page)
                    .map(|pin| (pin.row, pin.title.as_str()))
                    .collect()
            } else {
                MODEL_QUICK[i]
                    .iter()
                    .filter_map(|&idx| rows(key).get(idx))
                    .take(max)
                    .map(|row| (*row, row.2))
                    .collect()
            };
            let right = if more { 21. } else { 0. };
            if more {
                let next = box_at(x + w - right, line + 2., right, cap.top() - line - 3.);
                if image_button(
                    ui,
                    next,
                    "ChevronRight",
                    "Другие кнопки группы",
                    false,
                    true,
                )
                .clicked()
                {
                    self.sk_ui.toolbar.first[i] = if first + page < pinned.len() {
                        first + page
                    } else {
                        0
                    };
                }
            }
            let n = pins.len();
            for (j, ((action, g, _), t)) in pins.into_iter().enumerate() {
                let key_to_run = if action.starts_with('>') {
                    entries(&action[1..]).first().map_or("", |e| e.0)
                } else {
                    action
                };
                let cell = (w - 8. - right) / n as f32;
                let btn = box_at(
                    x + 4. + cell * j as f32,
                    line + 2.,
                    cell,
                    cap.top() - line - 3.,
                );
                let active = self
                    .pen()
                    .is_some_and(|a| a.tool == key_to_run && a.tool != "@select")
                    || !sketch && action == "$sketch";
                let enabled = self.available(key_to_run);
                let res = hit(ui, btn, ("cmd", key, j), enabled);
                if sketch && res.secondary_clicked() {
                    self.sk_ui.close();
                    self.sk_ui.toolbar.open(i);
                }
                if active || res.hovered() && enabled {
                    ui.painter().rect_filled(btn.shrink(1.), 5., ui.colors().active);
                }
                let size = (cell - 4.).clamp(
                    8.,
                    if m.small {
                        19.
                    } else if full {
                        37.
                    } else {
                        29.
                    },
                );
                if sketch || g.starts_with('#') {
                    tool_icon(ui, key_to_run, g, centered(btn.center(), size), enabled);
                } else {
                    glyph(ui, g, btn.center(), size, enabled);
                }
                if res
                    .on_hover_text(if enabled {
                        t.to_owned()
                    } else {
                        format!("{t} · недоступно")
                    })
                    .clicked()
                {
                    self.sk_command(key_to_run);
                }
            }
            let on = self.sk_ui.menu.is_some_and(|(open, _)| open == key);
            let res = hit(ui, cap, ("menu", key), true);
            if sketch && res.secondary_clicked() {
                self.sk_ui.close();
                self.sk_ui.toolbar.open(i);
            }
            if res.hovered() || on {
                ui.painter().rect_filled(cap, 5., ui.colors().active);
            }
            let font = if full { 12. } else { 10.5 };
            let t = if width(ui, names[i], font, true) + 12. > w {
                match key {
                    "create" | "solid" => "СОЗДАТЬ",
                    "modify" | "solidEdit" => "ПРАВКА",
                    "constraints" => "СВЯЗИ",
                    "configs" => "КОНФ.",
                    "analysis" => "АНАЛИЗ",
                    "insert" => "ВСТ.",
                    "assembly" => "СБ.",
                    "construction" => "ПОСТР.",
                    _ => "ВЫБ.",
                }
            } else {
                names[i]
            };
            let tw = width(ui, t, font, true);
            let col = if on { ui.colors().accent } else { ui.colors().muted };
            let room = w > tw + 27.;
            center(
                ui,
                cap.center() - vec2(if room { 7. } else { 0. }, 0.),
                t,
                font,
                true,
                col,
            );
            if room {
                chev(ui, cap.center() + vec2(tw / 2. + 7., 0.), on, col);
            }
            if res.on_hover_text(names[i]).clicked() {
                let origin = match key {
                    "constraints" => x - w * 0.27,
                    "analysis" => x - 110.,
                    _ => x,
                };
                self.sk_ui.toggle(key, pos2(origin, r.bottom()));
            }
            x += w;
        }
        if sketch {
            let rect = box_at(
                end + 3.,
                line + (m.tools - 54.).max(0.) / 2.,
                finish - 16.,
                54_f32.min(m.tools - 2.),
            );
            let ready = self.ready_to_finish();
            ui.painter().rect_filled(
                rect,
                6.,
                if ready {
                    BLUE
                } else {
                    ui.colors().pair(Color32::from_rgb(146, 175, 216), ui.colors().border)
                },
            );
            let more = box_at(rect.right() - 26., rect.top(), 26., rect.height());
            chev(ui, more.center(), false, WHITE);
            if hit(ui, more, "finish-options", true).clicked() {
                self.sk_ui
                    .toggle("finish", pos2(rect.right() - 250., r.bottom()));
            }
            let main = Rect::from_min_max(rect.min, pos2(more.left(), rect.bottom()));
            let label = main.center() + vec2(if full { 13. } else { 0. }, 0.);
            if full {
                check(ui, main.left_center() + vec2(24., 0.), WHITE);
            }
            center(
                ui,
                label,
                "Завершить\nэскиз",
                if full { 14.5 } else { 12. },
                true,
                WHITE,
            );
            if hit(ui, main, "finish", ready)
                .on_hover_text("Завершить эскиз")
                .clicked()
            {
                self.finish_sketch();
            }
        }
    }

    pub(in crate::editor) fn ribbon_popups(&mut self, ctx: &Context) {
        let Some((key, origin)) = self.sk_ui.menu else {
            return;
        };
        let (outer, first, hover) = self.floating_list(ctx, key, origin, false);
        if let Some((next, at)) = first.or(hover) {
            if next.starts_with('>') || key == "all" {
                self.sk_ui.sub = Some((next.strip_prefix('>').unwrap_or(next), at));
            } else if first.is_some() {
                self.sk_command(next);
                return;
            } else {
                self.sk_ui.sub = None;
            }
        }
        let mut inside = outer.contains(ctx.pointer_hover_pos().unwrap_or(Pos2::ZERO));
        if let Some((sub, at)) = self.sk_ui.sub {
            let (nested, chosen, _) = self.floating_list(ctx, sub, at, true);
            inside |= nested.contains(ctx.pointer_hover_pos().unwrap_or(Pos2::ZERO));
            if let Some((second, loc)) = chosen {
                if sub == "all" {
                    self.sk_ui.menu = Some((second, origin));
                    self.sk_ui.sub = None;
                } else if second.starts_with('>') {
                    self.sk_ui.sub = Some((&second[1..], loc));
                } else {
                    self.sk_command(second);
                }
                return;
            }
        }
        if !inside
            && ctx.input(|i| i.pointer.any_pressed())
            && ctx.pointer_hover_pos().is_some_and(|p| p.y >= outer.top())
        {
            self.sk_ui.close();
        }
    }
    fn floating_list(
        &self,
        ctx: &Context,
        key: &'static str,
        origin: Pos2,
        nested: bool,
    ) -> (
        Rect,
        Option<(&'static str, Pos2)>,
        Option<(&'static str, Pos2)>,
    ) {
        let solid=key.starts_with('%');
        let rows = if solid { solid_rows(key) }else{ entries(key) };
        let screen = ctx.screen_rect();
        let row_h = if key == "create" {
            let tools = rows.iter().filter(|row| row.0 != "-").count();
            let separators = (rows.len() - tools) as f32 * 11.;
            ((screen.bottom() - origin.y - 28. - separators) / tools as f32).clamp(24., 30.)
        } else if matches!(key,"%create"|"%modify"){27.5}else if solid {34.}else{36.};
        let width = match key {
            "%create"|"%modify"=>309., "%assemble"=>318.,"%construct"=>380.,"%inspect"=>382.,"%insert"=>341.,
            "constraints" => 354.,
            "analysis" => 395.,
            "create" => 324.,
            "modify" => 322.,
            _ => 298.,
        };
        let total: f32 = rows
            .iter()
            .map(|(k, _, _)| if *k == "-" { 11. } else { row_h })
            .sum();
        let h = (total + 14.).min((screen.height() - origin.y - 12.).max(if nested {
            282.
        } else {
            120.
        }));
        let dx = if nested && origin.x + width > screen.right() {
            origin.x - width - 306.
        } else {
            origin.x
        };
        let at = pos2(
            dx.clamp(3., screen.right() - width - 3.),
            origin.y.min(screen.bottom() - h - 6.).max(0.),
        );
        let mut selected = None;
        let mut over = None;
        let area = Area::new(Id::new(("sketch-menu", key, nested)))
            .order(Order::Foreground)
            .default_size(vec2(width, h))
            .fixed_pos(at)
            .movable(false)
            .fade_in(false)
            .constrain(false)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(ui.colors().panel)
                    .stroke(Stroke::new(1., ui.colors().pair(Color32::from_rgb(204, 218, 237), ui.colors().border)))
                    .corner_radius(10.)
                    .shadow(Shadow {
                        offset: [0, 5],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(30),
                    })
                    .inner_margin(6)
                    .show(ui, |ui| {
                        ui.set_width(width - 14.);
                        ui.set_height(h - 14.);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        ScrollArea::vertical()
                            .id_salt(key)
                            .max_height(h - 14.)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (id, g, t) in rows {
                                    let t = match id {
                                        "%contact_all" if self.doc.views.mechanism.all => "Отключить все контакты",
                                        "%contacts" if self.doc.views.mechanism.enabled => "Настроить группы контактов",
                                        _ => t,
                                    };
                                    if id == "-" {
                                        let (r, _) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), 11.),
                                            Sense::hover(),
                                        );
                                        ui.painter().hline(
                                            r.left() + 6. ..=r.right() - 6.,
                                            r.center().y,
                                            Stroke::new(1., ui.colors().line),
                                        );
                                        continue;
                                    }
                                    let sub = id.starts_with('>') || key == "all";
                                    let enabled = self.available(id) || key == "all";
                                    let (r, res) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), row_h),
                                        if enabled {
                                            Sense::click()
                                        } else {
                                            Sense::hover()
                                        },
                                    );
                                    let next = (id, pos2(r.right() + 5., r.top() - 6.));
                                    let open = self
                                        .sk_ui
                                        .sub
                                        .is_some_and(|(v, _)| v == id.trim_start_matches('>'));
                                    if enabled && (res.hovered() || open) {
                                        ui.painter().rect_filled(r, 5., ui.colors().active);
                                    }
                                    if res.hovered() {
                                        over = Some(next);
                                    }
                                    let pos = r.left_center() + vec2(20., 0.);
                                    if solid {
                                        solid_icon(ui, g, pos, if row_h < 30. { 17. } else { 20. });
                                    } else {
                                        let side = if nested && key.ends_with('.') { 27. } else { 24. };
                                        tool_icon(ui, id, g, centered(pos, side), enabled);
                                    }
                                    let color = if enabled { ui.colors().ink } else { OFF };
                                    left(
                                        ui,
                                        r.left_center() + vec2(43., 0.),
                                        t,
                                        if solid {if row_h<30.{13.5}else{14.5}}else if width < 310. { 13.5 } else { 15. },
                                        false,
                                        color,
                                    );
                                    if sub {
                                        glyph(
                                            ui,
                                            "ChevronRight",
                                            r.right_center() - vec2(18., 0.),
                                            14.,
                                            enabled,
                                        );
                                    }
                                    let hint = match t {
                                        "Показать цвета компонентов" => {
                                            "Shift+N"
                                        }
                                        "Показать группы граней сетки" => {
                                            "Shift+F"
                                        }
                                        _ if solid => solid_catalog::hint(id),
                                        _ => shortcut(id),
                                    };
                                    if !hint.is_empty() {
                                        let w = if hint.len() > 1 { 57. } else { 23. };
                                        let mark = Rect::from_center_size(
                                            r.right_center() - vec2(11. + w / 2., 0.),
                                            vec2(w, 22.),
                                        );
                                        outline(ui, mark, 4., ui.colors().wash, ui.colors().line);
                                        center(
                                            ui,
                                            mark.center(),
                                            hint,
                                            12.,
                                            true,
                                            if enabled { ui.colors().muted } else { OFF },
                                        );
                                    }
                                    if enabled {
                                        let res = if let Some(tip) = method_hint(id) {
                                            res.on_hover_text(tip)
                                        } else {
                                            res
                                        };
                                        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                            selected = Some(next);
                                        }
                                    } else {
                                        res.on_hover_text(if id.is_empty() {
                                            "Пока не реализовано в скетчере"
                                        } else {
                                            "Недоступно в текущем режиме"
                                        });
                                    }
                                }
                            });
                    });
            });
        (area.response.rect, selected, over)
    }
}
