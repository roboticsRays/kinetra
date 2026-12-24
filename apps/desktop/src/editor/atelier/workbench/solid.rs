//! Native solid modelling workspace. One command ID per menu, pin and shortcut.
use super::*;
use solid_catalog as cat;
mod actions;
mod controls;
mod direct;
mod extra;
mod strip;
mod tree;
mod browser;
pub(in crate::editor) use extra::{ModelImage, MATERIALS};
mod sample;

#[derive(Default)]
pub(super) struct Solid {
    browser: browser::Browser,
    pub(super) free: bool,
    tab: usize,
    properties: bool,
    filter: usize,
    closed: std::collections::BTreeSet<String>,
    details: bool,
    command: bool,
    query: String,
    direct: Option<direct::Edit>,
    extra: Option<extra::Form>,
    edge: bool,
    notice: (String, f64),
    stepping: Option<f64>,
}

pub(super) fn solid_icon(ui: &Ui, name: &str, at: Pos2, s: f32) {
    solid_icon_tint(ui, name, at, s, WHITE);
}
pub(super) fn solid_icon_tint(ui: &Ui, name: &str, at: Pos2, s: f32, tint: Color32) {
    const INDEX: &str = include_str!("../../../../../../assets/ui/solid-icons.txt");
    if let Some(i) = INDEX.lines().position(|k| k == name) {
        let t = workspace::asset(
            ui.ctx(),
            "solid-icons",
            include_bytes!("../../../../../../assets/ui/solid-icons.png"),
        );
        atlas_icon(ui, &t, cat::ICON_LEVELS, i, centered(at, s), tint);
    } else {
        glyph(ui, name, at, s, true);
    }
}
fn ib(
    ui: &Ui,
    r: Rect,
    g: &str,
    id: impl std::hash::Hash,
    tip: &str,
    on: bool,
    s: f32,
) -> Response {
    let res = hit(ui, r, id, true).on_hover_text(tip);
    if on {
        outline(ui, r, 6., ui.colors().active, ui.colors().pair(Color32::from_rgb(188, 214, 255), ui.colors().border));
    } else if res.hovered() {
        ui.painter().rect_filled(r, 5., ui.colors().wash);
    }
    solid_icon(ui, g, r.center(), s);
    res
}
// Direct pair commands are available in command search. The ribbon uses Joint.
const KINEMATIC_PAIRS: &[Row] = &[
    ("%revolute", "revolute3", "Вращательная пара"),
    ("%prismatic", "prismatic3", "Поступательная пара"),
];

pub(super) fn solid_rows(id: &str) -> Vec<Row> {
    let rows: &[Row] = match id {
        "%file" => &[
            ("$new", "Plus", "Создать"),
            ("$open", "FolderOpen", "Открыть"),
            #[cfg(windows)]
            ("$open_folder", "FolderOpen", "Открыть папку проекта…"),
            ("$save", "Save", "Сохранить"),
            ("%as", "FileCog", "Сохранить как…"),
            #[cfg(windows)]
            ("$reveal", "FolderOpen", "Показать в Проводнике"),
            ("%exchange", "FileInput", "Импорт STEP / STL…"),
            ("%import", "FileInput", "Импорт модели SLDRCAD…"),
            ("%capture", "Image", "Сохранить вид в PNG"),
            ("%classic", "Layers", "Расширенный интерфейс"),
        ],
        "%edit" => &[
            ("$undo", "Undo2", "Отменить"),
            ("$redo", "Redo2", "Повторить"),
            ("%offset_face", "face", "Смещение грани"),
            ("%shell", "shell", "Оболочка"),
            ("%delete", "delete3", "Удалить"),
        ],
        "%view" => &[
            ("%iso", "Orbit", "Изометрия"),
            ("$fit", "Scan", "Вписать в окно"),
            ("$grid", "Grid2x2", "Сетка"),
            ("$left", "PanelLeft", "Дерево модели"),
            ("%properties", "FileCog", "Свойства"),
            ("%origin_view", "axes", "Начало координат"),
            ("%named", "Video", "Именованные виды"),
            ("%advanced", "Settings", "Параметры вида"),
            ("%timeline", "History", "Расширенная шкала истории"),
            ("%classic", "Layers", "Расширенный интерфейс"),
        ],
        "%tools" => &[
            ("%offset_face", "face", "Смещение грани"),
            ("%shell", "shell", "Оболочка"),
            ("%plane.at_angle", "angled", "Плоскость под углом"),
            ("%commands", "SquareTerminal", "Текстовые команды"),
            ("%params", "formula", "Изменить параметры"),
            ("%advanced", "Settings", "Параметры вида"),
            ("%timeline", "History", "Расширенная шкала истории"),
            ("%classic", "Layers", "Расширенный интерфейс"),
        ],
        "%help" => &[
            ("$parameter_help", "FunctionSquare", "Параметры и формулы"),
            ("$assembly_help", "Boxes", "Сборки и сопряжения"),
            ("$team_help", "FolderOpen", "Командная работа"),
            ("$about", "CircleHelp", "Справка"),
            ("$updates", "ArrowUpDown", "Проверить обновления"),
            ("%commands", "SquareTerminal", "Текстовые команды"),
        ],
        "%style" => &[
            ("%edges_on", "box", "С рёбрами"),
            ("%shaded", "form", "Тонированный"),
            ("%wire", "mesh", "Каркас"),
            ("%hidden_edges", "box", "Скрытые линии"),
        ],
        "%more" => &[
            (">%create", "extrude", "Создание"),
            (">%modify", "face", "Изменение"),
            (">%assemble", "joint3", "Сборка"),
            (">%config", "table", "Конфигурации"),
            (">%construct", "plane3", "Построения"),
            (">%inspect", "measure", "Анализ"),
            (">%insert", "FileInput", "Вставка"),
            (">%select", "MousePointer2", "Выбор"),
        ],
        _ => cat::group(id),
    };
    rows.to_vec()
}
fn rows() -> impl Iterator<Item = &'static Row> {
    [
        cat::CREATE,
        cat::MODIFY,
        cat::ASSEMBLE,
        KINEMATIC_PAIRS,
        cat::CONFIG,
        cat::CONSTRUCT,
        cat::INSPECT,
        cat::INSERT,
        cat::SELECT,
        cat::PATTERNS,
        cat::SIMPLE,
        cat::VOLUME,
        cat::PCB,
    ]
    .into_iter()
    .flatten()
}
impl Editor {
    pub(in crate::editor) fn reset_solid_ui(&mut self) {
        self.close_placement();
        self.sk_ui.close();
        self.sk_ui.solid = Solid::default();
        self.sk_ui.pan = false;
        self.sk_ui.query.clear();
        self.sk_ui.projects = false;
    }
    pub(super) fn solid_status(&self) -> (&'static str, &'static str) {
        if self.placing() {return ("inplace3", "Соединение по месту");}
        if let Some(d) = &self.sk_ui.solid.direct {
            return d.title();
        }
        if let Some(p) = &self.model_tool
            && let Some(&(_, g, t)) = rows().find(|r| r.0.strip_prefix('%') == Some(p.key()))
        {
            return (g, t);
        }
        if self.is_assembly() || self.doc.parts.len() > 1 {
            ("Boxes", "Сборка")
        } else {
            ("box", "Деталь")
        }
    }
    pub(in crate::editor) fn solid_workspace(&mut self, ctx: &Context) {
        if self.sk_ui.was_sketch {
            self.sk_ui.was_sketch = false;
            self.sk_ui.close();
            self.sk_ui.projects = false;
            self.sk_ui.query.clear();
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.sk_ui.close();
            self.sk_ui.solid.command = false;
            if self.body_command() {self.cancel_body_command();}
        }
        self.step_window(ctx);
        self.view_window(ctx);
        self.tree_dialog(ctx);
        self.mate_window(ctx);
        self.solid_keys(ctx);
        self.solid_dialogs(ctx);
        let mut m = Metrics::new(ctx, self.sk_ui.ribbon_folded);
        let size = ctx.screen_rect().size();
        m.left = (size.x * 0.1712).clamp(210., 308.);
        m.right = (size.x * 0.22).clamp(290., 362.);
        let frame = || Frame::new().fill(ctx.colors().panel);
        TopBottomPanel::top("md-head")
            .frame(frame())
            .exact_height(m.head)
            .show(ctx, |ui| self.sketch_header(ui, m));
        TopBottomPanel::top("md-strip")
            .frame(frame())
            .exact_height(m.tabs + m.tools)
            .show(ctx, |ui| self.solid_strip(ui, m));
        TopBottomPanel::bottom("md-foot")
            .frame(frame())
            .exact_height(m.foot)
            .show(ctx, |ui| self.sketch_footer(ui, m));
        if self.history_ready() {
            self.history_bar(ctx);
            m.left = self.tree_width(m.left, ctx);
        } else {
            TopBottomPanel::bottom("md-time")
                .frame(frame())
                .exact_height(m.time)
                .show(ctx, |ui| self.solid_steps(ui, m));
        }
        if self.folder.is_some() {
            self.document_tabs(ctx);
        }
        let direct = self.sk_ui.solid.direct.is_some();
        let tools = direct || self.body_command()
            || self.pull.is_some()
            || self.model_tool.is_some()
            || self.controls.current.is_some()
            || self.controls.mirror.is_some()
            || self.nav.optics.is_some();
        let right = tools || self.sk_ui.solid.properties && !self.shell.hide_right;
        if self.sk_ui.projects {
            SidePanel::left("md-projects")
                .exact_width(m.left)
                .resizable(false)
                .frame(frame())
                .show(ctx, |ui| self.projects_pane(ui));
        }
        if !self.shell.hide_left && !(self.sk_ui.projects && (size.x < 1400. || right)) {
            SidePanel::left("md-tree")
                .exact_width(m.left)
                .resizable(false)
                .frame(frame())
                .show(ctx, |ui| {
                    if self.electronics_panel(ui) {return;}
                    if self.history_ready() {
                        Frame::new().inner_margin(13).show(ui, |ui| {
                            crate::editor::workspace::title(ui, "Дерево модели");
                            self.tree_contents(ui, false);
                        });
                    } else {
                        self.solid_tree(ui, m)
                    }
                });
        }
        if right {
            SidePanel::right("md-edit")
                .exact_width(m.right)
                .resizable(false)
                .frame(if direct {
                    frame()
                } else {
                    panel_frame(ctx, if m.small { 8 } else { 14 })
                })
                .show(ctx, |ui| {
                    if direct {
                        self.direct_panel(ui);
                    } else if self.body_command() {
                        self.body_command_panel(ui);
                    } else if self.nav.optics.is_some() {
                        self.optics_panel(ui);
                    } else if self.pull.is_some() {
                        self.pull_panel(ui);
                    } else if self.model_tool.is_some() {
                        self.model_panel(ui);
                    } else if let Some(i) = self.doc.selected
                        && (self.controls.current.is_some() || self.controls.mirror.is_some())
                    {
                        self.detail_panel(ui, i);
                    } else {
                        ui.horizontal(|ui| {
                            ui.heading("Свойства");
                            if ui.button("Закрыть").clicked() {
                                self.sk_ui.solid.properties = false;
                            }
                        });
                        ScrollArea::vertical().show(ui, |ui| self.inspector(ui));
                    }
                });
        }
        CentralPanel::default()
            .frame(frame().fill(ctx.colors().canvas))
            .show(ctx, |ui| {
                let r = ui.available_rect_before_wrap();
                if self.electronics_scene(ui,tools) {return;}
                if self.play_history_frame(ui, r) {
                    return;
                }
                self.solid_images(ui, r, false);
                self.scene(ui);
                self.solid_images(ui, r, true);
                self.assembly_marker(ui, r);
                self.direct_overlay(ui, r);
                self.solid_controls(ui, r, m, tools);
            });
    }
}
