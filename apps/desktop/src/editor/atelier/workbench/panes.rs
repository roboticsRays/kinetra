use super::*;
fn row(
    ui: &mut Ui,
    depth: usize,
    g: &str,
    name: &str,
    badge: &str,
    active: bool,
    branch: Option<bool>,
    eye: Option<bool>,
    h: f32,
) -> (bool, bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let small = r.width() < 229.;
    let main = Rect::from_min_max(
        r.min,
        r.max - vec2(if eye.is_some() { 28. } else { 0. }, 0.),
    );
    let res = ui
        .interact(main, ui.next_auto_id().with("row"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if active || res.hovered() {
        ui.painter()
            .rect_filled(r, 5., if active { ui.colors().active } else { ui.colors().wash });
    }
    let pos = r.left_center() + vec2(11. + depth as f32 * if small { 11. } else { 16. }, 0.);
    if let Some(closed) = branch {
        if closed {
            glyph(ui, "ChevronRight", pos, 13., true)
        } else {
            chev(ui, pos, false, ui.colors().muted)
        }
    }
    let ink = if active { ui.colors().accent } else { ui.colors().ink };
    let symbol = pos + vec2(if small { 14. } else { 23. }, 0.);
    glyph(ui, g, symbol, if small { 14. } else { 17. }, true);
    let mut end = main.right() - 3.;
    if !badge.is_empty() {
        let w = width(ui, badge, 11., false) + 10.;
        let tag = box_at(end - w, r.center().y - 10., w, 20.);
        ui.painter().rect_filled(
            tag,
            4.,
            if active {
                ui.colors().pair(Color32::from_rgb(218, 234, 255), ui.colors().active)
            } else {
                ui.colors().pair(Color32::from_rgb(239, 244, 251), ui.colors().wash)
            },
        );
        center(
            ui,
            tag.center(),
            badge,
            11.,
            active,
            if active { ui.colors().accent } else { ui.colors().muted },
        );
        end -= w + 3.;
    }
    let start = symbol + vec2(if small { 12. } else { 17. }, 0.);
    let font = if small { 11.75 } else { 14. };
    let mut title = name.to_owned();
    while !title.is_empty() && width(ui, &title, font, active || depth == 0) > end - start.x {
        title.pop();
    }
    if title != name {
        title.pop();
        title.push('…');
    }
    left(ui, start, &title, font, active || depth == 0, ink);
    let toggle = eye.is_some_and(|on| {
        image_button(
            ui,
            centered(r.right_center() - vec2(15., 0.), h.min(26.)),
            if on { "Eye" } else { "EyeOff" },
            "Видимость",
            false,
            true,
        )
        .clicked()
    });
    (res.on_hover_text(name).clicked(), toggle)
}
fn separator(ui: &mut Ui, r: Rect, y: f32) {
    ui.painter().hline(r.x_range(), y, Stroke::new(1., ui.colors().line));
}
impl Editor {
    pub(super) fn projects_pane(&mut self, ui: &mut Ui) {
        let size = ui.available_size();
        let (r, _) = ui.allocate_exact_size(vec2(size.x, 58.), Sense::hover());
        left(
            ui,
            r.left_center() + vec2(17., 0.),
            "Панель проектов",
            17.,
            true,
            ui.colors().ink,
        );
        if image_button(
            ui,
            centered(r.right_center() - vec2(27., 0.), 28.),
            "X",
            "Закрыть проекты",
            false,
            true,
        )
        .clicked()
        {
            self.sk_ui.projects = false;
        }
        if image_button(
            ui,
            centered(r.right_center() - vec2(62., 0.), 26.),
            "RefreshCw",
            "Обновить список",
            false,
            self.folder.is_some(),
        )
        .clicked()
        {
            if let Some(folder) = &mut self.folder
                && let Err(e) = folder.scan()
            {
                self.message = e.to_string();
            }
        }
        let editable = self.draft.is_none();
        Frame::new()
            .inner_margin(Margin::symmetric(16, 0))
            .show(ui, |ui| {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::hover());
                outline(ui, r, 7., ui.colors().wash, ui.colors().line);
                ui.painter().rect_filled(
                    Rect::from_min_max(
                        r.min + vec2(4., 4.),
                        r.right_bottom() - vec2(r.width() / 2., 4.),
                    ),
                    5.,
                    ui.colors().panel,
                );
                center(
                    ui,
                    r.center() - vec2(r.width() / 4., 0.),
                    "Данные",
                    13.,
                    true,
                    ui.colors().accent,
                );
                center(
                    ui,
                    r.center() + vec2(r.width() / 4., 0.),
                    "Участники",
                    13.,
                    false,
                    OFF,
                );
                ui.add_space(7.);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(editable, primary("Загрузить"))
                        .on_disabled_hover_text("Сначала завершите эскиз")
                        .clicked()
                    {
                        if self.folder.is_some() {
                            self.show_import()
                        } else {
                            self.open_form()
                        }
                    }
                    if ui
                        .add_enabled(
                            editable,
                            Button::new("Новая папка")
                                .fill(ui.colors().panel)
                                .min_size(vec2(110., 34.)),
                        )
                        .clicked()
                    {
                        self.new_form();
                    }
                    if image_button(
                        ui,
                        centered(ui.next_widget_position() + vec2(14., 0.), 27.),
                        "Settings",
                        "Настройки проекта",
                        false,
                        true,
                    )
                    .clicked()
                    {
                        self.sk_command("$params");
                    }
                });
                ui.add_space(7.);
                ui.separator();
                let folder = self.folder.as_ref();
                let label = folder
                    .and_then(|f| f.root.file_name())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or("Недавние проекты".into());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(22., 30.), Sense::hover());
                    glyph(ui, "House", r.center(), 15., true);
                    ui.label(&label);
                });
                let items = folder
                    .map(|f| f.names.clone())
                    .unwrap_or_else(|| self.shell.recent.clone());
                ScrollArea::vertical()
                    .id_salt("project-cards")
                    .show(ui, |ui| {
                        for name in items {
                            let (r, res) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 90.),
                                if editable {
                                    Sense::click()
                                } else {
                                    Sense::hover()
                                },
                            );
                            outline(ui, r, 7., if res.hovered() { ui.colors().wash } else { ui.colors().panel }, ui.colors().line);
                            let square = centered(r.left_center() + vec2(47., 0.), 68.);
                            ui.painter().rect_filled(square, 7., ui.colors().wash);
                            glyph(
                                ui,
                                if name.starts_with("Сборка") {
                                    "Boxes"
                                } else {
                                    "Box"
                                },
                                square.center(),
                                37.,
                                true,
                            );
                            let title = stem(&name);
                            let text: String = title
                                .chars()
                                .take(((r.width() - 110.) / 8.).max(4.) as usize)
                                .collect();
                            left(
                                ui,
                                r.left_center() + vec2(92., -10.),
                                &text,
                                14.,
                                true,
                                if editable { ui.colors().ink } else { ui.colors().muted },
                            );
                            let kind = if self.path.ends_with(&name) {
                                "Активный документ"
                            } else {
                                "Открыть файл"
                            };
                            left(
                                ui,
                                r.left_center() + vec2(92., 12.),
                                kind,
                                11.,
                                false,
                                ui.colors().muted,
                            );
                            chev(ui, r.right_center() - vec2(19., 0.), false, ui.colors().muted);
                            if res.on_hover_text(&name).clicked() {
                                if self.folder.is_some() {
                                    if let Err(e) = self.switch_tab(&name) {
                                        self.message = e.to_string();
                                    }
                                } else {
                                    self.request_switch(name.clone(), name);
                                }
                            }
                        }
                    });
            });
    }
    pub(super) fn option(&mut self, id: &str, value: bool) {
        if let Some(d) = &mut self.draft
            && let (Some(a), Some(b)) = (&mut d.studio, &mut d.spec.book)
        {
            if id == "show_constraints" {
                a.show = value;
            }
            if id == "show_dimensions" {
                a.show_dims = value;
            }
            a.one(b, "options", json!({(id):value}));
        }
    }
    pub(super) fn design_tree(&mut self, ui: &mut Ui, m: Metrics) {
        let r = ui.available_rect_before_wrap();
        let head = if m.small { 74. } else { 111. };
        let footer = if m.small { 29. } else { 49. };
        let margin = if m.small { 9. } else { 17. };
        let at = r.min + vec2(margin, if m.small { 18. } else { 30. });
        left(
            ui,
            at,
            "Дерево модели",
            if m.small { 15. } else { 17. },
            true,
            ui.colors().ink,
        );
        if image_button(
            ui,
            centered(pos2(r.right() - 27., at.y), 28.),
            "PanelLeft",
            "Свернуть дерево",
            false,
            true,
        )
        .clicked()
        {
            self.shell.hide_left = true;
        }
        let search = box_at(
            r.left() + margin,
            r.top() + head - if m.small { 40. } else { 53. },
            r.width() - margin * 2. - 44.,
            if m.small { 31. } else { 36. },
        );
        outline(ui, search, 6., ui.colors().input, ui.colors().line);
        glyph(
            ui,
            "Search",
            search.left_center() + vec2(if m.small { 13. } else { 18. }, 0.),
            17.,
            true,
        );
        ui.put(
            Rect::from_min_max(
                search.min + vec2(if m.small { 26. } else { 32. }, 2.),
                search.max - vec2(4., 2.),
            ),
            TextEdit::singleline(&mut self.sk_ui.query)
                .frame(false)
                .vertical_align(Align::Center)
                .hint_text("Поиск по дереву")
                .desired_width(f32::INFINITY)
                .font(font(ui, if m.small { 12. } else { 14. }, false)),
        );
        let f = search.translate(vec2(search.width() + 8., 0.));
        let f = Rect::from_min_size(f.min, vec2(36., search.height()));
        outline(
            ui,
            f,
            6.,
            if self.sk_ui.filter { ui.colors().active } else { ui.colors().panel },
            ui.colors().line,
        );
        glyph(ui, "ListFilter", f.center(), 18., true);
        if hit(ui, f, "filter", true)
            .on_hover_text("Только элементы эскиза")
            .clicked()
        {
            self.sk_ui.filter ^= true;
        }
        separator(ui, r, r.top() + head);
        separator(ui, r, r.bottom() - footer);
        let at = pos2(r.left() + 27., r.bottom() - footer / 2.);
        glyph(ui, "Comment", at, 17., false);
        left(ui, at + vec2(18., 0.), "Комментарии", 14., true, OFF);
        image_button(
            ui,
            centered(pos2(r.right() - 27., at.y), 26.),
            "Plus",
            "Комментарии пока недоступны",
            false,
            false,
        );
        let rect = Rect::from_min_max(r.min + vec2(9., head), r.max - vec2(9., footer));
        let mut list = ui.new_child(UiBuilder::new().max_rect(rect));
        list.shrink_clip_rect(rect);
        list.spacing_mut().item_spacing = Vec2::ZERO;
        ScrollArea::vertical()
            .id_salt("sketch-nodes")
            .auto_shrink([false, false])
            .show(&mut list, |ui| {
                let h = ((rect.height() - if m.small { 4. } else { 13. }) / 16.).clamp(20., 38.);
                ui.add_space(if m.small { 3. } else { 11. });
                let query = self.sk_ui.query.trim().to_lowercase();
                let visible = |name: &str| query.is_empty() || name.to_lowercase().contains(&query);
                let name = self.active_name();
                let (click, eye) = row(
                    ui,
                    0,
                    "FolderOpen",
                    &name,
                    "",
                    false,
                    Some(self.sk_ui.hidden[0]),
                    Some(!self.sk_ui.hide_sketch),
                    h,
                );
                if click {
                    self.sk_ui.hidden[0] ^= true;
                }
                if eye {
                    self.sk_ui.hide_sketch ^= true;
                    self.sk_ui.hide_axes = self.sk_ui.hide_sketch;
                }
                if self.sk_ui.hidden[0] && query.is_empty() {
                    return;
                }
                if self.picking_plane && !self.sk_ui.filter {
                    let planes: Vec<_> = self.doc.datum_planes()
                        .filter(|(name, _)| visible(name))
                        .map(|(name, _)| name.to_owned())
                        .collect();
                    if !planes.is_empty() {
                        if row(ui, 1, "FolderClosed", "Плоскости", "", false,
                            Some(self.sk_ui.hidden[5]), None, h).0 {
                            self.sk_ui.hidden[5] ^= true;
                        }
                        if !self.sk_ui.hidden[5] || !query.is_empty() {
                            for name in planes {
                                if row(ui, 2, "Plane", &name, "", false, None, None, h).0 {
                                    self.start_plane_sketch(&name);
                                    return;
                                }
                            }
                        }
                    }
                }
                for (i, (g, t)) in [
                    ("File", "Параметры документа"),
                    ("Orbit", "Именованные виды"),
                    ("Axis", "Начало координат"),
                    ("FolderClosed", "Эскизы"),
                ]
                .into_iter()
                .enumerate()
                {
                    if self.sk_ui.filter && i != 3 {
                        continue;
                    }
                    if i == 3 && self.draft.is_none() && self.doc.sketches.is_empty() {
                        continue;
                    }
                    let (click, eye) = row(
                        ui,
                        1,
                        g,
                        t,
                        "",
                        false,
                        Some(self.sk_ui.hidden[i + 1]),
                        match i {
                            2 => Some(!self.sk_ui.hide_axes),
                            3 => Some(!self.sk_ui.hide_sketch),
                            _ => None,
                        },
                        h,
                    );
                    if click {
                        self.sk_ui.hidden[i + 1] ^= true;
                    }
                    if eye {
                        if i == 2 {
                            self.sk_ui.hide_axes ^= true;
                        } else {
                            self.sk_ui.hide_sketch ^= true;
                        }
                    }
                    if self.sk_ui.hidden[i + 1] && query.is_empty() {
                        continue;
                    }
                    match i {
                        0 => {
                            for (g, t, b) in
                                [("Rule", "Единицы", "мм, г"), ("Box", "Модель детали", "")]
                            {
                                if visible(t) && row(ui, 2, g, t, b, false, None, None, h).0 {
                                    if g == "Box" && self.draft.is_some() {
                                        self.reveal("objects");
                                    } else {
                                        self.sk_command("$params");
                                    }
                                }
                            }
                        }
                        1 => {
                            for (g, t) in [("Plane", "Спереди"), ("Orbit", "Изометрия")]
                            {
                                if visible(t) && row(ui, 2, g, t, "", false, None, None, h).0 {
                                    self.named_view(t);
                                }
                            }
                        }
                        2 => {
                            for (k, t) in ["XY · Сверху", "XZ · Спереди", "YZ · Справа"]
                                .into_iter()
                                .enumerate()
                            {
                                if !visible(t) {
                                    continue;
                                }
                                let (click, eye) = row(
                                    ui,
                                    2,
                                    "Plane",
                                    t,
                                    "",
                                    self.picking_plane && self.plane == k,
                                    None,
                                    Some(!self.sk_ui.hide_plane[k] && !self.sk_ui.hide_axes),
                                    h,
                                );
                                if eye {
                                    self.sk_ui.hide_axes = false;
                                    self.sk_ui.hide_plane[k] ^= true;
                                }
                                if click {
                                    if self.picking_plane {
                                        self.select_plane(k);
                                    } else {
                                        self.named_view(["Сверху", "Спереди", "Справа"][k]);
                                    }
                                }
                            }
                        }
                        _ => {
                            let saved = self.draft.as_ref().and_then(|d| d.saved);
                            let count = self.doc.sketches.len();
                            for k in 0..count + usize::from(self.draft.is_some() && saved.is_none())
                            {
                                let on = self.draft.is_some() && saved.unwrap_or(count) == k;
                                let title = format!("Эскиз {}", k + 1);
                                if !visible(&title) {
                                    continue;
                                }
                                let support = if on {
                                    self.draft.as_ref().unwrap().support_label()
                                } else if self.doc.views.supports.contains_key(&self.doc.sketches[k].model_id) {
                                    "Опора"
                                } else if self.doc.sketches[k].mount.is_some() {
                                    "Грань"
                                } else {
                                    PLANES[self.doc.sketches[k].plane]
                                };
                                let id = self.doc.sketches.get(k).map(|p| p.model_id).unwrap_or(0);
                                let shown = if on {
                                    !self.sk_ui.hide_sketch
                                } else {
                                    self.draft.as_ref().and_then(|d| d.sketch_visibility.get(&id))
                                        .copied().unwrap_or_else(|| self.sketch_overlay.visible(&self.doc, id))
                                };
                                let (click, eye) = row(
                                    ui,
                                    2,
                                    "PenTool",
                                    &title,
                                    support,
                                    on,
                                    None,
                                    Some(shown),
                                    h,
                                );
                                if on {
                                    if click {
                                        self.reveal("");
                                        self.sk_ui.hide_sketch = false;
                                    }
                                    if eye {
                                        self.sk_ui.hide_sketch ^= true;
                                    }
                                } else if eye || click {
                                    if let Some(d) = &mut self.draft {
                                        d.sketch_visibility.insert(id, !shown);
                                    } else {
                                        self.sketch_overlay.show(id, !shown);
                                    }
                                    self.texture = None;
                                }
                            }
                            if let Some(a) = self.pen() {
                                let children = [
                                    (
                                        "Layers",
                                        "Контуры",
                                        "show_profile",
                                        a.scene.profiles.len(),
                                        !a.scene.view.hide_profile,
                                    ),
                                    (
                                        "Dim",
                                        "Размеры",
                                        "show_dimensions",
                                        a.scene.dimension_ids.len(),
                                        a.show_dims && !a.scene.view.hide_dimensions,
                                    ),
                                    (
                                        "Link2",
                                        "Зависимости",
                                        "show_constraints",
                                        0,
                                        a.show && !a.scene.view.hide_constraints,
                                    ),
                                ];
                                for (g, t, key, n, shown) in children {
                                    if !visible(t) {
                                        continue;
                                    }
                                    let (click, eye) = row(
                                        ui,
                                        2,
                                        g,
                                        t,
                                        &if n == 0 { String::new() } else { n.to_string() },
                                        false,
                                        None,
                                        Some(shown),
                                        h,
                                    );
                                    if eye {
                                        self.option(key, !shown);
                                    }
                                    if click {
                                        match key {
                                            "show_profile" => self.sk_command("@region"),
                                            "show_dimensions" => self.reveal("dims"),
                                            _ => self.reveal("relations"),
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !self.doc.parts.is_empty() {
                    for i in 0..self.doc.parts.len() {
                        let name = self.doc.name(i);
                        if visible(&name) {
                            let toggle =
                                self.draft.is_none().then(|| !self.doc.hidden.contains(&i));
                            let (click, eye) = row(
                                ui,
                                1,
                                "Box",
                                &name,
                                "",
                                self.doc.selected == Some(i),
                                None,
                                toggle,
                                h,
                            );
                            if eye {
                                self.toggle_visibility(i);
                            } else if click && toggle == Some(true) {
                                self.doc.selected = Some(i);
                                self.texture = None;
                            }
                        }
                    }
                }
            });
    }
}
