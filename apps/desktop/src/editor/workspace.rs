//! Native workspace chrome shared by the CAD, drawing and source editors.
use super::*;
use std::path::Path;
mod assembly_guide;
mod guide;
mod parameter_guide;
mod team_guide;

#[cfg(test)]
pub(super) const LINE: Color32 = Color32::from_rgb(218, 228, 241);
pub(super) const WASH: Color32 = Color32::from_rgb(246, 249, 253);
pub(super) const GREEN: Color32 = Color32::from_rgb(15, 132, 100);
pub(super) const WHITE: Color32 = Color32::WHITE;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) enum WorkspaceMode {
    Home,
    Sketch,
    #[default]
    Model,
    Code,
    Sim,
    Drawing,
}
use WorkspaceMode::*;
pub(super) const MODES: [(WorkspaceMode, &str, &str); 6] = [
    (Home, "House", "Главное меню"),
    (Sketch, "PenTool", "Скетчер"),
    (Model, "Box", "3D-вид"),
    (Code, "CodeXml", "Программирование"),
    (Sim, "Orbit", "Симуляция"),
    (Drawing, "DraftingCompass", "ЕСКД"),
];

#[derive(Default)]
pub(super) struct Workspace {
    pub mode: WorkspaceMode,
    pub next_theme: Option<Theme>,
    pub target: Option<WorkspaceMode>,
    pub save_path: Option<String>,
    #[cfg(windows)]
    pub save_picker: native_files::Picker,
    pub search: String,
    pub tree_filter: String,
    pub home_page: usize,
    pub recent: Vec<String>,
    pub previews: Vec<Option<TextureHandle>>,
    pub hide_left: bool,
    pub hide_right: bool,
    pub about: bool,
    pub guide: guide::Guide,
    pub updates: updates::Updates,
}

pub(crate) fn theme(ctx: &Context) {
    atelier::workbench::install_fonts(ctx);
    appearance::install(ctx);
    ctx.all_styles_mut(|s| {
        s.spacing.window_margin = Margin::same(12);
        s.text_styles
            .insert(TextStyle::Heading, FontId::proportional(17.));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(12.));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(14.));
        s.spacing.button_padding = vec2(8., 5.);
        s.spacing.interact_size.y = 26.;
        s.spacing.item_spacing = vec2(6., 6.);
        s.spacing.indent = 14.;
    });
}
pub(super) fn asset(ctx: &Context, key: &'static str, src: &[u8]) -> TextureHandle {
    // Only the logo and UI atlases get night variants. Part and board textures stay intact.
    let dark = matches!(key, "icons" | "kinetra" | "solid-icons" | "sketch-icons") && ctx.colors().dark;
    let id = Id::new(("ui_asset", key, dark));
    if let Some(t) = ctx.data(|m| m.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let mut png = image::load_from_memory(src)
        .expect("embedded PNG")
        .to_rgba8();
    if dark {
        appearance::adapt_icons(&mut png, key == "kinetra");
    }
    let t = ctx.load_texture(
        key,
        ColorImage::from_rgba_unmultiplied(
            [png.width() as usize, png.height() as usize],
            png.as_raw(),
        ),
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|m| m.insert_temp(id, t.clone()));
    t
}
pub(super) fn icon(ui: &Ui, name: &str, r: Rect) {
    icon_tint(ui,name,r,WHITE)
}
pub(super) fn icon_tint(ui:&Ui,name:&str,r:Rect,tint:Color32){
    if name == "Vert" {
        let a = r.center_top() + vec2(0., 3.);
        let b = r.center_bottom() - vec2(0., 3.);
        ui.painter().line_segment([a, b], Stroke::new(2., ui.colors().accent));
        for pt in [a, b] {
            ui.painter().circle_filled(pt, 3., ui.colors().accent);
        }
        return;
    }
    const INDEX: &str = include_str!("../../../../assets/ui/icons.txt");
    let Some(i) = INDEX.lines().position(|k| k == name) else {
        debug_assert!(false, "Unknown icon: {name}");
        return;
    };
    let t = asset(
        ui.ctx(),
        "icons",
        include_bytes!("../../../../assets/ui/icons.png"),
    );
    let step = vec2(80. / t.size_vec2().x, 80. / t.size_vec2().y);
    let uv = Rect::from_min_size(
        pos2((i % 10) as f32 * step.x, (i / 10) as f32 * step.y),
        step,
    );
    ui.painter().image(t.id(), r, uv, tint);
}
pub(super) fn label(ui: &Ui, p: Pos2, a: Align2, t: &str, size: f32, color: Color32) {
    ui.painter()
        .text(p, a, t, FontId::proportional(size), color);
}
pub(super) fn box_fill(ui: &Ui, r: Rect, fill: Color32) {
    ui.painter()
        .rect(r, 7., fill, Stroke::new(1., ui.colors().line), StrokeKind::Inside);
}
pub(super) fn panel_frame(ctx: &Context, m: i8) -> Frame {
    Frame::new().fill(ctx.colors().panel).inner_margin(m)
}
pub(super) fn title(ui: &mut Ui, name: &str) {
    ui.label(RichText::new(name).color(ui.colors().ink).size(17.).strong());
    ui.add_space(3.);
}
pub(super) fn primary(t: &str) -> Button<'static> {
    Button::new(RichText::new(t.to_owned()).color(WHITE).strong())
        .fill(BLUE)
        .stroke(Stroke::NONE)
        .min_size(vec2(0., 32.))
}
pub(super) fn small_icon(ui: &mut Ui, name: &str, tip: &str) -> Response {
    let (r, res) = ui.allocate_exact_size(vec2(30., 30.), Sense::click());
    if res.hovered() {
        ui.painter().rect_filled(r, 5., ui.colors().active);
    }
    icon(ui, name, r.shrink(6.));
    res.on_hover_text(tip)
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub(super) fn tool(ui: &mut Ui, name: &str, t: &str, on: bool) -> Response {
    ribbon_tool(ui, name, t, on, None)
}
pub(super) fn sketch_tool(ui: &mut Ui, id: &str, name: &str, t: &str, on: bool) -> Response {
    ribbon_tool(ui, name, t, on, Some(id))
}
fn ribbon_tool(ui: &mut Ui, name: &str, t: &str, on: bool, sketch_id: Option<&str>) -> Response {
    let sketch = sketch_id.is_some();
    let width = ui.ctx().screen_rect().width();
    let compact = if sketch {
        width < 1280.
    } else {
        width < 1550. || ui.stack().iter().any(|parent| parent.tags().contains("compact-assembly"))
    };
    let font = if compact { 11. } else { 12.5 };
    let short = if compact {
        match t {
            "Прямоугольник" => "Прямоуг.",
            "Окружность" => "Окруж.",
            "Скругление" | "Скруглить" => "Скругл.",
            "Изменить" => "Правка",
            "Отразить тело" => "Отразить",
            "Обновить деталь" => "Обновить",
            "Вставить деталь" => "Вставить",
            "Параллель." => "Паралл.",
            "Совпадение" => "Совпад.",
            "Горизонт." => "Гориз.",
            "Равенство" => "Равно",
            "Компоненты" => "Состав",
            "Вырезать" => "Вырез",
            "Обрезать" => "Обрез.",
            "По кругу" => "Круг",
            "Отступ" => "Отступ",
            "Зеркало" => "Зерк.",
            _ => t,
        }
    } else {
        t
    };
    let galley = ui.painter().layout_no_wrap(
        short.into(),
        FontId::proportional(font),
        if on { ui.colors().accent } else { ui.colors().ink },
    );
    let w = if compact && sketch {
        (galley.size().x + 5.).max(((width - 85.) / 18.).min(58.))
    } else if compact {
        (galley.size().x + 5.).max(((width - 98.) / 23.).clamp(39., 62.))
    } else {
        (galley.size().x + 13.).max((width / 23.).clamp(56., 84.))
    };
    let (r, res) = ui.allocate_exact_size(vec2(w, 57.), Sense::click());
    if on || res.hovered() {
        ui.painter()
            .rect_filled(r, 6., if on { ui.colors().active } else { ui.colors().wash });
        if on && name == "Ext" {
            ui.painter().rect_stroke(
                r,
                6.,
                Stroke::new(1., Color32::from_rgb(146, 191, 255)),
                StrokeKind::Inside,
            );
        }
    }
    let icon_rect = Rect::from_center_size(r.center_top() + vec2(0., 18.), Vec2::splat(26.));
    if let Some(id) = sketch_id {
        super::atelier::workbench::tool_icon(ui, id, name, icon_rect, true);
    } else {
        icon(ui, name, icon_rect);
    }
    ui.painter().galley(
        r.center_top() + vec2(-galley.size().x / 2., 35.),
        galley,
        ui.colors().ink,
    );
    let res = if compact { res.on_hover_text(t) } else { res };
    res.on_hover_cursor(CursorIcon::PointingHand)
}
pub(super) fn bank(ui: &mut Ui, caption: &str, add: impl FnOnce(&mut Ui)) {
    let area = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(2., 0.);
            ui.vertical(|ui| {
                let r = ui.horizontal(add).response.rect;
                let caption_width = ui.painter().layout_no_wrap(caption.to_owned(),FontId::proportional(10.5), ui.colors().muted).size().x;
                let (bottom, _) = ui.allocate_exact_size(vec2(r.width().max(caption_width), 19.), Sense::hover());
                label(
                    ui,
                    bottom.center(),
                    Align2::CENTER_CENTER,
                    caption,
                    10.5,
                    ui.colors().muted,
                );
            });
        })
        .response
        .rect;
    ui.painter()
        .vline(area.right() + 3., area.y_range(), Stroke::new(1., ui.colors().line));
}
pub(super) fn draw_brand(ui: &Ui, area: Rect) {
    let logo = asset(
        ui.ctx(),
        "kinetra",
        include_bytes!("../../../../assets/ui/kinetra-logo.png"),
    );
    let size = logo.size_vec2();
    let scale = (area.width() / size.x).min(area.height() / size.y);
    ui.painter().image(
        logo.id(),
        Rect::from_center_size(area.center(), size * scale),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        WHITE,
    );
}
pub(super) fn brand(ui: &mut Ui) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(164., 43.), Sense::click());
    draw_brand(ui, r);
    res.on_hover_text("Главное меню")
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}
pub(super) fn nav_row(ui: &mut Ui, glyph: &str, t: &str, on: bool, h: f32) -> Response {
    navigation_label(ui, glyph, t, on, h, false)
}

pub(super) fn body_row(ui: &mut Ui, glyph: &str, t: &str, on: bool) -> Response {
    navigation_label(ui, glyph, t, on, 30., true)
}

fn navigation_label(ui: &mut Ui, glyph: &str, t: &str, on: bool, h: f32, wrap: bool) -> Response {
    let width = ui.available_width();
    let mut job = eframe::egui::text::LayoutJob::simple(
        t.to_owned(),
        FontId::proportional(14.),
        if on { ui.colors().accent } else { ui.colors().ink },
        (width - 39.).max(1.),
    );
    job.wrap.max_rows = if wrap { 2 } else { 1 };
    let text = ui.painter().layout_job(job);
    let clipped = text.elided;
    let height = if wrap { h.max(text.size().y + 6.) } else { h };
    let (r, res) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if on || res.hovered() {
        ui.painter()
            .rect_filled(r, 6., if on { ui.colors().active } else { ui.colors().wash });
    }
    icon(
        ui,
        glyph,
        Rect::from_center_size(r.left_center() + vec2(18., 0.), Vec2::splat(18.)),
    );
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .galley(r.left_center() + vec2(36., -text.size().y * 0.5), text, ui.colors().ink);
    let res = if clipped { res.on_hover_text(t) } else { res };
    res.on_hover_cursor(CursorIcon::PointingHand)
}
pub(super) fn stem(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("Проект")
}
impl Editor {
    pub(super) fn mode(&self) -> WorkspaceMode {
        if self.draft.is_some() {
            Sketch
        } else {
            self.shell.mode
        }
    }
    pub(super) fn navigate(&mut self, mode: WorkspaceMode) {
        self.sk_ui.close();
        if self.mode() == mode && !self.legacy {
            return;
        }
        if self.draft.is_some() {
            self.shell.target = Some(mode);
            return;
        }
        if self.mode() == Model { self.close_placement(); }
        if self.mode() == Sim || mode == Sim {
            self.code.simulation_transition(mode == Sim);
        }
        self.legacy = false;
        self.cancel_model_tool();
        self.shell.mode = if mode == Sketch { Model } else { mode };
        self.shell.tree_filter.clear();
        self.shell.hide_left = false;
        self.shell.hide_right = false;
        self.message.clear();
        match mode {
            Sketch => {
                if self.face.is_some() {
                    self.start_face(false, Tool::Poly);
                } else if self.doc.parts.is_empty() && self.doc.sketches.is_empty() {
                    self.edit(None, Tool::Poly)
                } else {
                    self.open_first_sketch();
                    if self.draft.is_none() {
                        self.edit(None, Tool::Poly);
                    }
                }
            }
            Drawing => self.prepare_sheet(),
            _ => {}
        }
    }
    pub(super) fn remember(&mut self, path: String) {
        self.shell.recent.retain(|p| p != &path);
        self.shell.recent.insert(0, path);
        self.shell.recent.truncate(12);
    }
    pub(super) fn rewind_ui(&mut self, forward: bool) {
        if let Some(d) = &mut self.draft {
            d.rewind(forward);
            d.sync_studio()
        } else {
            self.travel(forward)
        }
    }
    pub(super) fn dialogs(&mut self, ctx: &Context) {
        if let Some(mode) = self.shell.target {
            if self.draft.is_none() {
                self.shell.target = None;
                self.navigate(mode);
            } else {
                Modal::new(Id::new("leave_sketch")).show(ctx, |ui| {
                    title(ui, "Завершить эскиз?");
                    ui.label("Подтвердите изменения перед переходом в другой раздел.");
                    ui.horizontal(|ui| {
                        if ui.add(primary("Завершить эскиз")).clicked() {
                            self.shell.target = None;
                            self.finish_sketch();
                            if self.draft.is_none() {
                                self.navigate(mode)
                            }
                        }
                        if ui.button("Выйти без изменений").clicked() {
                            self.shell.target = None;
                            self.draft = None;
                            self.navigate(mode)
                        }
                        if ui.button("Остаться").clicked() {
                            self.shell.target = None
                        }
                    });
                });
            }
        }
        if self.shell.about {
            Window::new("О программе «Кинетра»")
                .open(&mut self.shell.about)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let logo = ui.allocate_space(vec2(164., 43.)).1;
                        draw_brand(ui, logo);
                        ui.add_space(8.);
                        ui.label(env!("CARGO_PKG_VERSION"));
                    });
                    ui.separator();
                    self.shell.updates.show(ui);
                    ui.separator();
                    if ui.link("Сборки и сопряжения · инструкция со скриншотами").clicked() {
                        self.shell.guide.assembly();
                    }
                    if ui.link("Параметры и формулы · инструкция со скриншотами").clicked() {
                        self.shell.guide.parameters();
                    }
                    if ui.link("Командная работа · инструкция со скриншотами").clicked() {
                        self.shell.guide.team();
                    }
                    ui.label("Эскиз   L — линия, R — прямоугольник, C — окружность, D — размер.");
                    ui.label(
                        "3D   Перетаскивание вращает вид. Двойной щелчок возвращает изометрию.",
                    );
                    ui.label("Ctrl+N создаёт папку проекта. Ctrl+O открывает проект или модель.");
                    ui.label(
                        "Ctrl+S сохраняет активный файл. В 3D Ctrl+Shift+S сохраняет весь проект.",
                    );
                    ui.label(
                        "Перетащите куб для поворота или выберите грань для стандартного вида.",
                    );
                    ui.label("Программирование   Скетч, схема и локальная симуляция Arduino Uno и Nano.");
                });
        }
        self.shell.guide.show(ctx);
        #[cfg(windows)]
        self.native_save(ctx);
        #[cfg(not(windows))]
        if let Some(path) = &mut self.shell.save_path {
            let mut action = None;
            let dialog = Modal::new(Id::new("file_path")).show(ctx, |ui| {
                title(
                    ui,
                    if self.folder.is_some() {
                        "Сохранить копию модели"
                    } else {
                        "Сохранить модель как"
                    },
                );
                ui.label("Путь к файлу .sldrcad");
                let r = ui.add(TextEdit::singleline(path).desired_width(440.));
                ui.horizontal(|ui| {
                    if ui.add(primary("Сохранить")).clicked()
                        || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        action = Some(true);
                    }
                    if ui.button("Отмена").clicked() {
                        action = Some(false);
                    }
                });
            });
            if dialog.should_close() {
                action = Some(false);
            }
            if let Some(apply) = action {
                let p = self.shell.save_path.take().unwrap().trim().to_owned();
                if apply {
                    self.save_as(p);
                }
            }
        }
    }

    pub(super) fn theme_button(&mut self, ui: &mut Ui) {
        let (_, rect) = ui.allocate_space(Vec2::splat(30.));
        self.shell.next_theme = appearance::switch(ui, rect);
    }

    pub(super) fn header(&mut self, ctx: &Context) {
        let mode = self.mode();
        TopBottomPanel::top("brand")
            .frame(panel_frame(ctx, 7))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(6.);
                    if brand(ui) {
                        self.navigate(Home)
                    }
                    ui.separator();
                    if self.sk_ui.classic && mode == Model && !self.legacy && ui.button("Новая лента").clicked() {
                        self.sk_ui.classic = false;
                    }
                    let cad = !matches!(mode, Code | Sim) && !self.legacy;
                    if cad {
                        ui.menu_button("Файл", |ui| {
                            if mode == Sketch
                                && ui.button("Сохранить черновик…    Ctrl+S").clicked()
                            {
                                self.recovery.prompt = true;
                                ui.close_menu()
                            }
                            if mode != Sketch && ui.button("Исправить копию журнала…").clicked()
                            {
                                self.repair.open = true;
                                ui.close_menu()
                            }
                            if mode != Sketch && ui.button("Восстановить проект…").clicked() {
                                self.sessions.open = true;
                                ui.close_menu()
                            }
                            if mode != Sketch && ui.button("Восстановить 3D-модель…").clicked() {
                                self.model_recovery.open = true;
                                ui.close_menu()
                            }
                            if mode != Sketch && ui.button("Восстановить эскиз…").clicked()
                            {
                                self.recovery.load = true;
                                ui.close_menu()
                            }
                            ui.add_enabled_ui(mode != Sketch, |ui| {
                                if ui.button("Создать проект…    Ctrl+N").clicked() {
                                    self.new_form();
                                    ui.close_menu()
                                }
                                if ui.button("Открыть…    Ctrl+O").clicked() {
                                    self.open_form();
                                    ui.close_menu()
                                }
                                #[cfg(windows)]
                                if ui.button("Открыть папку проекта…").clicked() {
                                    self.open_project_folder();
                                    ui.close_menu()
                                }
                                #[cfg(windows)]
                                if ui.button("Показать в Проводнике").clicked() {
                                    self.show_in_explorer();
                                    ui.close_menu()
                                }
                                if ui.button("Сохранить     Ctrl+S").clicked() {
                                    self.io(1);
                                    ui.close_menu()
                                }
                                if self.folder.is_some()
                                    && ui.button("Сохранить всё    Ctrl+Shift+S").clicked()
                                {
                                    self.save_all_ui();
                                    ui.close_menu();
                                }
                                if ui
                                    .button(if self.folder.is_some() {
                                        "Сохранить копию…"
                                    } else {
                                        "Сохранить как…"
                                    })
                                    .clicked()
                                {
                                    self.shell.save_path = Some(self.path.clone());
                                    ui.close_menu()
                                }
                            });
                            if ui.button("Главное меню").clicked() {
                                self.navigate(Home);
                                ui.close_menu()
                            }
                        });
                        ui.menu_button("Правка", |ui| {
                            for (forward, t) in [(false, "Отменить"), (true, "Повторить")]
                            {
                                if ui.button(t).clicked() {
                                    self.rewind_ui(forward);
                                    ui.close_menu()
                                }
                            }
                            if mode == Model
                                && self.draft.is_none()
                                && ui
                                    .add_enabled(
                                        self.last_action.is_some(),
                                        Button::new("Повторить инструмент"),
                                    )
                                    .clicked()
                            {
                                self.repeat_model();
                                ui.close_menu();
                            }
                            if mode != Sketch && ui.button("Параметры документа…").clicked()
                            {
                                self.config_panel = None;
                                self.parameter_panel = Some(self.doc.variables.clone());
                                ui.close_menu()
                            }
                            if mode == Model && ui.button("Конфигурации модели…").clicked()
                            {
                                self.parameter_panel = None;
                                self.open_configuration("config", None);
                                ui.close_menu()
                            }
                            if mode != Sketch && ui.button("История и версии").clicked()
                            {
                                self.project.history = true;
                                ui.close_menu()
                            }
                        });
                    }
                    ui.menu_button("Вид", |ui| {
                        if mode == Model && !self.legacy {
                            ui.menu_button("Шкала истории", |ui| {
                                self.history_options(ui)
                            });
                            ui.menu_button("Отображение 3D", |ui| {
                                self.display_options(ui)
                            });
                            ui.menu_button("Именованные виды", |ui| {
                                self.named_options(ui)
                            });
                            if ui.button("Вписать   End").clicked() {
                                self.camera.fit();
                                ui.close_menu();
                            }
                            if ui.button("Главный вид   Home").clicked() {
                                self.go_home();
                                ui.close_menu();
                            }
                            ui.separator();
                        }
                        for (m, _, name) in MODES {
                            if ui
                                .selectable_label(!self.legacy && mode == m, name)
                                .clicked()
                            {
                                self.navigate(m);
                                ui.close_menu()
                            }
                        }
                        if self.draft.is_none()
                            && ui.selectable_label(self.legacy, "Пластина").clicked()
                        {
                            self.legacy = true;
                            self.shell.mode = Model;
                            ui.close_menu()
                        }
                    });
                    if mode == Model && !self.legacy {
                        ui.menu_button("Вставка", |ui| {
                            if ui.button("Создать чертёж").clicked() {
                                self.create_drawing();
                                ui.close_menu()
                            }
                            if ui.button("Создать эскиз").clicked() {
                                self.choose_plane();
                                ui.close_menu();
                            }
                            if ui.button("Выдавливание").clicked() {
                                self.begin_pull(None);
                                ui.close_menu()
                            }
                            if ui.button("Компоненты").clicked() {
                                self.project.table = true;
                                ui.close_menu();
                            }
                            if ui.button("Сборка").clicked() {
                                self.assembly.open = true;
                                ui.close_menu();
                            }
                        });
                    }
                    let center = ui.max_rect().center();
                    let name = if self.legacy {
                        "Пластина"
                    } else if mode == Code {
                        "Arduino"
                    } else if mode == Sim {
                        "Симуляция"
                    } else {
                        stem(&self.path)
                    };
                    let w = ((center.x - ui.next_widget_position().x) * 2. - 12.).clamp(0., 260.);
                    if w > 85. {
                        let cap = (w / 9.).floor() as usize;
                        let mut display: String = name.chars().take(cap).collect();
                        if display.len() != name.len() {
                            display.push('…')
                        }
                        label(
                            ui,
                            center - vec2(0., 9.),
                            Align2::CENTER_CENTER,
                            &display,
                            16.,
                            ui.colors().ink,
                        );
                        let status = if self.legacy {
                            "Пример"
                        } else if mode == Code {
                            if self.code.dirty(){"Есть изменения"}else{"Схема и скетч"}
                        } else if mode == Sim {
                            self.code.controller_title()
                        } else if self.draft.is_some() {
                            "Эскиз в работе"
                        } else if self.project.dirty {
                            "Есть изменения"
                        } else if !Path::new(&self.path).is_file() {
                            "Локальный проект"
                        } else {
                            "Сохранено"
                        };
                        label(
                            ui,
                            center + vec2(0., 11.),
                            Align2::CENTER_CENTER,
                            status,
                            12.,
                            if self.project.dirty { ui.colors().muted } else { ui.colors().good },
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if small_icon(ui, "CircleHelp", "Справка").clicked() {
                            self.shell.about = true
                        }
                        self.theme_button(ui);
                        if mode == Code {
                            if small_icon(ui, "PanelRight", "Окно кода").clicked() {
                                self.code.toggle_editor()
                            }
                            if small_icon(ui, "PanelLeft", "Файлы программы").clicked() {
                                self.code.toggle_files()
                            }
                        } else if !self.legacy && mode != Sim {
                            if small_icon(ui, "PanelRight", "Свойства").clicked() {
                                self.shell.hide_right ^= true
                            }
                            if small_icon(ui, "PanelLeft", "Дерево").clicked() {
                                self.shell.hide_left ^= true
                            }
                        }
                        if cad {
                            ui.separator();
                            for (f, n, t) in
                                [(true, "Redo2", "Повторить"), (false, "Undo2", "Отменить")]
                            {
                                if small_icon(ui, n, t).clicked() {
                                    self.rewind_ui(f)
                                }
                            }
                            if mode != Sketch
                                && small_icon(ui, "Save", "Сохранить проект").clicked()
                            {
                                self.io(1)
                            }
                        }
                    });
                });
            });
    }
    pub(super) fn footer(&mut self, ctx: &Context) {
        let mode = self.mode();
        let panel = TopBottomPanel::bottom("workspace-footer").frame(panel_frame(ctx, 5));
        // Reserve the status row before the first pick. Moving the scene or
        // the undo toolbar under a stationary pointer can fire a different action.
        let panel = if mode == Model {
            panel.exact_height(68.)
        } else {
            panel
        };
        panel
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(4., 2.);
                if mode==Model&&self.message.is_empty(){
                    ui.horizontal(|ui|{
                        ui.add_enabled(false,Button::new("·").small());
                        let hint=if self.pull.as_ref().is_some_and(|p|p.is_revolve()){"Выберите контур и ось. Тяните стрелку для изменения угла · Shift — точный шаг · Esc — отмена"}else if self.pull.is_some(){"Выберите профиль в сцене или в списке. Тяните стрелку для изменения глубины · Shift — точный шаг · Esc — отмена"}else{"Колесо — масштаб     Средняя кнопка — сдвиг     Shift + средняя — орбита"};
                        ui.add(Label::new(RichText::new(hint).color(ui.colors().muted).size(13.)).truncate());
                    });
                } else if !self.message.is_empty() && mode != Code {
                    ui.horizontal(|ui| {
                        if ui.small_button("×").clicked() {
                            self.message.clear()
                        }
                        ui.add(
                            Label::new(RichText::new(&self.message).color(ui.colors().accent).size(13.))
                                .truncate(),
                        )
                        .on_hover_text(&self.message);
                    });
                }
                ui.horizontal(|ui| {
                    for (m, glyph, t) in MODES {
                        let width = ui
                            .painter()
                            .layout_no_wrap(t.into(), FontId::proportional(14.), ui.colors().ink)
                            .size()
                            .x
                            + 47.;
                        let (r, res) = ui.allocate_exact_size(vec2(width, 37.), Sense::click());
                        if m == mode || res.hovered() {
                            ui.painter()
                                .rect_filled(r, 5., if m == mode { ui.colors().active } else { ui.colors().wash });
                        }
                        icon(
                            ui,
                            glyph,
                            Rect::from_center_size(
                                r.left_center() + vec2(18., 0.),
                                Vec2::splat(18.),
                            ),
                        );
                        label(
                            ui,
                            r.left_center() + vec2(34., 0.),
                            Align2::LEFT_CENTER,
                            t,
                            14.,
                            if m == mode { ui.colors().accent } else { ui.colors().ink },
                        );
                        if mode == m {
                            ui.painter().hline(
                                r.x_range(),
                                r.bottom() + 3.,
                                Stroke::new(2.5, ui.colors().accent),
                            );
                        }
                        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.navigate(m)
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if matches!(mode, Code | Sim) {
                            if ui.available_width() > 265. && mode == Code {
                                ui.label(format!("C++     •     UTF-8     •     {}", self.code.controller_title()));
                            } else if ui.available_width() > 132. {
                                ui.label(self.code.controller_title());
                            }
                            return;
                        }
                        ui.add_space(6.);
                        ui.label(RichText::new("мм").color(ui.colors().muted));
                        ui.separator();
                        for (g, t, f) in [
                            ("Scan", "Вписать", 0.),
                            ("ZoomIn", "Приблизить", 1.25),
                            ("ZoomOut", "Отдалить", 0.8),
                        ] {
                            if small_icon(ui, g, t).clicked() {
                                if mode == Drawing {
                                    self.sheet.scale_view(f)
                                } else if let Some(d) = &mut self.draft {
                                    if f == 0. {
                                        d.fit()
                                    } else {
                                        let z = d.zoom;
                                        d.zoom = (z * f).clamp(0.001, 150.);
                                        d.pan *= d.zoom / z;
                                    }
                                } else if f == 0. {
                                    self.camera.fit()
                                } else {
                                    self.camera.scale(f)
                                }
                            }
                        }
                        if let Some(d) = &mut self.draft {
                            ui.checkbox(&mut d.snap, "Привязка");
                            if ui.available_width() > 105. {
                                ui.label(format!("Сетка {} мм", d.grid));
                            }
                        } else if mode == Drawing {
                            ui.label(format!("{:.0} %", self.sheet.zoom() * 100.));
                        } else {
                            ui.label(format!("{:.0} %", self.camera.zoom * 100.));
                            if ui.available_width()>252. {
                                ui.checkbox(&mut self.nav.grid,"Сетка");
                                self.status_display_menu(ui);
                            }
                            if ui.available_width() > 132. {
                                ui.separator();
                                if let Some(cmd)=&self.pull {
                                    ui.add(Label::new(cmd.status(ui.available_width()>188.)).truncate()).on_hover_text(cmd.status(true));
                                } else {
                                    ui.label(format!("Тел в проекте  {}", self.doc.parts.len()));
                                }
                            }
                        }
                    });
                });
            });
    }
}

impl Editor {
    pub(super) fn create_sketch(&mut self) {
        self.cancel_model_tool();
        if self.draft.is_some() {
            return;
        }
        self.shell.mode = Model;
        self.shell.hide_right = false;
        self.shell.hide_left = false;
        if self.face.is_some() && self.doc.selected.is_some() {
            self.start_face(false, Tool::Poly)
        } else {
            self.edit(None, Tool::Poly)
        }
        if let Some(d) = &mut self.draft {
            d.studio_start();
            d.spec.seed(&self.doc.variables);
            if let Some(a) = &mut d.studio {
                a.begin_selection();
            }
        }
    }
    pub(super) fn model_bar(&mut self, ui: &mut Ui) {
        let assembly = self.is_assembly();
        // Assembly has an additional bank for inserting and updating components.
        if assembly && ui.ctx().screen_rect().width() < 1800. {
            let info = UiStackInfo::default().with_tag("compact-assembly");
            ui.scope_builder(UiBuilder::new().ui_stack_info(info), |ui| self.model_banks(ui, true));
        } else {
            self.model_banks(ui, assembly);
        }
    }
    fn model_banks(&mut self, ui: &mut Ui, assembly: bool) {
        ui.horizontal(|ui| {
            if assembly {
                self.assembly_tools(ui);
            }
            bank(ui, "СОЗДАНИЕ", |ui| {
                if tool(ui, "PenTool", "Создать эскиз", self.picking_plane)
                    .on_hover_text("Выберите XY, XZ или YZ в 3D-виде")
                    .clicked()
                {
                    self.choose_plane();
                }
                if tool(ui, "Ext", "Выдавливание", self.pull.as_ref().is_some_and(|p| !p.is_revolve()))
                    .on_hover_text("Выберите одну или несколько замкнутых областей")
                    .clicked()
                {
                    if self.pull.is_none() {
                        self.begin_pull(None);
                    }
                    self.shell.hide_right = false;
                }
                if ui.ctx().screen_rect().width() >= 1150. {
                    ui.add_enabled_ui(!self.doc.sketches.is_empty(), |ui| {
                        if tool(ui, "Revol", "Вращение", self.pull.as_ref().is_some_and(|p| p.is_revolve()))
                            .on_hover_text("Вращение последнего активного эскиза")
                            .clicked()
                        {
                            self.revolve_sketch();
                        }
                        if ui
                            .add_enabled_ui(!self.doc.parts.is_empty(), |ui| {
                                tool(ui, "Sub", "Вырезать", false)
                            })
                            .inner
                            .clicked()
                        {
                            self.begin_cut();
                        }
                    });
                }
                ui.menu_button(PLANES[self.plane], |ui| {
                    for (i, p) in PLANES.iter().enumerate() {
                        if ui
                            .selectable_label(self.face.is_none() && self.plane == i, *p)
                            .clicked()
                        {
                            self.face = None;
                            self.plane = i;
                            if self.picking_plane {
                                self.create_sketch();
                            }
                            ui.close_menu();
                        }
                    }
                })
                .response
                .on_hover_text("Плоскость эскиза");
                self.model_menu(ui);
            });
            let early_drawing = assembly || ui.ctx().screen_rect().width() < 1500.;
            if early_drawing {
                self.drawing_bank(ui);
            }
            if !assembly {
                self.assembly_tools(ui);
            }
            bank(ui, "ОПЕРАЦИИ", |ui| {
                ui.add_enabled_ui(
                    self.doc.selected.is_some() || !self.doc.sketches.is_empty(),
                    |ui| {
                        if tool(ui, "Pencil", "Изменить", false)
                            .on_hover_text("Изменить исходную операцию или эскиз")
                            .clicked()
                        {
                            self.open_first_sketch()
                        }
                    },
                );
            });
            self.detail_bar(ui);
            bank(ui, "ПРОЕКТ", |ui| {
                if self.folder.is_none()
                    && tool(ui, "Boxes", "Сборка", self.assembly.open).clicked()
                {
                    self.assembly.open ^= true;
                    self.assembly.picking = None
                }
                if !assembly && tool(ui, "Layers", "Компоненты", self.project.table).clicked()
                {
                    self.project.table ^= true
                }
                let history = tool(
                    ui,
                    "History",
                    "История",
                    self.project.history || self.nav.history,
                )
                .on_hover_text("История и версии · правая кнопка — шкала операций");
                history.context_menu(|ui| self.history_options(ui));
                if history.clicked() {
                    self.project.history ^= true
                }
            });
            if !early_drawing {
                self.drawing_bank(ui);
            }
        });
    }
    fn drawing_bank(&mut self, ui: &mut Ui) {
        bank(ui, "ДОКУМЕНТАЦИЯ", |ui| {
            if tool(ui, "DraftingCompass", "Создать чертёж", false)
                .on_hover_text("Построить проекции активной детали или сборки")
                .clicked()
            {
                self.create_drawing();
            }
            ui.add_enabled_ui(self.doc.selected.is_some(), |ui| {
                if tool(ui, "FileOutput", "STEP", false)
                    .on_hover_text("Экспорт выбранного тела")
                    .clicked()
                {
                    self.io(2)
                }
            });
        });
    }
    pub(super) fn camera_controls(&mut self, ui: &mut Ui, r: Rect) {
        let home = Camera::default();
        let current = VIEWS
            .iter()
            .find(|(_, _, _, _, yaw, tilt)| self.camera.yaw == *yaw && self.camera.tilt == *tilt)
            .map_or(
                if self.camera.yaw == home.yaw && self.camera.tilt == home.tilt {
                    "Изометрия"
                } else {
                    "Произвольный"
                },
                |v| v.0,
            );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(r.min + vec2(12., 12.), vec2(184., 32.)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                if small_icon(ui, "House", "Главный вид · Home").clicked() {
                    self.go_home();
                }
                ui.menu_button(current, |ui| {
                    if ui.button("Изометрия").clicked() {
                        self.standard_view(6, home.yaw, home.tilt);
                        ui.close_menu();
                    }
                    for (i, (title, _, _, _, yaw, tilt)) in VIEWS.into_iter().enumerate() {
                        if ui.button(title).clicked() {
                            self.standard_view(i, yaw, tilt);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    self.plane_views(ui);
                    self.orbit_options(ui);
                });
            },
        );
        self.solid_cube(ui,r)
    }
    pub(in crate::editor) fn solid_cube(&mut self,ui:&mut Ui,r:Rect){
        if !self.nav.navigator || r.width() < 285. || r.height() < 180. {
            return;
        }
        let o = r.right_top() + vec2(-62., 61.);
        let res = ui.interact(
            Rect::from_center_size(o, Vec2::splat(108.)),
            ui.id().with("cube"),
            Sense::click_and_drag(),
        );
        if res.dragged() {
            let v = res.drag_delta();
            self.camera.rotate(v.x, v.y);
        }
        let cam = self.camera;
        if self.nav.axes_widget {
            let mut axes = Vec::new();
            for (name, _, axis, sign, yaw, tilt) in VIEWS {
                let [x, y, z] = cam.project_axes()[axis].map(|v| v * sign);
                axes.push((z, o + vec2(x, y) * 38., axis, sign, yaw, tilt, name));
            }
            axes.sort_by(|a, b| a.0.total_cmp(&b.0));
            let hit = res
                .hover_pos()
                .and_then(|p| axes.iter().rposition(|(_, q, ..)| p.distance(*q) < 11.));
            for (i, &(_, q, axis, sign, yaw, tilt, name)) in axes.iter().enumerate() {
                let color = [Color32::from_rgb(201, 67, 61), ui.colors().good, ui.colors().accent][axis];
                ui.painter().line_segment([o, q], Stroke::new(1.7, color));
                ui.painter().circle(
                    q,
                    if hit == Some(i) { 11. } else { 9. },
                    if sign > 0. { color } else { ui.colors().panel },
                    Stroke::new(1., color),
                );
                label(
                    ui,
                    q,
                    Align2::CENTER_CENTER,
                    ["X", "Y", "Z"][axis],
                    11.,
                    if sign > 0. { WHITE } else { color },
                );
                if hit == Some(i) {
                    res.clone().on_hover_text(name);
                    if res.clicked() {
                        self.camera = cam.turned(yaw, tilt);
                    }
                }
            }
            return;
        }
        let mut hint = None;
        for (title, short, axis, sign, yaw, tilt) in VIEWS {
            let Some((poly, depth)) = cube_face(cam, o, axis, sign) else {
                continue;
            };
            let hover = res.hover_pos().is_some_and(|p| in_quad(p, &poly));
            ui.painter().add(Shape::convex_polygon(
                poly.to_vec(),
                if hover {
                    ui.colors().pair(Color32::from_rgb(185, 218, 255), ui.colors().border)
                } else {
                    [ui.colors().pair(Color32::from_rgb(213, 228, 249), ui.colors().border), ui.colors().wash, ui.colors().panel][axis]
                },
                Stroke::new(1.2, Color32::from_rgb(125, 151, 185)),
            ));
            if depth > 0.23 {
                label(
                    ui,
                    poly[0].lerp(poly[2], 0.5),
                    Align2::CENTER_CENTER,
                    short,
                    if depth < 0.6 { 9. } else { 10.5 },
                    if hover { ui.colors().accent } else { ui.colors().ink },
                );
            }
            if hover {
                hint = Some(title);
                if res.clicked() {
                    let hit = res.interact_pointer_pos().unwrap_or(o);
                    let a = poly[1] - poly[0];
                    let b = poly[3] - poly[0];
                    let d = hit - poly[0];
                    let det = a.x * b.y - a.y * b.x;
                    let pick = |t: f32| {
                        if t < 0.16 {
                            -1.
                        } else if t > 0.84 {
                            1.
                        } else {
                            0.
                        }
                    };
                    let mut normal = [0.; 3];
                    normal[axis] = sign;
                    normal[(axis + 1) % 3] = pick((d.x * b.y - d.y * b.x) / det);
                    normal[(axis + 2) % 3] = pick((a.x * d.y - a.y * d.x) / det);
                    if normal.iter().filter(|&&v| v != 0.).count() == 1 {
                        self.camera = cam.turned(yaw, tilt);
                    } else {
                        self.camera.look(normal);
                    }
                }
            }
        }
        if let Some(t) = hint {
            res.on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(t);
        }
    }
}

use std::f32::consts::{FRAC_PI_2 as Q, PI};
// Screen projection and depth use exactly the same basis as the mesh renderer.
const VIEWS: [(&str, &str, usize, f32, f32, f32); 6] = [
    ("Сверху", "ВЕРХ", 2, 1., 0., 0.),
    ("Снизу", "НИЗ", 2, -1., 0., PI),
    ("Спереди", "ПЕРЕД", 1, -1., 0., Q),
    ("Сзади", "СЗАДИ", 1, 1., PI, Q),
    ("Справа", "ПРАВО", 0, 1., -Q, Q),
    ("Слева", "ЛЕВО", 0, -1., Q, Q),
];
fn cube_face(cam: Camera, o: Pos2, axis: usize, sign: f32) -> Option<([Pos2; 4], f32)> {
    let mut normal = [0.; 3];
    normal[axis] = sign;
    let depth = cam.project(normal)[2];
    if depth < 0.001 {
        return None;
    }
    let poly = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(u, v)| {
        let mut point = normal;
        point[(axis + 1) % 3] = u;
        point[(axis + 2) % 3] = v;
        let [x, y, _] = cam.project(point);
        o + vec2(x, y) * 30.
    });
    Some((poly, depth))
}
pub(super) fn in_quad(p: Pos2, q: &[Pos2; 4]) -> bool {
    let a = q[1] - q[0];
    let b = q[3] - q[0];
    let d = p - q[0];
    let det = a.x * b.y - a.y * b.x;
    det.abs() > 0.01
        && (0.0..=1.0).contains(&((d.x * b.y - d.y * b.x) / det))
        && (0.0..=1.0).contains(&((a.x * d.y - a.y * d.x) / det))
}

pub(super) fn floor_grid(p: &Painter, r: Rect, cam: Camera) {
    let palette = p.colors();
    let pivot =
        r.center() + vec2(0., r.height() * 0.22) + Vec2::from(cam.pan) * r.width().min(r.height());
    let [x, y, _] = cam.project([1., 0., 0.]);
    let [u, v, _] = cam.project([0., 1., 0.]);
    if (x * v - y * u).abs() < 0.18 {
        return;
    }
    let spacing = 43. * cam.zoom.clamp(0.55, 2.);
    let a = vec2(x, y) * spacing;
    let b = vec2(u, v) * spacing;
    let n = (r.size().length() / 24.).ceil() as i32;
    for i in -n..=n {
        for (dir, across) in [(a, b), (b, a)] {
            let m = pivot + across * i as f32;
            p.line_segment(
                [m - dir * n as f32, m + dir * n as f32],
                Stroke::new(
                    0.85,
                    if i % 5 == 0 {
                        palette.major
                    } else {
                        palette.grid
                    },
                ),
            );
        }
    }
}

pub(super) fn rulers(ui: &Ui, r: Rect, o: Pos2, zoom: f32, grid: f64) {
    let paint = ui.painter_at(r);
    let mut step = grid as f32;
    while step * zoom < 14. {
        step *= 2.
    }
    let px = step * zoom;
    for k in 0..2 {
        let mut end = r.max;
        end[1 - k] = r.min[1 - k] + 21.;
        let area = Rect::from_min_max(r.min, end);
        paint.rect_filled(area, 0., ui.colors().wash);
        let mut start = area.min;
        start[1 - k] = end[1 - k];
        paint.line_segment([start, end], Stroke::new(1., ui.colors().line));
        let offset = (o[k] - start[k]).rem_euclid(px);
        let mut point = start;
        point[k] += offset;
        while point[k] < end[k] {
            let i = ((point[k] - o[k]) / px).round();
            let major = i.rem_euclid(5.) == 0.;
            let mut tick = point;
            tick[1 - k] -= if major { 7. } else { 3. };
            paint.line_segment(
                [point, tick],
                Stroke::new(1., Color32::from_rgb(157, 178, 205)),
            );
            if major && point[k] > start[k] + 34. && point[k] < end[k] - 15. {
                let value = i * step * if k == 0 { 1. } else { -1. };
                let mut center = point;
                center[1 - k] -= 14.;
                let galley = paint.layout_no_wrap(
                    if value == 0. {
                        "0".into()
                    } else {
                        format!("{}", (value * 100.).round() / 100.)
                    },
                    FontId::proportional(10.),
                    ui.colors().muted,
                );
                let mut shape =
                    epaint::TextShape::new(center - galley.size() / 2., galley.clone(), ui.colors().muted);
                if k == 1 {
                    shape.angle = -std::f32::consts::FRAC_PI_2;
                    shape.pos = center + vec2(-galley.size().y, galley.size().x) * 0.5;
                }
                paint.add(shape);
            }
            point[k] += px;
        }
    }
    paint.rect_filled(Rect::from_min_size(r.min, Vec2::splat(21.)), 0., ui.colors().wash);
    label(
        ui,
        r.min + vec2(10., 10.),
        Align2::CENTER_CENTER,
        "мм",
        10.,
        ui.colors().muted,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orientation_cube_uses_visible_faces_and_precise_hit_area() {
        let center = pos2(105., 73.);
        for (_, _, axis, sign, yaw, tilt) in VIEWS {
            let cam = Camera {
                yaw,
                tilt,
                zoom: 1.,
                ..Default::default()
            };
            let visible: Vec<_> = VIEWS
                .iter()
                .filter_map(|&(_, _, a, s, _, _)| cube_face(cam, center, a, s))
                .collect();
            assert_eq!(visible.len(), 1);
            assert!(cube_face(cam, center, axis, sign).is_some());
            assert!(in_quad(center, &visible[0].0));
            assert!(!in_quad(center + vec2(31., 0.), &visible[0].0));
        }
        let faces: Vec<_> = VIEWS
            .iter()
            .filter_map(|&(_, _, a, s, _, _)| cube_face(Camera::default(), center, a, s))
            .collect();
        assert_eq!(faces.len(), 3);
        for (face, _) in &faces {
            let point = face[0].lerp(face[2], 0.5);
            assert_eq!(faces.iter().filter(|(q, _)| in_quad(point, q)).count(), 1);
        }
    }
    #[test]
    fn create_draw_finish_in_workbench() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        let ctx = Context::default();
        theme(&ctx);
        e.navigate(Model);
        let frame = |e: &mut Editor, events: Vec<Event>| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 850.))),
                    events,
                    ..Default::default()
                },
                |ctx| e.workbench(ctx),
            )
        };
        let click = |e: &mut Editor, pos: Pos2| {
            for pressed in [true, false] {
                frame(
                    e,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        let button = |e: &mut Editor, text: &str| {
            frame(e, vec![]);
            let out = frame(e, vec![]);
            let pos = out
                .shapes
                .iter()
                .rev()
                .find_map(|s| {
                    if let Shape::Text(t) = &s.shape
                        && t.galley.text() == text
                        && (!PLANES.contains(&text) || t.pos.y > 190.)
                    {
                        Some(t.pos + t.galley.size() * 0.5)
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| panic!("Нет кнопки {text}"));
            click(e, pos);
        };
        button(&mut e, "Создать эскиз");
        assert!(e.picking_plane && e.draft.is_none());
        button(&mut e, "XY");
        assert_eq!(e.mode(), Sketch);
        frame(&mut e, vec![]);
        e.shell.hide_right = true;
        button(&mut e, "СОЗДАНИЕ");
        button(&mut e, "Отрезок");
        assert!(!e.shell.hide_right);
        frame(&mut e, vec![]);
        click(&mut e, pos2(500., 430.));
        click(&mut e, pos2(750., 433.));
        button(&mut e, "Завершить эскиз");
        assert_eq!(e.mode(), Model, "{}", e.message);
        assert_eq!(e.doc.sketches.len(), 1);
        frame(&mut e, vec![]);
        button(&mut e, "Создать эскиз");
        assert!(e.picking_plane && e.draft.is_none());
        button(&mut e, "YZ");
        assert_eq!(e.mode(), Sketch);
        assert_eq!(e.draft.as_ref().unwrap().spec.plane, 2);
        assert!(e.draft.as_ref().unwrap().saved.is_none());
    }
    #[test]
    fn narrow_body_name_keeps_number_visible_at_all_scales() {
        let name = "Заполнение объёма · B3";
        for dpi in [1., 1.5, 2.] {
            let ctx = Context::default();
            ctx.set_pixels_per_point(dpi);
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(193., 154.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        body_row(ui, "Box", name, true);
                    });
                },
            );
            assert!(out.shapes.iter().any(|s| {
                if let Shape::Text(t) = &s.shape
                    && t.galley.text() == name
                {
                    assert!(!t.galley.elided);
                    assert!(
                        s.clip_rect
                            .contains_rect(Rect::from_min_size(t.pos, t.galley.size()))
                    );
                    return true;
                }
                false
            }));
        }
    }

    #[test]
    fn history_position_stable_when_status_changes() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.shell.mode = Model;
        for scale in [1., 1.5, 2.] {
            let ctx = Context::default();
            theme(&ctx);
            ctx.set_pixels_per_point(scale);
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 760.))),
                    ..Default::default()
                },
                |ctx| e.footer(ctx),
            );
            let mut height = None;
            for text in ["", "Позиция 0 из 4", "", "Грань выбрана"] {
                e.message = text.into();
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 760.))),
                        ..Default::default()
                    },
                    |ctx| {
                        e.footer(ctx);
                        let h = ctx.available_rect().height();
                        assert!(
                            (h - *height.get_or_insert(h)).abs() < 0.1,
                            "scale {scale}, text {text:?}, height {h}, previous {height:?}"
                        );
                    },
                );
            }
        }
    }
    #[test]
    fn native_modes_and_pending_sketch() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        let ctx = Context::default();
        theme(&ctx);
        for size in [vec2(960., 620.), vec2(1440., 900.)] {
            e.navigate(Home);
            let render = |editor: &mut Editor| {
                let output = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ctx| editor.workbench(ctx),
                );
                assert!(!output.shapes.is_empty());
            };
            render(&mut e);
            e.open_project(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/support.sldrcad"
            ));
            assert_eq!(e.mode(), Model);
            let count = e.doc.parts.len();
            assert_eq!(count, 7);
            for mode in [Model, Drawing, Code, Sim, Home, Sketch] {
                e.navigate(mode);
                render(&mut e);
                assert_eq!(e.mode(), mode);
                assert_eq!(e.doc.parts.len(), count);
            }
            e.navigate(Drawing);
            assert_eq!(e.shell.target, Some(Drawing));
            assert_eq!(e.mode(), Sketch);
            render(&mut e);
            e.shell.target = None;
            e.draft = None;
            e.navigate(Model);
        }
    }

    #[test]
    fn icon_index_covers_navigation() {
        let index = include_str!("../../../../assets/ui/icons.txt");
        let png =
            image::load_from_memory(include_bytes!("../../../../assets/ui/icons.png")).unwrap();
        assert_eq!(png.width(), 800);
        assert!(png.height() as usize >= index.lines().count().div_ceil(10) * 80);
        for (_, glyph, _) in MODES {
            assert!(index.lines().any(|g| g == glyph));
        }
    }
}
