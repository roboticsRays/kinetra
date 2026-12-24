//! Dedicated chrome for the two stages of sketch editing. Geometry and journal
//! mutations still go through Draft and Studio2.
use super::*;
mod bottom;
mod catalog;
mod palette;
pub(super) use palette::line_types;
mod panes;
mod ribbon;
mod toolbar;

pub(super) fn sketch_shortcut(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::M => "move", Key::I => "@measure", Key::L => "line",
        Key::R => "rectangle.two_point", Key::C => "circle.center",
        Key::D => "dimension", Key::F => "fillet", Key::O => "offset",
        Key::T => "trim", Key::P => "@project", _ => return None,
    })
}
mod scene;
mod symbols;
mod sketch_icons;
pub(in crate::editor) use sketch_icons::tool_icon;
pub(super) use sketch_icons::{inspector_title, method_hint};
mod solid_catalog;
mod solid;
use solid::*;
pub(in crate::editor) use solid::{ModelImage, MATERIALS};
use crate::editor::workspace::{self, WorkspaceMode::*};
use catalog::*;
use symbols::*;

#[derive(Default)]
pub(in crate::editor) struct State {
    pub(in crate::editor) classic: bool,
    solid: Solid,
    menu: Option<(&'static str, Pos2)>,
    sub: Option<(&'static str, Pos2)>,
    hidden: [bool; 6],
    folded: [bool; 4],
    query: String,
    filter: bool,
    projects: bool,
    ribbon_folded: bool,
    toolbar: toolbar::Toolbar,
    details: &'static str,
    playing: bool,
    last_tick: f64,
    pan: bool,
    hide_axes: bool,
    hide_sketch: bool,
    hide_plane: [bool; 3],
    was_sketch: bool,
    pub(in crate::editor) face_picker: scene::FacePicker,
    previous: String,
    confirm: bool,
}
impl State {
    pub(in crate::editor) fn start_planes(&mut self, empty: bool) {
        self.projects = empty;
        self.hide_axes = false;
        self.hide_plane = [false; 3];
        self.filter = false;
        self.query.clear();
        self.close();
    }

    pub(in crate::editor) fn popup(&self) -> bool {
        self.menu.is_some() || self.confirm || self.toolbar.is_open()
    }
    pub(in crate::editor) fn close(&mut self) {
        self.menu = None;
        self.sub = None;
    }
    fn toggle(&mut self, key: &'static str, at: Pos2) {
        if self.menu.is_some_and(|(k, _)| k == key) {
            self.close()
        } else {
            self.menu = Some((key, at));
            self.sub = None;
        }
    }
}

pub(in crate::editor) fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    crate::editor::drawing::install_fonts(&mut fonts);
    let dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/Windows".into())
        .join("Fonts");
    for (name, file) in [
        ("cad-normal", "segoeui.ttf"),
        ("cad-medium", "seguisb.ttf"),
        ("cad-bold", "segoeuib.ttf"),
    ] {
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            fallback.insert(0, name.into());
        }
        fonts
            .families
            .insert(FontFamily::Name(name.into()), fallback);
    }
    ctx.set_fonts(fonts);
}
#[derive(Clone, Copy)]
struct Metrics {
    left: f32,
    right: f32,
    head: f32,
    tabs: f32,
    tools: f32,
    foot: f32,
    time: f32,
    small: bool,
}
impl Metrics {
    fn new(ctx: &Context, fold: bool) -> Self {
        let size = ctx.screen_rect().size();
        let small = size.y < 790.;
        let left = (size.x * 0.165).clamp(195., 268.);
        let right = (size.x * 0.215).clamp(256., 306.);
        let (head, tabs, tools, foot, time) = if small {
            (42., 26., 56., 34., 28.)
        } else if size.y < 940. {
            (54., 31., 70., 44., 36.)
        } else {
            (68., 37., 83., 55., 46.)
        };
        Self {
            left,
            right,
            head,
            tabs,
            tools: if fold { 0. } else { tools },
            foot,
            time,
            small,
        }
    }
}
impl Editor {
    fn pen(&self) -> Option<&Studio2> {
        self.draft.as_ref()?.studio.as_deref()
    }
    fn pen_mut(&mut self) -> Option<&mut Studio2> {
        self.draft.as_mut()?.studio.as_deref_mut()
    }
    fn active_name(&self) -> String {
        if let Some(name) = self.doc.views.tree.labels.get("root") {return name.clone();}
        if self.path.is_empty() {
            "Без названия".into()
        } else {
            stem(&self.path).to_owned()
        }
    }
    fn ready_to_finish(&self) -> bool {
        let Some(d) = self.draft.as_ref() else {
            return false;
        };
        let Some(a) = self.pen() else {
            return false;
        };
        let linked = d
            .index
            .and_then(|i| self.doc.parts.get(i))
            .is_some_and(|part| {
                d.on_face
                    .as_ref()
                    .is_none_or(|f| f.slot < part.spec.features.len())
            });
        if a.tool.starts_with("spline") && needed(&a.tool) == usize::MAX && a.xy.len() >= 2 {
            true
        } else if linked {
            d.closed
        } else {
            !a.scene.lines.is_empty() || a.scene.points.iter().any(|pt| pt.0 != "origin")
        }
    }
    fn can_step(&self, forward: bool) -> bool {
        if let Some(d) = &self.draft {
            if forward {
                !d.future.is_empty()
            } else {
                !d.past.is_empty() || d.pending.as_ref().is_some_and(|s| s.spec != d.spec)
            }
        } else if forward {
            !self.redo.is_empty()
        } else {
            !self.undo.is_empty()
        }
    }
    fn available(&self, key: &str) -> bool {
        let sketch = self.draft.is_some();
        if key.starts_with('%') || key.starts_with(">%") { return !sketch; }
        match key {
            "" | "-" => false,
            "$finish" => self.ready_to_finish(),
            "$undo" => self.can_step(false),
            "$redo" => self.can_step(true),
            "$new" | "$open" | "$open_folder" | "$reveal" | "$sketch" | "$config" | "$components" | "$assembly" => !sketch,
            "$extrude" | "$loft" | "$revolve" => !sketch && !self.doc.sketches.is_empty(),
            "$round" | "$bevel" | "$press_pull" | "$move" | "$split_body" => {
                !sketch && self.doc.selected.is_some()
            }
            "$orbit" | "$filters" | "$search" | "$clear" | "$discard" | "$history" | "$right" | "$toolbar" => {
                sketch
            }
            "$params" | "$navigator" | "$fit" | "$save" | "$normal" | "$left" | "$about" | "$team_help" | "$parameter_help" | "$assembly_help" | "$updates"
            | "$grid" | "$home" | "$drawing" | "$code" | "$simulate" | "$model" => true,
            k if k.starts_with("$step") || k.starts_with("$zoom") => sketch,
            k if k.starts_with('>') => sketch,
            "@measure" => sketch,
            "@intersect" => {
                sketch
                    && !self.doc.parts.is_empty()
                    && self.draft.as_ref().is_some_and(|d| d.on_face.is_none())
            }
            _ => {
                sketch
                    && GROUPS
                        .iter()
                        .any(|(_, items)| items.iter().any(|v| v.0 == key))
            }
        }
    }
    fn reveal(&mut self, tab: &'static str) {
        self.shell.hide_right = false;
        self.sk_ui.details = tab;
    }
    fn select_plane(&mut self, i: usize) {
        self.plane = i;
        self.face = None;
        self.sk_ui.hide_plane[i] = false;
        self.create_sketch();
        self.sk_ui.projects = false;
        self.sk_ui.close();
    }
    pub(in crate::editor) fn start_plane_sketch(&mut self, name: &str) {
        if self.draft.is_some() {
            return;
        }
        let Some((_, frame)) = self.doc.datum_planes().find(|(n, _)| *n == name) else {
            self.message = format!("Плоскость «{name}» недоступна на этом шаге построения");
            return;
        };
        self.face = None;
        self.nav.hit = None;
        self.create_sketch();
        if let Some(d) = &mut self.draft {
            d.spec.mount = Some(frame);
            d.support_name = Some(name.into());
        }
        self.sk_ui.projects = false;
        self.sk_ui.close();
    }
    fn sk_command(&mut self, key: &'static str) {
        if !self.available(key) {
            return;
        }
        self.sk_ui.close();
        match key {
            k if k.starts_with('%') => self.solid_action(&k[1..]),
            "$finish" => self.finish_sketch(),
            "$discard" => self.sk_ui.confirm = true,
            "$toolbar" => self.sk_ui.toolbar.open(0),
            "$save" => {
                if self.draft.is_some() {
                    self.recovery.prompt = true;
                } else {
                    self.io(1)
                }
            }
            "$new" => self.new_form(),
            "$open" => self.open_form(),
            #[cfg(windows)]
            "$open_folder" => self.open_project_folder(),
            #[cfg(windows)]
            "$reveal" => self.show_in_explorer(),
            "$search" => {
                if let Some(a) = self.pen_mut() {
                    a.search.open()
                }
            }
            "$about" => self.shell.about = true,
            "$team_help" => self.shell.guide.team(),
            "$parameter_help" => self.shell.guide.parameters(),
            "$assembly_help" => self.shell.guide.assembly(),
            "$updates" => {
                self.shell.about = true;
                self.shell.updates.check();
            }
            "$left" => self.shell.hide_left ^= true,
            "$right" => self.shell.hide_right ^= true,
            "$home" => self.navigate(Home),
            "$code" => self.navigate(Code),
            "$simulate" => self.navigate(Sim),
            "$model" => self.navigate(Model),
            "$drawing" => self.navigate(Drawing),
            "$undo" | "$redo" => self.rewind_ui(key == "$redo"),
            "$grid" => {
                if let Some(d) = &mut self.draft {
                    if let (Some(a), Some(b)) = (&mut d.studio, &mut d.spec.book) {
                        a.one(b, "options", json!({"grid":a.scene.view.hide_grid}));
                    }
                } else {
                    self.nav.grid ^= true;
                }
            }
            "$fit" | "$normal" => {
                if let Some(d) = &mut self.draft {
                    if let Some(a) = &mut d.studio {
                        a.forms.orbit = false;
                    }
                    d.fit()
                } else {
                    self.camera = Default::default();
                }
            }
            "$orbit" => {
                if let Some(a) = self.pen_mut() {
                    a.forms.orbit ^= true
                }
            }
            "$clear" => {
                if let Some(a) = self.pen_mut() {
                    a.picks.clear();
                    a.clear_selection_state();
                    a.change_preview = None;
                }
            }
            "$filters" | "$history" => self.reveal(key),
            "$navigator" => self.shell.hide_left = false,
            "$params" => {
                if self.draft.is_some() {
                    self.reveal(key)
                } else {
                    self.parameter_panel = Some(self.doc.variables.clone());
                }
            }
            "$config" => self.open_configuration("config", None),
            "$components" => self.project.table = true,
            "$assembly" => {
                self.cancel_model_tool();
                self.assembly.open = true;
            }
            "$sketch" => self.choose_plane(),
            "$extrude" => self.begin_pull(None),
            "$round" | "$bevel" => self.begin_finish(key == "$round"),
            "$revolve" | "$press_pull" | "$split_body" | "$loft" | "$move" => {
                self.last_action = Some(&key[1..]);
                self.repeat_model();
            }
            k if k.starts_with("$step") => {
                if let Some(d) = &mut self.draft {
                    d.grid = k[5..].parse().unwrap_or(5.);
                }
            }
            k if k.starts_with("$zoom") => {
                if let Some(d) = &mut self.draft {
                    d.zoom = k[5..].parse::<f32>().unwrap_or(100.) * 0.04;
                }
            }
            _ => {
                self.sk_ui.pan = false;
                self.sk_ui.hide_sketch = false;
                self.reveal("");
                if let Some(a) = self.pen_mut() {
                    a.request_tool(key);
                    if key == "@select" {
                        a.picks.clear();
                    }
                    a.tab = GROUPS
                        .iter()
                        .position(|g| g.1.iter().any(|e| e.0 == key))
                        .unwrap_or(0);
                }
            }
        }
    }
    fn sketch_dialogs(&mut self, ctx: &Context) {
        if self.sk_ui.toolbar.is_open() {
            self.sk_ui.toolbar.dialog(ctx);
            return;
        }
        if self.sk_ui.confirm {
            Modal::new(Id::new("discard-draft")).show(ctx, |ui| {
                ui.heading("Отменить редактирование эскиза?");
                ui.label("Несохранённые изменения эскиза будут потеряны.");
                ui.horizontal(|ui| {
                    if ui.button("Продолжить работу").clicked() {
                        self.sk_ui.confirm = false;
                    }
                    if ui.button("Отменить эскиз").clicked() {
                        self.sk_ui.confirm = false;
                        self.draft = None;
                        self.message.clear();
                    }
                });
            });
        }
        let Some(d) = &mut self.draft else {
            return;
        };
        if let (Some(a), Some(b)) = (&mut d.studio, &mut d.spec.book) {
            a.command_search(ctx, b);
            if let Some(xyz) = a.orbit_point.take() {
                a.point_xyz(b, xyz);
            }
            if let Some(key) = a.queued_tool.clone() {
                Modal::new(Id::new("unfinished_tool")).show(ctx, |ui| {
                    ui.heading("Команда не завершена");
                    ui.label(format!("{} · введено точек {}", label(&a.tool), a.xy.len()));
                    if ui.button("Продолжить").clicked() {
                        a.queued_tool = None;
                    }
                    if ui.button("Отбросить незавершённое").clicked() {
                        a.choose(&key);
                    }
                });
            }
            if std::mem::take(&mut a.palette.reopen) {
                self.shell.hide_right = false;
            }
            a.check_constraint(b);
        }
    }
    pub(in crate::editor) fn sketch_workspace(&mut self, ctx: &Context) {
        let sketch = self.draft.is_some();
        if self.sk_ui.was_sketch != sketch {
            self.sk_ui.was_sketch = sketch;
            self.sk_ui.toolbar.cancel();
            self.sk_ui.close();
            self.sk_ui.details = "";
            self.sk_ui.pan = false;
            self.sk_ui.hide_sketch = false;
            self.sk_ui.playing = false;
            self.sk_ui.confirm = false;
            self.sk_ui.query.clear();
            if sketch {
                self.sk_ui.projects = false;
                if self.message.starts_with("Выберите плоскость эскиза") {
                    self.message.clear();
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.sk_ui.close();
            self.sk_ui.pan = false;
            self.sk_ui.confirm = false;
            self.sk_ui.details = "";
        }
        if let Some(a) = self.pen() {
            if self.sk_ui.previous != a.tool {
                self.sk_ui.previous = a.tool.clone();
                self.sk_ui.details = "";
                self.sk_ui.hide_sketch = false;
            }
        }
        let m = Metrics::new(ctx, self.sk_ui.ribbon_folded);
        self.sketch_dialogs(ctx);
        // P and the ribbon use the same preview, including with a collapsed palette.
        if let Some(d) = &mut self.draft
            && let Some(a) = &mut d.studio
            && a.tool == "@intersect" && d.on_face.is_none()
            && a.projections.is_empty() && a.report.is_empty()
            && let Err(e)=a.project(&self.doc,d.spec.plane,d.on_face.as_ref())
        {
            a.report=e.to_string();
        }
        let frame = || Frame::new().fill(ctx.colors().panel);
        TopBottomPanel::top("sk-head")
            .frame(frame())
            .exact_height(m.head)
            .show(ctx, |ui| self.sketch_header(ui, m));
        TopBottomPanel::top("sk-ribbon")
            .frame(frame())
            .exact_height(m.tabs + m.tools)
            .show(ctx, |ui| self.sketch_ribbon(ui, m));
        TopBottomPanel::bottom("sk-foot")
            .frame(frame())
            .exact_height(m.foot)
            .show(ctx, |ui| self.sketch_footer(ui, m));
        TopBottomPanel::bottom("sk-history")
            .frame(frame())
            .exact_height(m.time)
            .show(ctx, |ui| self.sketch_timeline(ui, m));
        let projects = self.sk_ui.projects;
        if projects {
            SidePanel::left("sk-projects")
                .exact_width((ctx.screen_rect().width() * 0.2).clamp(235., 322.))
                .resizable(false)
                .frame(frame().fill(ctx.colors().pair(Color32::from_rgb(251, 252, 255), ctx.colors().wash)))
                .show(ctx, |ui| self.projects_pane(ui));
        }
        if !self.shell.hide_left && !(projects && ctx.screen_rect().width() < 1200.) {
            SidePanel::left("sk-tree")
                .exact_width(m.left)
                .resizable(false)
                .frame(frame())
                .show(ctx, |ui| self.design_tree(ui, m));
        }
        if sketch && !self.shell.hide_right && !(projects && ctx.screen_rect().width() < 1000.) {
            SidePanel::right("sk-palette")
                .exact_width(m.right)
                .resizable(false)
                .frame(frame())
                .show(ctx, |ui| self.sketch_palette(ui, m));
        }
        CentralPanel::default()
            .frame(frame().fill(ctx.colors().pair(WHITE, ctx.colors().canvas)))
            .show(ctx, |ui| self.design_canvas(ui));
        if self.draft.is_none() && !self.picking_plane {
            self.sk_ui.close();
            self.sk_ui.was_sketch = false;
            ctx.request_repaint();
        }
    }
}
