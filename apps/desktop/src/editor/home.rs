use super::*;
use std::path::Path;
use workspace::*;

const SAMPLES: [(&str, &str, &str); 14] = [
    ("Опора вала", "support", "Многотельная модель"),
    ("Узел установочный", "mated", "Сборка"),
    ("Фланец привода", "flange", "Многотельная модель"),
    ("Параметрический эскиз", "sketcher", "Планка с пазом"),
    ("Разрез и посадка", "fit", "ЕСКД"),
    ("Эскиз XYZ", "sketch-3d", "Пространственная кривая"),
    ("Сектор", "sketch-sector", "Рациональный сплайн"),
    ("Сечение и допуски", "section", "ЕСКД"),
    ("Спецификация", "spec", "ЕСКД"),
    ("Проверка коллизии", "interference", "Сборка"),
    ("Узел с ограничениями", "assembly", "Сборка"),
    ("Массив и скругления", "pattern", "Деталь"),
    ("Выступ и сквозной вырез", "face-demo", "Деталь"),
    ("Пример с 3 телами", "studio", "Модель"),
];
pub(super) fn sample_path(file: &str) -> String {
    let next = std::env::current_exe()
        .unwrap_or_default()
        .with_file_name(file);
    if next.is_file() {
        return next.display().to_string();
    }
    #[cfg(target_os = "linux")]
    if let Some(prefix) = next.parent().and_then(Path::parent) {
        let installed = prefix.join("share/kinetra/examples").join(file);
        if installed.is_file() {
            return installed.display().to_string();
        }
    }
    let local = Path::new("examples").join(file);
    if local.is_file() {
        return local.display().to_string();
    }
    #[cfg(test)]
    return Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(file)
        .display()
        .to_string();
    #[cfg(not(test))]
    next.display().to_string()
}
impl Editor {
    fn example(&mut self, i: usize) {
        let (name, id, _) = SAMPLES[i];
        self.request_switch(
            sample_path(&format!("{id}.sldrcad")),
            format!("{name}.sldrcad"),
        );
    }
    fn preview(&mut self, ui: &Ui, i: usize, r: Rect) {
        let texture = match i {
            0 => Some(asset(
                ui.ctx(),
                "support",
                include_bytes!("../../../../assets/ui/support.png"),
            )),
            2 => Some(asset(
                ui.ctx(),
                "flange",
                include_bytes!("../../../../assets/ui/flange.png"),
            )),
            _ => {
                if self.shell.previews.is_empty() {
                    let preview = File::load(&sample_path("mated.sldrcad")).ok().map(|doc| {
                        let parts = doc
                            .parts
                            .iter()
                            .enumerate()
                            .map(|(i, p)| (&p.mesh, i != 0))
                            .collect::<Vec<_>>();
                        let image = view::scene(
                            &parts,
                            Camera {
                                zoom: 1.28,
                                ..Default::default()
                            },
                            [640, 476],
                            None,
                        )
                        .0;
                        ui.ctx()
                            .load_texture("assembly", image, TextureOptions::LINEAR)
                    });
                    self.shell.previews.push(preview)
                }
                self.shell.previews[0].clone()
            }
        };
        if let Some(t) = texture {
            let size = t.size_vec2();
            let scale = (r.width() / size.x).min(r.height() / size.y);
            ui.painter().image(
                t.id(),
                Rect::from_center_size(r.center(), size * scale),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                WHITE,
            );
        } else {
            icon(
                ui,
                "Boxes",
                Rect::from_center_size(r.center(), Vec2::splat(72.)),
            )
        }
    }
    fn quick(&mut self, ui: &mut Ui) {
        let gap = ui.spacing().item_spacing.x;
        let width = (ui.available_width() - 3. * gap) / 4.;
        ui.horizontal(|ui| {
            for (m, name, sub, img) in [
                (
                    WorkspaceMode::Sketch,
                    "Скетчер",
                    "Эскиз и ограничения",
                    "Sketch",
                ),
                (WorkspaceMode::Model, "3D-вид", "Модель детали", "Part"),
                (WorkspaceMode::Drawing, "ЕСКД", "Чертёж и размеры", "Sheet"),
                (
                    WorkspaceMode::Code,
                    "Программирование",
                    "Скетч Arduino",
                    "Chip",
                ),
            ] {
                let (r, res) = ui.allocate_exact_size(
                    vec2(width, if width < 200. { 70. } else { 84. }),
                    Sense::click(),
                );
                box_fill(ui, r, if res.hovered() { ui.colors().active } else { ui.colors().panel });
                let compact = width < 208.;
                let size = if compact { 31. } else { 43. };
                icon(
                    ui,
                    img,
                    Rect::from_center_size(
                        r.left_center() + vec2(size * 0.5 + 12., 0.),
                        Vec2::splat(size),
                    ),
                );
                let x = r.left() + size + if compact { 17. } else { 24. };
                let f = if compact { 12. } else { 15. };
                label(
                    ui,
                    pos2(x, r.center().y - 10.),
                    Align2::LEFT_CENTER,
                    name,
                    f,
                    ui.colors().ink,
                );
                label(
                    ui,
                    pos2(x, r.center().y + 11.),
                    Align2::LEFT_CENTER,
                    sub,
                    if compact { 10.5 } else { 12.5 },
                    ui.colors().muted,
                );
                if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.navigate(m)
                }
            }
        });
    }
    fn cards(&mut self, ui: &mut Ui, h: f32) {
        let width = (ui.available_width() - ui.spacing().item_spacing.x * 2.) / 3.;
        ui.horizontal(|ui| {
            for (i, (name, _, sub)) in SAMPLES.iter().take(3).enumerate() {
                let (r, response) = ui.allocate_exact_size(vec2(width, h), Sense::click());
                let pic = Rect::from_min_max(r.min + vec2(1., 1.), r.max - vec2(1., 63.));
                box_fill(ui, r, ui.colors().panel);
                ui.painter().rect_filled(
                    pic,
                    7.,
                    if response.hovered() {
                        ui.colors().active
                    } else {
                        ui.colors().pair(Color32::from_rgb(240, 245, 252), ui.colors().wash)
                    },
                );
                self.preview(ui, i, pic);
                label(
                    ui,
                    r.left_bottom() + vec2(16., -41.),
                    Align2::LEFT_CENTER,
                    name,
                    16.,
                    ui.colors().ink,
                );
                label(
                    ui,
                    r.left_bottom() + vec2(16., -19.),
                    Align2::LEFT_CENTER,
                    sub,
                    12.5,
                    ui.colors().muted,
                );
                icon(
                    ui,
                    "ArrowUpRight",
                    Rect::from_center_size(r.right_bottom() - vec2(22., 32.), Vec2::splat(18.)),
                );
                if response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Открыть копию примера")
                    .clicked()
                {
                    self.example(i)
                }
            }
        });
    }
    pub(super) fn home(&mut self, ctx: &Context) {
        let compact = ctx.screen_rect().width() < 1200.;
        SidePanel::left("home_nav")
            .exact_width(if compact { 192. } else { 233. })
            .resizable(false)
            .frame(panel_frame(ctx, 13))
            .show(ctx, |ui| {
                if brand(ui) {
                    self.shell.home_page = 0
                }
                self.workspace_selector(ui, if ctx.screen_rect().height() < 680. { 56. } else { 72. });
                for (i, (g, t)) in [
                    ("House", "Обзор"),
                    ("FolderClosed", "Мои проекты"),
                    ("LayoutTemplate", "Примеры"),
                ]
                .iter()
                .enumerate()
                {
                    if nav_row(ui, g, t, self.shell.home_page == i, 42.).clicked() {
                        self.shell.home_page = i;
                        self.shell.search.clear()
                    }
                }
                ui.add_space(14.);
                ui.separator();
                ui.add_space(8.);
                heading(ui, "БЫСТРЫЙ ДОСТУП");
                for (m, g, t) in &MODES[1..] {
                    if nav_row(ui, g, t, false, 34.).clicked() {
                        self.navigate(*m)
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.small(concat!("Кинетра   •   ", env!("CARGO_PKG_VERSION")));
                    ui.separator();
                    if nav_row(ui, "CircleHelp", "Справка", false, 36.).clicked() {
                        self.shell.about = true
                    }
                    if nav_row(ui, "Box", "Пластина", false, 36.).clicked() {
                        self.navigate(WorkspaceMode::Model);
                        self.legacy = true
                    }
                });
            });
        TopBottomPanel::top("home_search")
            .frame(panel_frame(ctx, 14))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(6.);
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(20.), Sense::hover());
                    icon(ui, "Search", r);
                    let input = ui.add(
                        TextEdit::singleline(&mut self.shell.search)
                            .desired_width((ui.available_width() * 0.5).min(580.))
                            .hint_text("Поиск по проектам и примерам")
                            .margin(Margin::symmetric(10, 8)),
                    );
                    if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::K)) {
                        input.request_focus()
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if small_icon(ui, "CircleHelp", "Справка").clicked() {
                            self.shell.about = true
                        }
                        self.theme_button(ui);
                        ui.separator();
                        ui.label("Локальные проекты");
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
                        icon(ui, "HardDrive", r);
                    });
                });
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(ctx.colors().base)
                    .inner_margin(if compact { 16 } else { 26 }),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let page = self.shell.home_page;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(["Главное меню", "Мои проекты", "Примеры"][page])
                                    .size(if compact { 23. } else { 28. })
                                    .strong(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add_sized([149., 38.], primary("+   Создать проект"))
                                    .clicked()
                                {
                                    self.new_form()
                                }
                                if ui
                                    .add_sized(
                                        [136., 38.],
                                        Button::new(RichText::new("Открыть проект").color(ui.colors().accent))
                                            .fill(ui.colors().panel),
                                    )
                                    .clicked()
                                {
                                    self.open_form()
                                }
                            });
                        });
                        if !self.message.is_empty() {
                            ui.colored_label(ui.colors().accent, &self.message);
                        }
                        ui.spacing_mut().item_spacing = vec2(if compact { 8. } else { 16. }, 9.);
                        let q = self.shell.search.trim().to_lowercase();
                        if page == 0 && q.is_empty() {
                            ui.add_space(10.);
                            self.quick(ui);
                            ui.add_space(10.);
                            ui.horizontal(|ui| {
                                title(ui, "Примеры проектов");
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.link("Все примеры").clicked() {
                                        self.shell.home_page = 2
                                    }
                                });
                            });
                            self.cards(ui, (ctx.screen_rect().height() * 0.31).clamp(182., 300.));
                        }
                        ui.add_space(8.);
                        title(
                            ui,
                            if !q.is_empty() {
                                "Результаты поиска"
                            } else if page == 1 {
                                "Открытые в этом сеансе"
                            } else if page == 2 {
                                "Учебные файлы"
                            } else {
                                "Файлы проекта"
                            },
                        );
                        Frame::new()
                            .fill(ui.colors().panel)
                            .stroke(Stroke::new(1., ui.colors().line))
                            .corner_radius(8.)
                            .inner_margin(10)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 2.;
                                let mut found = false;
                                if page != 2 {
                                    if self.project_location().to_lowercase().contains(&q) {
                                        found = true;
                                        let text = format!(
                                            "{}    ·    Текущий проект{}",
                                            self.project_location(),
                                            if self.has_pending_changes() {
                                                "    *"
                                            } else {
                                                ""
                                            }
                                        );
                                        if nav_row(ui, "FolderOpen", &text, false, 39.).clicked() {
                                            self.navigate(WorkspaceMode::Model)
                                        }
                                    }
                                    for p in self.shell.recent.clone() {
                                        if p != self.project_location()
                                            && p.to_lowercase().contains(&q)
                                        {
                                            found = true;
                                            if nav_row(ui, "File", &p, false, 39.).clicked() {
                                                self.request_switch(p.clone(), p)
                                            }
                                        }
                                    }
                                }
                                if page != 1 {
                                    for (i, (name, id, sub)) in SAMPLES.iter().enumerate() {
                                        if page == 0 && q.is_empty() && !(3..6).contains(&i) {
                                            continue;
                                        }
                                        let t = format!(
                                            "{name}      ·      {sub}      ·      {id}.sldrcad"
                                        );
                                        if !t.to_lowercase().contains(&q) {
                                            continue;
                                        }
                                        found = true;
                                        if nav_row(
                                            ui,
                                            if *sub == "ЕСКД" {
                                                "DraftingCompass"
                                            } else {
                                                "Box"
                                            },
                                            &t,
                                            false,
                                            39.,
                                        )
                                        .clicked()
                                        {
                                            self.example(i)
                                        }
                                    }
                                }
                                if !found {
                                    ui.label("Файлы не найдены");
                                }
                            });
                    });
            });
    }
}
