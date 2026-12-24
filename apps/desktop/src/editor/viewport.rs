mod analysis;
mod appearance;
pub(super) use appearance::ResolvedFinish;
mod browser;
mod capture;
mod deletion;
mod menus;
pub(super) use menus::local_double_click;
mod history;
mod optics;
mod picking;
mod production;
mod review;
mod selection;
mod sets;
pub(in crate::editor) use selection::PickFilter;
mod workbench;
use super::*;
use crate::view::{Ground, Lens, Projection, Style};
pub(in crate::editor) use picking::Hit;

// Screen-space patch and label from the current frame. The support itself
// always uses the construction plane's geometric origin, not its display centre.
pub(in crate::editor) struct PlanePatch {
    pub name: String,
    pub corners: [Pos2; 4],
    pub label: Option<Rect>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Views {
    // When every copy is suppressed the pattern stays editable without any dummy solids.
    #[serde(default,skip_serializing_if="std::collections::BTreeMap::is_empty")]
    pub(in crate::editor) empty_patterns: std::collections::BTreeMap<u64,model3::arrays::Definition>,
    #[serde(default,skip_serializing_if="assembly::Mechanism::empty")]
    pub(in crate::editor) mechanism: assembly::Mechanism,
    #[serde(default, skip_serializing_if="Vec::is_empty")]
    pub(in crate::editor) meshes: Vec<exchange::Stl>,
    #[serde(default, skip_serializing_if="firmware::Rack::empty")]
    pub(in crate::editor) modules: firmware::Rack,
    #[serde(default,skip_serializing_if="model_tree::Settings::empty")]
    pub(in crate::editor) tree: model_tree::Settings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::editor) images: Vec<atelier::workbench::ModelImage>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(in crate::editor) materials: std::collections::BTreeMap<u64, (String, f64)>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(in crate::editor) material_library: std::collections::BTreeMap<String, (f64, [u8; 3])>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) configs: Option<solidcraft_engine::doc::config::ConfigTable>,
    #[serde(default, skip_serializing_if = "atelier::configurations::Aspects::empty")]
    pub(super) aspects: atelier::configurations::Aspects,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) supports: std::collections::BTreeMap<u64, String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) production: std::collections::BTreeMap<u64, production::Settings>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) finishes: std::collections::BTreeMap<u64, appearance::Coat>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(super) local_edits: std::collections::BTreeSet<u64>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) items: std::collections::BTreeMap<u64, (u32, bool)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) paused_order: Vec<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) sequence: Vec<[u64; 2]>,
    #[serde(default, skip_serializing_if = "atelier::Build::is_empty")]
    pub(super) build: atelier::Build,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    nodes: Vec<workbench::Node>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    parked_nodes: Vec<workbench::Node>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    cuts: std::collections::BTreeMap<String, (usize, f32, bool)>,
    home: Option<Camera>,
    #[serde(default)]
    axes: Option<[[i8; 3]; 3]>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    frame_origin:Option<[f64;3]>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    frame_dirs:Option<[[f64;3];3]>,
    #[serde(default)]
    notes: Vec<review::Note>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "sets::read_sets"
    )]
    sets: Vec<sets::SavedSet>,
    named: std::collections::BTreeMap<String, Camera>,
}
impl Views {
    pub(super) fn uses_output(&self, id: u64) -> bool {
        self.items.get(&id).is_some_and(|entry| entry.1)
            || self.production.contains_key(&id)
            || self.finishes.contains_key(&id)
            || self.local_edits.contains(&id)
            || self.notes.iter().any(|entry| entry.body() == id)
            || self.set_uses(id)
    }
    pub(super) fn needs_v13(&self) -> bool {
        !self.nodes.is_empty() || !self.parked_nodes.is_empty() || !self.cuts.is_empty()
    }
    pub(super) fn is_empty(&self) -> bool {
        self.meshes.is_empty()
            && self.modules.empty()
            && self.mechanism.empty()
            && self.tree.empty()
            && self.images.is_empty()
            && self.materials.is_empty()
            && self.material_library.is_empty()
            && self.configs.is_none()
            && self.aspects.empty()
            && self.supports.is_empty()
            && self.production.is_empty()
            && self.finishes.is_empty()
            && self.local_edits.is_empty()
            && self.items.is_empty()
            && self.build.is_empty()
            && self.sequence.is_empty()
            && self.paused_order.is_empty()
            && !self.needs_v13()
            && self.axes.is_none() && self.frame_origin.is_none() && self.frame_dirs.is_none()
            && self.notes.is_empty()
            && self.home.is_none()
            && self.named.is_empty()
            && self.sets.is_empty()
    }
    pub(super) fn validate(&self) -> Result<()> {
        self.modules.validate()?;
        exchange::validate(&self.meshes)?;
        if self.images.len() > 12
            || self.images.iter().any(|img| !img.valid())
            || self.materials.len() > 100
            || self.materials.iter().any(|(id, (name, rho))| {
                *id == 0 || name.len() > 120 || !rho.is_finite() || !(0.01..=50000.).contains(rho)
            })
        {
            return Err("Проверьте изображения и материалы".into());
        }
        if self.material_library.len() > 100
            || self.material_library.iter().any(|(name, (rho, _))| {
                name.trim().is_empty() || name.len() > 120 || !(0.01..=50000.).contains(rho)
            })
        {
            return Err("Проверьте название и плотность материала в библиотеке".into());
        }
        self.validate_node_list()?;
        self.validate_sets()?;
        self.validate_finishes()?;
        self.validate_production()?;
        if self.supports.len() > 100
            || self
                .supports
                .iter()
                .any(|(&id, name)| id == 0 || name.trim().is_empty() || name.len() > 160)
            || self.local_edits.len() > 100
            || self.local_edits.contains(&0)
            || self.items.len() > 100
            || self
                .items
                .iter()
                .any(|(&id, &(n, _))| id == 0 || !(1..=999999).contains(&n))
            || self.sequence.len() > 12800
            || self.paused_order.len() > 100
            || self.paused_order.contains(&0)
            || self
                .paused_order
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != self.paused_order.len()
            || self.cuts.len() > 100
            || self.cuts.iter().any(|(n, (i, t, _))| {
                n.trim().is_empty() || n.chars().count() > 80 || *i >= 3 || !(0.0..=1.0).contains(t)
            })
            || self.notes.len() > 200
            || self.notes.iter().any(|note| !note.valid())
            || self.frame_origin.is_some_and(|p|p.iter().any(|v|!v.is_finite()||v.abs()>1e6))
            || self.frame_dirs.is_some_and(|b|!valid_basis(b))
            || self.axes.is_some_and(|axes| {
                axes.iter()
                    .any(|v| v.iter().map(|x| x.unsigned_abs() as usize).sum::<usize>() != 1)
                    || cross(axes[0], axes[1]) != axes[2]
            })
            || self.named.len() > 100
            || self
                .named
                .keys()
                .any(|k| k.trim().is_empty() || k.chars().count() > 80)
            || self
                .named
                .values()
                .chain(self.home.iter())
                .any(|c| !c.valid())
        {
            return Err("Проверьте параметры именованных видов".into());
        }
        Ok(())
    }
    fn save(&mut self, old: Option<&str>, name: &str, cam: Camera) -> Result<()> {
        let name = name.trim();
        if self.named.contains_key(name) && Some(name) != old {
            return Err("Вид с таким именем уже есть".into());
        }
        let mut next = self.clone();
        if let Some(key) = old {
            let value = next.named.remove(key).ok_or("Вид больше не существует")?;
            next.named.insert(name.into(), value);
        } else {
            next.named.insert(name.into(), cam);
        }
        next.validate()?;
        *self = next;
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Drag {
    Idle,
    #[default]
    Orbit,
    Pan,
    Zoom,
}
pub(super) struct Navigation {
    browser: browser::Browser,
    paint: appearance::Panel,
    analysis: analysis::Panel,
    production: production::Panel,
    work: workbench::Work,
    pub(super) optics: Option<optics::Settings>,
    cut_name: String,
    drag: Drag,
    motion: Option<Drag>,
    last_hover: Option<Pos2>,
    context_pos: Option<Pos2>,
    pub(super) scene_frame: Option<(Rect, f32)>,
    pub(super) surround: u8,
    pub(super) pick_others: bool,
    angle: f32,
    pub(super) grid: bool,
    pub(super) compact: bool,
    pub(super) fast: bool,
    pub(super) motion_until: f64,
    pub(super) fold: bool,
    pub(super) compass: bool,
    pub(super) filter: PickFilter,
    pub(super) look: bool,
    pub(super) navigator: bool,
    pub(super) axes_widget: bool,
    pub(super) toolbar: bool,
    pub(super) history: bool,
    pub(super) build_mode: bool,
    axes: bool,
    angles: bool,
    ruler: bool,
    spin: bool,
    open: bool,
    name: String,
    rename: Option<String>,
    measure: bool,
    error: String,
    spin_time: f64,
    pub(super) picks: Option<Vec<usize>>,
    pub(super) candidates: Vec<Hit>,
    pub(super) hit: Option<Hit>,
    mark: Option<[f64; 3]>,
    pub(super) reference: Option<extrusion::Frame>,
    set_name: String,
    editing_set: Option<String>,
    capture: capture::Capture,
    review: review::Panel,
    placement: history::Placement,
    playback: Option<history::Playback>,
    play: bool,
    last_step: f64,
    plane_size: f32,
    library: bool,
}
impl Default for Navigation {
    fn default() -> Self {
        Self {
            browser: Default::default(),
            paint: Default::default(),
            analysis: Default::default(),
            production: Default::default(),
            work: Default::default(),
            optics: None,
            cut_name: String::new(),
            drag: Drag::Orbit,
            motion: None,
            last_hover: None,
            context_pos: None,
            scene_frame: None,
            surround: 0,
            pick_others: false,
            angle: 15.,
            grid: true,
            compact: false,
            fast: false,
            motion_until: 0.,
            fold: false,
            compass: true,
            filter: PickFilter::Face,
            look: false,
            navigator: true,
            axes_widget: false,
            toolbar: true,
            history: false,
            build_mode: false,
            axes: false,
            angles: false,
            ruler: false,
            spin: false,
            open: false,
            name: String::new(),
            rename: None,
            measure: false,
            error: String::new(),
            spin_time: 0.,
            picks: None,
            candidates: vec![],
            hit: None,
            mark: None,
            reference: None,
            set_name: String::new(),
            editing_set: None,
            capture: Default::default(),
            review: Default::default(),
            placement: Default::default(),
            playback: None,
            play: false,
            last_step: 0.,
            plane_size: 1.,
            library: false,
        }
    }
}
impl Navigation {
    pub(super) fn reset_selection(&mut self) {
        self.review.reset_selection();
        self.playback = None;
        self.browser.hidden_at.clear();
        self.candidates.clear();
        self.context_pos = None;
        self.hit = None;
        self.mark = None;
        self.picks = None;
        self.reference = None;
        self.editing_set = None;
        self.set_name.clear();
    }
    pub(super) fn pick(&mut self, old: Option<usize>, i: usize, ctrl: bool) {
        if ctrl {
            let group = self.picks.get_or_insert_with(|| old.into_iter().collect());
            if group.contains(&i) {
                group.retain(|v| *v != i)
            } else {
                group.push(i)
            }
        } else {
            self.picks = None
        }
    }
    pub(super) fn plane_scale(&self) -> f32 {
        self.plane_size
    }
    pub(super) fn switch_document(&mut self) {
        // Keep workspace settings, never the displayed document or its clock.
        *self = Self {
            placement: std::mem::take(&mut self.placement),
            history: self.history,
            fold: self.fold,
            compact: self.compact,
            ..Default::default()
        };
    }
    pub(super) fn escape(&mut self) {
        self.playback = None;
        self.work.open = false;
        self.play = false;
        self.review.close();
        self.library = false;
        self.spin = false;
        self.look = false;
        self.drag = Drag::Idle;
        self.motion = None;
        self.last_hover = None;
        self.hit = None;
        self.mark = None;
        self.open = false;
        self.measure = false;
    }
}
fn cross(a: [i8; 3], b: [i8; 3]) -> [i8; 3] {
    std::array::from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}
fn planes(a: extrusion::Frame, b: extrusion::Frame) -> (f64, Option<f64>) {
    let dot = (0..3)
        .map(|i| a[2][i] * b[2][i])
        .sum::<f64>()
        .clamp(-1., 1.);
    let gap = (dot.abs() > 1. - 1e-10).then(|| {
        (0..3)
            .map(|i| (a[3][i] - b[3][i]) * a[2][i])
            .sum::<f64>()
            .abs()
    });
    (dot.acos().to_degrees(), gap)
}
const VIEWS: [(&str, f32, f32); 7] = {
    use std::f32::consts::{FRAC_PI_2 as Q, FRAC_PI_4, PI};
    [
        ("Спереди", 0., Q),
        ("Сзади", PI, Q),
        ("Слева", Q, Q),
        ("Справа", -Q, Q),
        ("Сверху", 0., 0.),
        ("Снизу", 0., PI),
        ("Изометрия", -FRAC_PI_4, 0.9553166),
    ]
};
fn set_drag(ui: &mut Ui, nav: &mut Navigation) {
    for (mode, label, tip) in [
        (Drag::Orbit, "Орбита", "Поворот вокруг модели"),
        (Drag::Pan, "Сдвиг", "Панорамирование · также средняя кнопка"),
        (Drag::Zoom, "Масштаб", "Потяните вверх или вниз"),
    ] {
        if ui
            .selectable_label(nav.drag == mode, label)
            .on_hover_text(tip)
            .clicked()
        {
            nav.drag = if nav.drag == mode { Drag::Idle } else { mode };
            nav.motion = None;
            nav.last_hover = None;
            nav.spin = false;
        }
    }
}

impl Editor {
    pub(in crate::editor) fn selected_bodies(&self) -> Vec<usize> {
        self.nav
            .picks
            .clone()
            .unwrap_or_else(|| self.doc.selected.into_iter().collect())
            .into_iter()
            .filter(|&i| {
                i < self.doc.parts.len()
                    && !self.doc.hidden.contains(&i)
                    && (!self.solo || self.doc.selected == Some(i))
            })
            .collect()
    }
    pub(in crate::editor) fn pick_group(&mut self, ids: Vec<usize>) {
        self.texture = None;
        self.face = None;
        self.nav.hit = None;
        if let Some(i) = ids.first() {
            self.doc.selected = Some(*i)
        }
        self.message = format!("Выбрано тел · {}", ids.len());
        self.nav.picks = Some(ids);
    }
    fn select_visible(&mut self, invert: bool) {
        let now = self.selected_bodies();
        let ids = (0..self.doc.parts.len())
            .filter(|i| {
                !self.doc.hidden.contains(i)
                    && (!self.solo || Some(*i) == self.doc.selected)
                    && (!invert || !now.contains(i))
            })
            .collect();
        self.pick_group(ids);
    }
    fn sets_menu(&mut self, ui: &mut Ui) {
        self.filter_menu(ui);
        let active = self.selected_bodies();
        ui.label(format!("Выбрано тел · {}    Ctrl + щелчок", active.len()));
        if ui.button("Выбрать все видимые    Ctrl+A").clicked() {
            self.select_visible(false);
        }
        if ui.button("Инвертировать").clicked() {
            self.select_visible(true);
        }
        if ui.button("Снять выделение").clicked() {
            self.clear_model_selection();
        }
        ui.separator();
        self.similar_look_button(ui);
        self.named_sets_menu(ui);
    }
    fn orient(&mut self, top: bool) {
        let dir = self.camera.project_axes().map(|p| p[2]);
        let axis = (0..3)
            .max_by(|&i, &j| dir[i].abs().total_cmp(&dir[j].abs()))
            .unwrap();
        let mut v = [0i8; 3];
        v[axis] = if dir[axis] > 0. { 1 } else { -1 };
        let [_, mut y, mut z] = self
            .doc
            .views
            .axes
            .unwrap_or([[1, 0, 0], [0, 1, 0], [0, 0, 1]]);
        if top {
            if y[axis] != 0 {
                y = z.map(|x| -x)
            }
            z = v;
        } else {
            if z[axis] != 0 {
                z = y
            }
            y = v.map(|x| -x);
        }
        let mut d = self.doc.clone();
        d.views.frame_dirs=None;
        d.views.axes = Some([cross(y, z), y, z]);
        self.change(d);
    }
    pub(super) fn standard_view(&mut self, i: usize, yaw: f32, tilt: f32) {
        self.nav.spin = false;
        self.camera = self.camera.turned(yaw, tilt);
        if self.doc.views.axes.is_some() || self.doc.views.frame_dirs.is_some() {
            let b=self.doc.local_frame().1;
            let dir = self.camera.project_axes().map(|v| v[2]);
            let n = std::array::from_fn(|j| (0..3).map(|k| dir[k] * b[k][j] as f32).sum());
            self.camera.look(n);
            let up = match i {
                4 => b[1],
                5 => b[1].map(|v| -v),
                _ => b[2],
            };
            let [x, y, _] = self.camera.project(up.map(|v| v as f32));
            self.camera.roll = -x.atan2(-y);
        }
    }
    pub(in crate::editor) fn can_drag_component(&self) -> bool {
        self.edit_owner().is_none() && matches!(self.nav.drag, Drag::Idle | Drag::Orbit)
            && self.nav.motion.is_none()
            && self.nav.playback.is_none()
            && !self.nav.spin
            && !self.nav.look
            && !self.nav.measure
            && self.nav.optics.is_none()
    }
    pub(in crate::editor) fn set_pan(&mut self, pan:bool){self.nav.drag=if pan{Drag::Pan}else{Drag::Orbit};}
    pub(super) fn go_home(&mut self) {
        self.nav.spin = false;
        self.camera = if let Some(camera) = self.doc.views.home {
            camera
        } else {
            Camera {
                style: self.camera.style,
                lens: self.camera.lens,
                focal_mm: self.camera.focal_mm,
                occlusion: self.camera.occlusion,
                ground: self.camera.ground,
                section: self.camera.section,
                ..Default::default()
            }
        };
    }
    pub(in crate::editor) fn scene_projection(&self, r: Rect) -> Option<Projection> {
        self.projection_with_camera(r, self.camera)
    }
    fn projection_with_camera(&self, r: Rect, camera: Camera) -> Option<Projection> {
        let only = if self.solo && !self.has_neighbors() {
            self.doc.selected
        } else {
            None
        };
        self.doc.body_projection(r, camera, only)
    }
}
impl Document {
    pub(in crate::editor) fn body_projection(
        &self,
        r: Rect,
        camera: Camera,
        only: Option<usize>,
    ) -> Option<Projection> {
        let (lo, hi) = self.body_bounds(only)?;
        Some(Projection::new(
            Camera {
                zoom: camera.zoom * 1.14,
                ..camera
            },
            [r.width(), r.height()],
            lo,
            hi,
        ))
    }
    pub(in crate::editor) fn body_bounds(&self, only: Option<usize>) -> Option<([f32;3], [f32;3])> {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for (i, p) in self.parts.iter().enumerate() {
            if self.hidden.contains(&i) || only.is_some_and(|k| k != i) {
                continue;
            }
            let (min, max) = p.mesh_bounds_3d();
            for j in 0..3 {
                lo[j] = lo[j].min(min[j]);
                hi[j] = hi[j].max(max[j]);
            }
        }
        if only.is_none() {
            self.views.modules.extend_bounds(&mut lo, &mut hi);
            for source in self.visible_stls() {
                source.extend_bounds(&mut lo, &mut hi);
            }
        }
        lo[0].is_finite().then_some((lo, hi))
    }
}
impl Editor {
    pub(super) fn scene_grid(&self, p: &Painter, r: Rect) {
        let palette = p.colors();
        if self.pull.is_some() || self.doc.parts.is_empty() {
            floor_grid(p, r, self.camera);
            return;
        }
        let Some(proj) = self.scene_projection(r) else {
            return;
        };
        if self.camera.tilt.cos().abs() < 0.12 {
            return;
        }
        let unit = 10f32.powf((34. / proj.scale).log10().floor());
        let step = unit
            * if proj.scale * unit >= 16. {
                2.
            } else if proj.scale * unit >= 6.8 {
                5.
            } else {
                10.
            };
        let [cx, cy, _] = proj.center;
        let z = self
            .doc
            .parts
            .iter()
            .enumerate()
            .filter(|(i, _)| self.in_scene(*i))
            .map(|(_, p)| p.mesh_bounds_3d().0[2])
            .fold(f32::INFINITY, f32::min);
        let point = |i: i32, j: i32| {
            let [x, y, _] = proj.point([
                ((cx / step).round() + i as f32) * step,
                ((cy / step).round() + j as f32) * step,
                z,
            ]);
            r.min + vec2(x, y)
        };
        let n = ((r.size().length()
            + Vec2::from(self.camera.pan).length() * r.width().min(r.height()))
            * 1.6
            / (step * proj.scale))
            .ceil()
            .min(160.) as i32;
        for i in -n..=n {
            for line in [[point(i, -n), point(i, n)], [point(-n, i), point(n, i)]] {
                p.line_segment(
                    line,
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
    pub(super) fn has_neighbors(&self) -> bool {
        self.solo && self.nav.surround != 0
    }
    pub(super) fn in_scene(&self, i: usize) -> bool {
        !self.editing_pattern().is_some_and(|id| self.doc.parts[i].spec.array_link().is_some_and(|a|a.owner==id))
            && (!self.doc.hidden.contains(&i) || self.lattice_source(i))
            && (!self.solo || self.has_neighbors() || Some(i) == self.doc.selected)
    }
    pub(super) fn normal_view(&mut self) {
        let focus = self
            .selected_surface()
            .and_then(|h| Some((h.point.map(|a| a as f32), h.normal?.map(|a| a as f32))))
            .or_else(|| {
                let i = self.doc.selected?;
                let local = self.face.as_ref()?;
                let world = Support::pick(&self.doc.parts.get(i)?.mesh, local.id).ok()?;
                let point = world.frame[3].map(|v| v as f32);
                Some((point, world.frame[2].map(|x| x as f32)))
            });
        if let Some((point, dir)) = focus {
            self.focus_normal(point, dir);
        } else {
            self.nav.look = true;
            self.nav.filter = PickFilter::Face;
            self.message = "Укажите точку на грани для вида по нормали".into();
        }
    }

    pub(super) fn focus_normal(&mut self, point: [f32; 3], dir: [f32; 3]) {
        self.camera.look(if self.camera.project(dir)[2] > 0.99999 {
            dir.map(|x| -x)
        } else {
            dir
        });
        self.camera.pan = [0.; 2];
        let proj = self
            .scene_projection(Rect::from_min_size(Pos2::ZERO, vec2(1., 1.)))
            .unwrap_or_else(|| Projection::new(self.camera, [1.; 2], [-40.; 3], [40.; 3]));
        {
            let [x, y, _] = proj.point(point);
            self.camera.pan = [(0.5 - x).clamp(-256., 256.), (0.5 - y).clamp(-256., 256.)];
        }

        self.nav.spin = false;
        self.nav.look = false;
        self.message.clear();
    }
    pub(super) fn plane_views(&mut self, ui: &mut Ui) {
        ui.menu_button("Взгляд на плоскость", |ui| {
            let mut choice = None;
            for (name, dir) in [
                ("XY", [0., 0., 1.]),
                ("XZ", [0., -1., 0.]),
                ("YZ", [1., 0., 0.]),
            ] {
                if ui.button(name).clicked() {
                    choice = Some(([0.; 3], dir));
                }
            }
            if self.doc.datum_planes().next().is_some() {
                ui.separator();
                ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                    for (name, frame) in self.doc.datum_planes() {
                        if ui
                            .button(name)
                            .on_hover_text("Повторный выбор меняет сторону")
                            .clicked()
                        {
                            choice = Some((frame[3].map(|v| v as f32), frame[2].map(|v| v as f32)));
                        }
                    }
                });
            }
            if let Some((q, n)) = choice {
                self.focus_normal(q, n);
                ui.close_menu();
            }
        });
    }
    pub(super) fn navigate_scene(&mut self, ui: &Ui, res: &Response, r: Rect) -> bool {
        let before = self.camera;
        let size = r.width().min(r.height()).max(1.);
        let ctx = ui.ctx();
        let mods = ui.input(|s| s.modifiers);
        if !ctx.wants_keyboard_input()
            && !ctx.memory(|m| m.any_popup_open())
            && !self.nav.open
            && self.shell.target.is_none()
        {
            if !mods.any() && ui.input(|s| s.key_pressed(Key::M)) && self.review_ready() {
                self.review_shortcut(r, res.hover_pos());
            }
            if ui.input(|s| s.key_pressed(Key::Home)) {
                self.go_home()
            }
            if ui.input(|s| s.key_pressed(Key::End)) {
                self.fit_group(r)
            }
            {
                let shortcut = |key| command_key(ctx, key).is_some_and(|mods| !mods.shift);
                if shortcut(Key::B) && self.pull.is_none() && !self.controls.picking() {
                    self.print_shortcut();
                }
                if shortcut(Key::A) && self.pull.is_none() && !self.controls.picking() {
                    self.select_visible(false);
                }
                for (i, (k, (_, yaw, tilt))) in [
                    Key::Num1,
                    Key::Num2,
                    Key::Num3,
                    Key::Num4,
                    Key::Num5,
                    Key::Num6,
                    Key::Num7,
                ]
                .into_iter()
                .zip(VIEWS)
                .enumerate()
                {
                    if shortcut(k) {
                        self.standard_view(i, yaw, tilt);
                        self.nav.spin = false;
                    }
                }
            }
        }
        let hover = if self.nav.motion.is_some()
            && self.draft.is_none()
            && self.pull.is_none()
            && !self.picking_plane
            && !res.dragged()
            && !ctx.memory(|m| m.any_popup_open())
        {
            res.hover_pos()
        } else {
            None
        };
        let moved = hover
            .zip(self.nav.last_hover)
            .map(|(p, prev)| p - prev)
            .filter(|v| v.length_sq() > 0.);
        self.nav.last_hover = hover;
        if res.dragged() || moved.is_some() {
            let dp = moved.unwrap_or_else(|| res.drag_delta());
            self.nav.spin = false;
            let mode = if moved.is_some() {
                self.nav.motion.unwrap_or(Drag::Idle)
            } else if res.dragged_by(PointerButton::Middle) {
                if mods.shift { Drag::Orbit } else { Drag::Pan }
            } else if res.dragged_by(PointerButton::Secondary) {
                Drag::Orbit
            } else if mods.shift {
                Drag::Pan
            } else {
                self.nav.drag
            };
            match mode {
                Drag::Idle => {}
                Drag::Orbit => self.camera.rotate(dp.x, dp.y),
                Drag::Pan => {
                    let pan = Vec2::from(self.camera.pan) + dp / size;
                    self.camera.pan = pan.clamp(Vec2::splat(-256.), Vec2::splat(256.)).into();
                }
                Drag::Zoom => self.camera.scale((-dp.y * 0.012).exp()),
            }
        }
        if let Some(p) = res.hover_pos() {
            let dy = ui.input(|s| s.smooth_scroll_delta.y);
            if dy != 0. {
                self.camera
                    .zoom_at((dy * 0.004).exp(), ((p - r.center()) / size).into());
            }
        }
        if local_double_click(res, PointerButton::Middle, None) {
            self.go_home();
        }
        let fit = !self.controls.picking()
            && !self.body_command()
            && !self.direct_shape()
            && self.pull.is_none()
            && self.model_tool.is_none()
            && local_double_click(res, PointerButton::Primary, None);
        if fit {
            self.camera.fit();
        }
        if self.nav.spin {
            let now = ui.input(|s| s.time);
            self.camera.yaw = (self.camera.yaw
                + ((now - self.nav.spin_time).clamp(0., 0.06) * 0.45) as f32)
                .rem_euclid(std::f32::consts::TAU);
            self.nav.spin_time = now;
            ctx.request_repaint_after(std::time::Duration::from_millis(32));
        }
        if before != self.camera && !fit {
            self.nav.motion_until = ui.input(|s| s.time) + 0.12;
        }
        fit
    }
    pub(super) fn display_options(&mut self, ui: &mut Ui) {
        self.camera_button(ui);
        if ui.button("Внешний вид и цвет").clicked() {
            self.nav.paint.open = true;
            ui.close_menu();
        }
        if ui.button("Анализ поверхностей").clicked() {
            self.nav.analysis.open = true;
            ui.close_menu();
        }
        if ui.button("Печать и робот · Ctrl+B").clicked() {
            self.nav.production.open = true;
            ui.close_menu();
        }
        ui.menu_button("Стиль отображения", |ui| {
            for (s, name) in [
                (Style::Edges, "С рёбрами"),
                (Style::Shaded, "Закрашенный"),
                (Style::Wire, "Каркас"),
                (Style::Hidden, "С невидимыми рёбрами"),
            ] {
                if ui.radio_value(&mut self.camera.style, s, name).clicked() {
                    self.texture = None;
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        ui.radio_value(&mut self.camera.lens, Lens::Parallel, "Ортогональная");
        ui.radio_value(&mut self.camera.lens, Lens::Perspective, "Перспективная");
        ui.radio_value(
            &mut self.camera.lens,
            Lens::Hybrid,
            "Ортогональная на гранях",
        );
        ui.separator();
        ui.menu_button("Соседи при изоляции", |ui| {
            for (i, name) in ["Скрыть", "Прозрачные", "Каркас"].iter().enumerate()
            {
                if ui
                    .radio_value(&mut self.nav.surround, i as u8, *name)
                    .changed()
                {
                    self.texture = None;
                }
            }
            if ui
                .checkbox(&mut self.nav.pick_others, "Разрешить выбор соседей")
                .changed()
            {
                self.texture = None;
            }
        });
        ui.checkbox(&mut self.nav.grid, "Сетка");
        ui.menu_button("Тень на плоскости", |ui| {
            ui.radio_value(&mut self.camera.ground, Ground::Off, "Нет");
            ui.radio_value(&mut self.camera.ground, Ground::Ellipse, "Эллипс");
            ui.radio_value(&mut self.camera.ground, Ground::Projected, "Проекция");
            ui.small("Тень скрыта при разрезе, в каркасе и при виде снизу.");
        });
        ui.menu_button("Качество графики", |ui| {
            if ui
                .radio_value(&mut self.nav.fast, true, "Быстродействие")
                .clicked()
            {
                self.camera.occlusion = false;
                self.camera.ground = Ground::Off;
                self.texture = None;
            }
            if ui
                .radio_value(&mut self.nav.fast, false, "Качество")
                .clicked()
            {
                self.camera.occlusion = true;
                self.texture = None;
            }
        });
        ui.checkbox(&mut self.camera.occlusion, "Окружающее затенение");
        ui.menu_button("Оси, шкала и навигатор", |ui| {
            ui.checkbox(&mut self.nav.axes, "Оси через весь вид");
            ui.checkbox(&mut self.nav.ruler, "Масштабная линейка");
            ui.checkbox(&mut self.nav.angles, "Углы вида");
            ui.checkbox(&mut self.nav.compass, "Триада осей");
            ui.checkbox(&mut self.nav.navigator, "Навигатор");
            ui.checkbox(&mut self.nav.axes_widget, "Оси вместо куба");
            ui.checkbox(&mut self.nav.toolbar, "Панель навигации");
        });
        ui.menu_button("История", |ui| {
            self.history_options(ui);
        });
        ui.menu_button("Размер основных плоскостей", |ui| {
            ui.add(Slider::new(&mut self.nav.plane_size, 0.5..=1.5));
        });
        ui.menu_button("Эффекты", |ui| {
            let style = match self.camera.style {
                Style::Edges => "С рёбрами",
                Style::Wire => "Каркас",
                Style::Shaded => "Закрашенный",
                Style::Hidden => "Невидимые рёбра",
            };
            let lens = match self.camera.lens {
                Lens::Parallel => "Ортогональная",
                Lens::Perspective => "Перспектива",
                Lens::Hybrid => "Гибридная",
            };
            ui.label(format!("{style} · {lens}"));
            let ground = match self.camera.ground {
                Ground::Off => "нет",
                Ground::Ellipse => "эллипс",
                Ground::Projected => "проекция",
            };
            ui.label(format!("Тень · {ground}"));
            if self.camera.ground != Ground::Off && ui.button("Убрать тень").clicked() {
                self.camera.ground = Ground::Off;
            }
            let mut panel = std::mem::take(&mut self.nav.analysis);
            panel.status(ui, self);
            self.nav.analysis = panel;
            if self.camera.occlusion && ui.button("Выключить затенение").clicked()
            {
                self.camera.occlusion = false;
            }
            if ui.button("Сбросить эффекты").clicked() {
                self.camera.ground = Ground::Off;
                self.camera.section = None;
                self.camera.occlusion = false;
                self.solo = false;
                self.nav.analysis = Default::default();
                self.texture = None;
            }
        });
        if ui.button("Построения и анализ…").clicked() {
            self.nav.work.open = true;
            ui.close_menu();
        }
        if ui.button("Кадр 3D и PNG…").clicked() {
            self.nav.capture.toggle();
            ui.close_menu();
        }
        if ui.checkbox(&mut self.nav.review.open, "Пометки   M").changed() {
            if !self.nav.review.open { self.nav.review.close(); }
            ui.close_menu();
        }
        if ui.button("Детали проекта").clicked() {
            self.nav.library = true;
            ui.close_menu();
        }
        ui.checkbox(&mut self.nav.compact, "Компактная панель");
        ui.checkbox(&mut self.nav.fold, "Свернуть ленту");
        if ui.button("Сбросить панели").clicked() {
            self.nav.fold = false;
            self.nav.placement = Default::default();
            self.nav.playback = None;
            self.nav.play = false;
            self.nav.axes_widget = false;
            self.nav.compact = false;
            self.nav.navigator = true;
            self.nav.compass = true;
            self.shell.hide_left = false;
            self.shell.hide_right = false;
            self.nav.toolbar = true;
            self.nav.history = false;
        }
        ui.separator();
        let mut cut = self.camera.section.is_some();
        if ui.checkbox(&mut cut, "Разрез модели").changed() {
            self.camera.section = cut.then_some((2, 0.5, false));
        }
        if let Some((axis, pos, reverse)) = &mut self.camera.section {
            ui.horizontal(|ui| {
                for (i, name) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.selectable_value(axis, i, *name);
                }
                ui.checkbox(reverse, "Обратить");
            });
            ui.add(Slider::new(pos, 0.0..=1.0).text("Доля"));
        }
        ui.menu_button("Сохранённые сечения", |ui| {
            ui.add(
                TextEdit::singleline(&mut self.nav.cut_name)
                    .hint_text("Новое имя")
                    .desired_width(170.),
            );
            let name = self.nav.cut_name.trim().to_owned();
            let valid = !name.is_empty()
                && name.chars().count() <= 80
                && !self.doc.views.cuts.contains_key(&name);
            if ui
                .add_enabled(
                    valid && self.camera.section.is_some() && self.doc.views.cuts.len() < 100,
                    Button::new("Сохранить сечение"),
                )
                .clicked()
                && let Some(cut) = self.camera.section
            {
                let mut d = self.doc.clone();
                d.views.cuts.insert(name.clone(), cut);
                self.change(d);
                self.nav.cut_name.clear();
            }
            for (old, cut) in self.doc.views.cuts.clone() {
                ui.horizontal(|ui| {
                    if ui.button(&old).clicked() {
                        self.camera.section = Some(cut);
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(valid, Button::new("Переименовать"))
                        .clicked()
                    {
                        let mut d = self.doc.clone();
                        d.views.cuts.remove(&old);
                        d.views.cuts.insert(name.clone(), cut);
                        self.change(d);
                        self.nav.cut_name.clear();
                    }
                    if ui.small_button("Удалить").clicked() {
                        let mut d = self.doc.clone();
                        d.views.cuts.remove(&old);
                        self.change(d);
                    }
                });
            }
        });
    }
    pub(super) fn named_options(&mut self, ui: &mut Ui) {
        if ui.button("Сохранить вид…").clicked() {
            self.nav.rename = None;
            self.nav.error.clear();
            self.nav.name = format!("Вид {}", self.doc.views.named.len() + 1);
            self.nav.open = true;
            ui.close_menu();
        }
        for (name, cam) in self.doc.views.named.clone() {
            ui.horizontal(|ui| {
                if ui.button(&name).clicked() {
                    self.camera = cam;
                    self.nav.spin = false;
                    ui.close_menu()
                }
                if ui
                    .small_button("…")
                    .on_hover_text("Переименовать или удалить")
                    .clicked()
                {
                    self.nav.name = name.clone();
                    self.nav.rename = Some(name);
                    self.nav.error.clear();
                    self.nav.open = true;
                    ui.close_menu();
                }
            });
        }
        ui.separator();
        if ui.button("Назначить главным").clicked() {
            let mut d = self.doc.clone();
            d.views.home = Some(self.camera);
            self.change(d);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                self.doc.views.home.is_some(),
                Button::new("Сбросить главный"),
            )
            .clicked()
        {
            let mut d = self.doc.clone();
            d.views.home = None;
            self.change(d);
            ui.close_menu();
        }
    }
    pub(super) fn view_window(&mut self, ctx: &Context) {
        self.paint_window(ctx);
        let mut analysis = std::mem::take(&mut self.nav.analysis);
        analysis.show(ctx, self);
        self.nav.analysis = analysis;
        let mut production = std::mem::take(&mut self.nav.production);
        production.show(ctx, self);
        self.nav.production = production;
        let mut work = std::mem::take(&mut self.nav.work);
        work.show(ctx, self);
        self.nav.work = work;
        let mut capture = std::mem::take(&mut self.nav.capture);
        capture.show(ctx, self);
        self.nav.capture = capture;
        if self.nav.library {
            let mut open = true;
            Window::new("Детали проекта")
                .open(&mut open)
                .vscroll(true)
                .show(ctx, |ui| self.parts_card(ui));
            self.nav.library = open;
        }
        if self.nav.review.open { self.review_window(ctx); }
        if self.nav.open {
            let mut open = true;
            Window::new("Именованный вид")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    let mut d = self.doc.clone();
                    let resp = ui.add(TextEdit::singleline(&mut self.nav.name).char_limit(80));
                    if !self.nav.error.is_empty() {
                        ui.colored_label(ui.colors().error, &self.nav.error);
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button(if self.nav.rename.is_some() {
                                "Переименовать"
                            } else {
                                "Сохранить"
                            })
                            .clicked()
                            || resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            match d.views.save(
                                self.nav.rename.as_deref(),
                                &self.nav.name,
                                self.camera,
                            ) {
                                Ok(()) => {
                                    self.change(d);
                                    self.nav.open = false;
                                }
                                Err(e) => self.nav.error = e.to_string(),
                            }
                        } else if let Some(old) = &self.nav.rename
                            && ui.button("Удалить").clicked()
                        {
                            d.views.named.remove(old);
                            self.change(d);
                            self.nav.open = false;
                        }
                        if ui.button("Отмена").clicked() {
                            self.nav.open = false;
                        }
                    });
                });
            self.nav.open &= open;
        }
        if self.nav.measure {
            let mut open = true;
            Window::new("Измерения")
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    if let Some(i) = self.doc.selected {
                        let p = &self.doc.parts[i];
                        ui.strong(self.doc.name(i));

                        ui.label(format!("Объём  {:.4} мм³", p.volume));
                        let mut lo = [f64::INFINITY; 3];
                        let mut hi = [f64::NEG_INFINITY; 3];
                        for q in &p.mesh.positions {
                            for (j, v) in [q.x, q.y, q.z].into_iter().enumerate() {
                                lo[j] = lo[j].min(v);
                                hi[j] = hi[j].max(v);
                            }
                        }
                        ui.label(format!(
                            "Габариты ≈ {:.3} × {:.3} × {:.3} мм",
                            hi[0] - lo[0],
                            hi[1] - lo[1],
                            hi[2] - lo[2]
                        ));
                        if let Some(h) = self
                            .nav
                            .hit
                            .filter(|h| h.body == i && h.is_cut() && self.camera.section.is_some())
                        {
                            ui.strong("Точка на сечении");
                            h.info(ui, &mut self.nav.mark);
                        } else if let Some(h) = self.current_hit() {
                            h.info(ui, &mut self.nav.mark);
                        }
                        if let Some(f) = &self.face {
                            if let Ok(world) = Support::pick(&p.mesh, f.id) {
                                if let Some(first) = self.nav.reference {
                                    let (angle, gap) = planes(first, world.frame);
                                    ui.label(format!("Угол нормалей  {angle:.3}°"));
                                    if let Some(gap) = gap {
                                        ui.label(format!("Между плоскостями  {gap:.4} мм"));
                                    }
                                }
                                if ui.button("Отсчёт от этой грани").clicked() {
                                    self.nav.reference = Some(world.frame);
                                }
                                if self.nav.reference.is_some() {
                                    ui.small("Выберите вторую плоскую грань в модели");
                                }
                            }
                        }
                        ui.small("Значения со знаком ≈ рассчитаны по сетке.");
                    } else {
                        ui.label("Выберите тело");
                    }
                });
            self.nav.measure &= open;
        }
    }
    #[cfg(test)]
    fn faces_at(&self, r: Rect, point: Pos2) -> Vec<(usize, u32)> {
        self.hits_at(r, point)
            .unwrap()
            .iter()
            .map(|h| (h.body, h.id))
            .collect()
    }
    fn fit_group(&mut self, r: Rect) {
        self.camera.fit();
        if self.nav.picks.is_none() {
            return;
        }
        let Some(proj) = self.scene_projection(r) else {
            return;
        };
        let mut region = Rect::NOTHING;
        for i in self.selected_bodies() {
            for p in &self.doc.parts[i].mesh.positions {
                let [x, y, _] = proj.point([p.x as f32, p.y as f32, p.z as f32]);
                region.extend_with(pos2(x, y));
            }
        }
        if region.is_positive() {
            let zoom = (0.9 * (r.width() / region.width()).min(r.height() / region.height()))
                .clamp(0.01, 128.);
            self.camera.zoom = zoom;
            self.camera.pan = ((r.size() * 0.5 - region.center().to_vec2())
                * (zoom / r.width().min(r.height()).max(1.)))
            .clamp(Vec2::splat(-256.), Vec2::splat(256.))
            .into();
        }
    }
    fn choose_other(&mut self, hit: Hit) {
        if hit.body >= self.doc.parts.len() || !self.in_scene(hit.body) {
            return;
        }
        if let Some(k) = self.assembly.picking {
            if hit.is_cut() {
                return;
            }
            self.assembly.pick_face(k, (hit.body, hit.id));
        } else if self.nav.filter == PickFilter::Component {
            if let Err(e) = self.pick_component(hit.body, false) {
                self.message = e.to_string();
            }
            return;
        } else if self.nav.filter == PickFilter::Body {
            self.nav.picks = None;
            self.nav.hit = None;
            self.face = None;
            self.doc.selected = Some(hit.body);
            self.texture = None;
            self.message = self.doc.name(hit.body);
            return;
        }
        self.nav.picks = None;
        self.select_hit(hit);
        self.message = format!("{} · {}", self.doc.name(hit.body), hit.caption());
    }
    pub(super) fn model_context(&mut self, res: &Response) {
        self.collect_hidden(res);
        if res.secondary_clicked() {
            self.nav.context_pos = res.interact_pointer_pos();
        }
        let mut hover = None;
        res.context_menu(|ui| {
            self.reveal_menu(ui);
            if let Some(i) = self.doc.selected {
                ui.strong(self.doc.name(i));
                let mating = self.assembly.picking.is_some();
                if self.nav.candidates.len() > 1 || (mating && !self.nav.candidates.is_empty()) {
                    ui.menu_button("Выбрать другой объект", |ui| {
                        let max_height = (ui.ctx().screen_rect().height() * 0.55).clamp(100., 390.);
                        let mut seen = std::collections::BTreeSet::new();
                        ScrollArea::vertical()
                            .id_salt("select_through")
                            .max_height(max_height)
                            .show(ui, |ui| {
                                for hit in self.nav.candidates.clone() {
                                    let body = hit.body;
                                    if body >= self.doc.parts.len()
                                        || !self.in_scene(body)
                                        || (mating && hit.is_cut())
                                    {
                                        continue;
                                    }
                                    let label =
                                        if self.nav.filter == PickFilter::Component && !mating {
                                            let Ok(root) = self.doc.pick_root(body) else {
                                                continue;
                                            };
                                            if !seen.insert(root) {
                                                continue;
                                            }
                                            format!("Компонент · {}", self.doc.name(root))
                                        } else if self.nav.filter == PickFilter::Body && !mating {
                                            if !seen.insert(body) {
                                                continue;
                                            }
                                            self.doc.name(body)
                                        } else {
                                            format!("{} · {}", self.doc.name(body), hit.caption())
                                        };
                                    let button = ui.button(label);
                                    if button.hovered() {
                                        hover = Some(hit);
                                    }
                                    if button.clicked() {
                                        self.choose_other(hit);
                                        ui.close_menu();
                                    }
                                }
                            });
                    });
                }
                self.model_menu(ui);
                if self.face.is_some() {
                    if ui.button("Эскиз на грани").clicked() {
                        self.create_sketch();
                        ui.close_menu();
                    }
                }
                if self.face.is_some() || self.selected_surface().is_some() {
                    if ui
                        .button("Взгляд на")
                        .on_hover_text("Повторное нажатие показывает обратную сторону")
                        .clicked()
                    {
                        self.normal_view();
                        ui.close_menu();
                    }
                }
                if ui.button("Построения и анализ…").clicked() {
                    self.nav.work.open = true;
                    ui.close_menu();
                }
                if ui.button("Измерить").clicked() {
                    self.nav.measure = true;
                    ui.close_menu();
                }
                if ui.button("Разрез").clicked() {
                    self.camera.section = if self.camera.section.is_some() {
                        None
                    } else {
                        Some((2, 0.5, false))
                    };
                    ui.close_menu();
                }
                if ui
                    .button(if self.solo {
                        "Выйти из изоляции"
                    } else {
                        "Изолировать"
                    })
                    .clicked()
                {
                    self.solo ^= true;
                    self.texture = None;
                    ui.close_menu();
                }
                if ui.button("Скрыть тело").clicked() {
                    self.toggle_visibility(i);
                    ui.close_menu();
                }
                ui.separator();
            }
            if let Some(pos) = self.nav.context_pos
                && ui
                    .button("Что под курсором")
                    .on_hover_text("Точка, ребро или вершина под правой кнопкой мыши")
                    .clicked()
            {
                let mut work = std::mem::take(&mut self.nav.work);
                work.inspect_pixel(self, pos);
                self.nav.work = work;
                ui.close_menu();
            }
            if ui.button("Показать все тела").clicked() {
                if !self.doc.hidden.is_empty() {
                    let mut d = self.doc.clone();
                    d.hidden.clear();
                    if d.selected.is_none() && !d.parts.is_empty() {
                        d.selected = Some(0);
                    }
                    self.change(d);
                }
                self.solo = false;
                self.texture = None;
                ui.close_menu();
            }
            if ui.button("Вписать   End").clicked() {
                self.fit_group(res.rect);
                ui.close_menu();
            }
            if ui.button("Главный вид   Home").clicked() {
                self.go_home();
                ui.close_menu();
            }
            ui.menu_button("Выбор", |ui| self.sets_menu(ui));
            ui.menu_button("Отображение", |ui| self.display_options(ui));
            ui.menu_button("Именованные виды", |ui| {
                self.named_options(ui)
            });
        });
        if let Some(h) = hover {
            self.preview_hit(res, h);
        }
    }
    pub(super) fn history_bar(&mut self, ctx: &Context) {
        if !self.prepare_history(ctx) {
            return;
        }
        TopBottomPanel::bottom("scene_history")
            .frame(panel_frame(ctx, 4))
            .show(ctx, |ui| {
                self.history_header(ui);
                if self.nav.placement.collapsed {
                    return;
                }
                self.timeline_controls(ui, false);
                ui.add_enabled_ui(
                    self.controls.current.is_none() && self.model_tool.is_none(),
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong("Сеанс");
                            let current = self.undo.len();
                            let end = current + self.redo.len();
                            let mut target = current;
                            if ui
                                .button(if self.nav.play {
                                    "Пауза"
                                } else {
                                    "Пуск"
                                })
                                .clicked()
                            {
                                self.nav.play ^= true;
                                if self.nav.play && current == end {
                                    target = 0
                                }
                            }
                            for (label, to) in [
                                ("|<", 0),
                                ("<", current.saturating_sub(1)),
                                (">", (current + 1).min(end)),
                                (">|", end),
                            ] {
                                if ui.add_enabled(current != to, Button::new(label)).clicked() {
                                    target = to;
                                }
                            }
                            ui.add(Slider::new(&mut target, 0..=end).show_value(false))
                                .on_hover_text(
                                    "Переход между состояниями документа в текущем сеансе",
                                );
                            ui.label(format!("{target} / {end}"));
                            for _ in 0..current.abs_diff(target) {
                                self.travel(target > current);
                            }
                            if ui.button("Операции и версии").clicked() {
                                self.project.history = true;
                            }
                        })
                    },
                );
            });
    }
    fn camera_rail(&mut self, ui: &mut Ui, r: Rect) {
        let more = self.pull.is_none() && !self.picking_plane;
        let h = if more { 222. } else { 184. };
        let rail = Rect::from_min_size(r.right_bottom() - vec2(57., h + 15.), vec2(42., h));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(rail)
                .layout(Layout::top_down(Align::Center)),
            |ui| {
                Frame::new()
                    .inner_margin(5)
                    .fill(ui.colors().panel)
                    .stroke(Stroke::new(1., ui.colors().line))
                    .corner_radius(8.)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(4.);
                        for (mode, glyph, tip) in [
                            (Drag::Orbit, "Orbit", "Орбита"),
                            (Drag::Pan, "Hand", "Сдвиг"),
                        ] {
                            let (rect, res) =
                                ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
                            if self.nav.drag == mode || res.hovered() {
                                ui.painter().rect_filled(rect, 5., ui.colors().active);
                            }
                            icon(ui, glyph, rect.shrink(5.));
                            if res.on_hover_text(tip).clicked() {
                                self.nav.drag = if self.nav.drag == mode {
                                    Drag::Idle
                                } else {
                                    mode
                                };
                                self.nav.motion = None;
                                self.nav.spin = false;
                                self.nav.last_hover = None;
                            }
                        }
                        ui.separator();
                        for (glyph, tip, f) in [
                            ("ZoomIn", "Приблизить", 1.25),
                            ("ZoomOut", "Отдалить", 0.8),
                            ("Scan", "Вписать · End", 0.),
                        ] {
                            if small_icon(ui, glyph, tip).clicked() {
                                if f == 0. {
                                    if self.picking_plane {self.camera=Camera::default();} else {self.fit_group(r);}
                                } else {
                                    self.camera.scale(f);
                                }
                            }
                        }
                        if more {
                            ui.menu_button("…", |ui| {
                                ui.set_width(230.);
                                set_drag(ui, &mut self.nav);
                                if ui.button("Взгляд на").clicked() {
                                    self.normal_view();
                                    ui.close_menu();
                                }
                                if ui.button("Измерить").clicked() {
                                    self.nav.measure ^= true;
                                    ui.close_menu();
                                }
                                ui.menu_button("Выбор", |ui| {
                                    self.sets_menu(ui);
                                    if ui.button("Снять выбор грани").clicked() {
                                        self.face = None;
                                        self.nav.hit = None;
                                        self.texture = None;
                                        ui.close_menu();
                                    }
                                });
                                ui.menu_button("Вид", |ui| self.display_options(ui));
                                ui.menu_button("Именованные виды", |ui| {
                                    self.named_options(ui)
                                });
                            })
                            .response
                            .on_hover_text("Другие команды вида");
                        }
                    });
            },
        );
    }
    pub(super) fn navigation_bar(&mut self, ui: &mut Ui, r: Rect) {
        if r.width() < 160. || r.height() < 140. {
            return;
        }
        let p = ui.painter_at(r);
        if self.nav.review.open { self.review_pins(ui,r); }
        if let Some(mode) = self.nav.motion {
            let name = match mode {
                Drag::Orbit => "Орбита",
                Drag::Pan => "Сдвиг",
                Drag::Zoom => "Масштаб",
                Drag::Idle => "",
            };
            p.text(
                r.center_top() + vec2(0., 77.),
                Align2::CENTER_CENTER,
                format!("{name} · Esc для выхода"),
                FontId::proportional(14.),
                BLUE,
            );
        }
        if self.nav.angles {
            let text = format!(
                "Азимут {:.1}°   Высота {:.1}°   Крен {:.1}°",
                (-self.camera.yaw.to_degrees()).rem_euclid(360.),
                self.camera.tilt.cos().asin().to_degrees(),
                self.camera.roll.to_degrees().rem_euclid(360.)
            );
            p.text(
                r.min + vec2(17., 52.),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(12.),
                ui.colors().ink,
            );
        }
        if (self.nav.axes || self.nav.ruler)
            && self.pull.is_none()
            && !self.picking_plane
            && let Some(proj) = self.scene_projection(r)
        {
            if self.nav.axes {
                let (base,dirs)=self.doc.local_frame();
                let [x, y, _] = proj.point(base.map(|v|v as f32));
                let o = r.min + vec2(x, y);
                for ([x, y, _], c) in
                    dirs.map(|d|self.camera.project(d.map(|v|v as f32)))
                        .into_iter()
                        .zip([ui.colors().error, ui.colors().good, BLUE])
                {
                    let dir =
                        vec2(x, y).normalized() * (r.size().length() + o.distance(r.center()));
                    if dir.length_sq() > 0. {
                        p.line_segment([o - dir, o + dir], Stroke::new(1., c));
                    }
                }
            }
            if self.nav.ruler {
                let max = 100. / proj.scale;
                let unit = 10f32.powf(max.log10().floor());
                let mm = unit
                    * if max >= unit * 5. {
                        5.
                    } else if max >= unit * 2. {
                        2.
                    } else {
                        1.
                    };
                let b = r.right_bottom() - vec2(16., 61.);
                let a = b - vec2(mm * proj.scale, 0.);
                p.line_segment([a, b], Stroke::new(1.7, ui.colors().ink));
                for q in [a, b] {
                    p.line_segment([q - vec2(0., 4.), q + vec2(0., 4.)], Stroke::new(1.7, ui.colors().ink));
                }
                p.text(
                    b - vec2(0., 6.),
                    Align2::RIGHT_BOTTOM,
                    format!("{mm} мм"),
                    FontId::proportional(12.),
                    ui.colors().ink,
                );
            }
        }
        if self.picking_plane && self.nav.toolbar && r.height()>=310. && r.width()>=365. {self.camera_rail(ui,r);}
        if !self.nav.toolbar || self.picking_plane {
            return;
        }
        if !self.nav.compact && r.height() >= 350. && r.width() >= 330. {
            self.camera_rail(ui, r);
            return;
        }
        let narrow = self.nav.compact || r.width() < 680.;
        let compact = self.nav.compact || r.width() < 395.;
        let w = if compact {
            148.
        } else if narrow {
            324.
        } else {
            612.
        };
        let center = r.center_bottom() - vec2(0., if self.pull.is_some() { 58. } else { 24. });
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(Rect::from_center_size(center, vec2(w, 36.)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                Frame::new()
                    .inner_margin(5)
                    .corner_radius(8.)
                    .fill(ui.colors().panel)
                    .stroke(Stroke::new(1., ui.colors().line))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 3.;
                        if narrow {
                            ui.menu_button("Камера", |ui| {
                                set_drag(ui, &mut self.nav);
                                if ui.button("Вписать").clicked() {
                                    if self.picking_plane {self.camera=Camera::default();} else {self.fit_group(r);}
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Взгляд на")
                                    .on_hover_text("Повторное нажатие показывает обратную сторону")
                                    .clicked()
                                {
                                    self.normal_view();
                                    ui.close_menu();
                                }
                                if ui.button("Измерить").clicked() {
                                    self.nav.measure = true;
                                    ui.close_menu();
                                }
                                ui.menu_button("Именованные виды", |ui| {
                                    self.named_options(ui)
                                });
                            });
                        } else {
                            set_drag(ui, &mut self.nav);
                            ui.separator();
                        }
                        if !compact {
                            if ui
                                .button("Вписать")
                                .on_hover_text("End · сохранить поворот")
                                .clicked()
                            {
                                self.fit_group(r);
                            }
                            if ui.selectable_label(self.nav.look, "Взгляд на").clicked() {
                                self.normal_view();
                            }
                            if !narrow && ui.button("Измерить").clicked() {
                                self.nav.measure ^= true;
                            }
                            ui.menu_button("Выбор", |ui| {
                                self.sets_menu(ui);
                                if ui.button("Снять выбор грани").clicked() {
                                    self.face = None;
                                    self.nav.hit = None;
                                    self.texture = None;
                                    ui.close_menu();
                                }
                            });
                        }
                        ui.menu_button("Вид", |ui| self.display_options(ui));
                        if !narrow {
                            ui.menu_button("Виды", |ui| self.named_options(ui));
                        }
                    });
            },
        );
    }
    pub(super) fn orbit_options(&mut self, ui: &mut Ui) {
        self.camera_button(ui);
        ui.menu_button("Движение без кнопки", |ui| {
            for (mode, name) in [
                (Some(Drag::Orbit), "Орбита"),
                (Some(Drag::Pan), "Сдвиг"),
                (Some(Drag::Zoom), "Масштаб"),
                (None, "Остановить   Esc"),
            ] {
                if ui.radio_value(&mut self.nav.motion, mode, name).clicked() {
                    self.nav.last_hover = None;
                    self.nav.spin = false;
                    ui.close_menu();
                }
            }
        });
        ui.menu_button("Поворот на угол", |ui| {
            ui.add(Slider::new(&mut self.nav.angle, 0.1..=180.).suffix("°"));
            for (text, action) in [
                ("Влево", "left"),
                ("Вправо", "right"),
                ("Вверх", "up"),
                ("Вниз", "down"),
                ("По часовой", "clockwise"),
                ("Против часовой", "counterclockwise"),
            ] {
                if ui.button(text).clicked() {
                    self.turn_camera(serde_json::json!({"action":action,"degrees":self.nav.angle}));
                }
            }
        });
        ui.horizontal(|ui| {
            for (text, action) in [
                ("−90°", "counterclockwise"),
                ("+90°", "clockwise"),
                ("Горизонт", "level"),
            ] {
                if ui.button(text).clicked() {
                    self.turn_camera(serde_json::json!({"action":action}));
                }
            }
        });
        if ui.button("Развернуть на 180°").clicked() {
            self.turn_camera(serde_json::json!({"action":"turn_around"}));
            ui.close_menu();
        }
        ui.checkbox(&mut self.nav.spin, "Автовращение");
        ui.menu_button("Стандартные виды", |ui| {
            for (top, title) in [(false, "Сделать передним"), (true, "Сделать верхним")]
            {
                if ui.button(title).clicked() {
                    self.orient(top);
                    ui.close_menu();
                }
            }
            if ui.button("Вернуть мировые оси").clicked() {
                let mut d = self.doc.clone();
                d.views.axes = None;d.views.frame_origin=None;d.views.frame_dirs=None;
                self.change(d);
                ui.close_menu();
            }
        });
        ui.menu_button("Именованные виды", |ui| {
            self.named_options(ui)
        });
        ui.menu_button("Выбор", |ui| self.sets_menu(ui));
        ui.menu_button("Отображение", |ui| self.display_options(ui));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn part() -> Part {
        Profile {
            tool: Tool::Rect,
            points: vec![[0., 0.], [40., 20.]],
            depth: 10.,
            ..Default::default()
        }
        .make()
        .unwrap()
    }
    #[test]
    fn cursor_anchor_holds_in_all_projections_and_dpi() {
        for dpi in [1., 1.5, 2.] {
            for lens in [Lens::Parallel, Lens::Perspective, Lens::Hybrid] {
                let mut c = Camera {
                    lens,
                    pan: [-0.16, 0.12],
                    roll: 0.3,
                    ..Default::default()
                };
                let size = [600. * dpi, 400. * dpi];
                let projected =
                    |cam| Projection::new(cam, size, [0.; 3], [40., 20., 10.]).point([8., 19., 8.]);
                let q = projected(c);
                c.zoom_at(
                    2.4,
                    [
                        (q[0] - size[0] / 2.) / size[1],
                        (q[1] - size[1] / 2.) / size[1],
                    ],
                );
                let after = projected(c);
                for i in 0..2 {
                    assert!((q[i] - after[i]).abs() < 0.001);
                }
                c.fit();
                assert_eq!(c.pan, [0.; 2]);
                assert_eq!(c.zoom, 1.);
                assert_eq!(c.roll, 0.3);
                assert_eq!(c.turned(0., 0.).perspective(), lens == Lens::Perspective);
            }
        }
    }
    #[test]
    fn coincident_parts_do_not_speckle_or_swallow_real_gaps() {
        let a = part();
        let mut copy = a.spec.clone();
        copy.component.pose.t[0] = 10.;
        let b = copy.make().unwrap();
        let frame = Some(([0., 0., 0.], [50., 20., 10.]));
        let empty = u32::MAX;
        for lens in [Lens::Parallel, Lens::Perspective] {
            for size in [[320, 240], [480, 360], [640, 480]] {
                let cam = Camera {
                    lens,
                    ..Default::default()
                };
                let render = |parts: &[(&Mesh, bool)], mark| {
                    view::scene_framed(parts, cam, size, mark, None, frame).1
                };
                let ra = render(&[(&a.mesh, true)], None);
                let rb = render(&[(&b.mesh, true)], None);
                // Only compare pixels inside the common planar top, away from edges.
                let pr = Projection::new(
                    cam,
                    size.map(|v| v as f32),
                    frame.unwrap().0,
                    frame.unwrap().1,
                );
                let [x, y, _] = pr.point([24., 10., 10.]);
                let center = y as usize * size[0] + x as usize;
                assert_ne!(ra[center].0, empty);
                let top = ra[center].1;
                assert_eq!(rb[center], (0, top));
                for (active, mark, winner) in [(0, None, 0), (1, None, 1), (0, Some((1, top)), 1)] {
                    let mixed = render(&[(&a.mesh, active == 0), (&b.mesh, active == 1)], mark);
                    let mut pixels = 0;
                    for k in 0..mixed.len() {
                        if ra[k] == (0, top) && rb[k] == (0, top) {
                            pixels += 1;
                            assert_eq!(mixed[k], (winner, top), "{lens:?} {size:?} {k}");
                        }
                    }
                    assert!(pixels > 1000);
                }
            }
        }
        let cam = Camera::default().turned(0., 0.);
        // At this camera +Z points toward the viewer.
        for dz in [-0.001, 0.001] {
            copy.component.pose.t[2] = dz;
            let near = copy.make().unwrap();
            let (_, hits) = view::scene(
                &[(&a.mesh, dz > 0.), (&near.mesh, dz < 0.)],
                cam,
                [320, 240],
                None,
            );
            assert_eq!(hits[120 * 320 + 160].0, if dz > 0. { 1 } else { 0 });
        }
    }
    #[test]
    fn scene_edges_depth_and_clipping_do_not_mutate_mesh() {
        let p = part();
        let render = |cam| view::scene(&[(&p.mesh, true)], cam, [256, 200], None);
        let c = Camera::default().turned(0., 0.);
        let (normal, ids) = render(c);
        let (wire, hits) = render(Camera {
            style: Style::Wire,
            ..c
        });
        assert_eq!(hits, ids);
        assert_ne!(normal.pixels, wire.pixels);
        assert!(wire.pixels.iter().any(|p| p.a() != 0));
        assert_eq!(wire.pixels[100 * 256 + 128].a(), 0);
        let count = |h: &[(u32, u32)]| h.iter().filter(|x| x.0 == 0).count();
        let (_, cut) = render(Camera {
            section: Some((0, 0.5, false)),
            ..c
        });
        let (_, rev) = render(Camera {
            section: Some((0, 0.5, true)),
            ..c
        });
        assert!(count(&cut) > 0);
        assert_eq!(count(&cut) + count(&rev), count(&ids));
        assert_eq!(cut[100 * 256 + 140].0, u32::MAX);
        assert_eq!(rev[100 * 256 + 140].0, 0);
        assert_eq!(render(c).1, ids);
        assert!((p.volume - 8000.).abs() < 1e-5);
    }
    #[test]
    fn cut_fill_and_exact_picking_leave_plate_holes_open() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-sequence.sldrcad"))?;
        let initial = e.doc.bytes()?;
        e.doc.hidden.push(1);
        let mesh = &e.doc.parts[0].mesh;
        for lens in [Lens::Parallel, Lens::Perspective] {
            for reverse in [false, true] {
                for dpi in [1., 1.5, 2.] {
                    let [w, h] = [(360. * dpi) as usize, (240. * dpi) as usize];
                    let rect = Rect::from_min_size(pos2(8., 13.), vec2(w as f32, h as f32));
                    e.camera = Camera {
                        lens,
                        section: Some((2, 0.5, reverse)),
                        ..Default::default()
                    };
                    e.camera = e
                        .camera
                        .turned(0., if reverse { std::f32::consts::PI } else { 0. });
                    let cam = Camera {
                        zoom: e.camera.zoom * 1.14,
                        ..e.camera
                    };
                    let (img, hits) = crate::view::scene(&[(mesh, true)], cam, [w, h], None);
                    let projection = e.scene_projection(rect).unwrap();
                    for x in [-35., -25., -15.] {
                        let [u, v, _] = projection.point([x, 0., 5.]);
                        let id = hits[v as usize * w + u as usize];
                        let list = e.hits_at(rect, rect.min + vec2(u, v))?;
                        if x == -25. {
                            assert_eq!(id, (0, crate::view::CAP));
                            assert!(list[0].is_cut() && (list[0].point[2] - 5.).abs() < 1e-5);
                            assert!(!list[1].is_cut());
                            assert!((1..10).any(|k| img.pixels[v as usize * w + u as usize]
                                != img.pixels[v as usize * w + u as usize + k]));
                        } else {
                            assert_eq!(id.0, u32::MAX, "hole {x} {lens:?} {dpi} {reverse}");
                            assert!(list.is_empty());
                        }
                    }
                }
            }
        }
        e.doc.hidden.clear();
        assert_eq!(e.doc.bytes()?, initial);
        Ok(())
    }
    #[test]
    fn other_selection_obeys_body_mode_and_resolves_mates_behind_caps() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-rays.sldrcad"))?;
        let r = Rect::from_min_size(pos2(32., 44.), vec2(720., 600.));
        e.camera = Camera {
            section: Some((2, 0.5, false)),
            ..Default::default()
        }
        .turned(0., 0.);
        let hits = e.hits_at(r, r.center())?;
        let cap = hits[0];
        let back = hits[1];
        assert!(cap.is_cut() && !back.is_cut());
        e.nav.filter = PickFilter::Body;
        e.choose_other(*hits.last().unwrap());
        assert_eq!(e.doc.selected, Some(0));
        assert!(e.nav.filter == PickFilter::Body && e.face.is_none() && e.nav.hit.is_none());
        e.nav.filter = PickFilter::Face;
        e.choose_other(cap);
        assert!(e.current_hit().is_none() && e.selected_surface().unwrap().is_cut());
        e.normal_view();
        assert!(!e.nav.look);
        assert!(e.camera.project([0., 0., 1.])[2] < -0.999);
        for k in 0..2 {
            e.assembly.picking = Some(k);
            e.choose_other(cap);
            assert!(e.assembly.faces[k].is_none());
            assert_eq!(e.assembly.picking, Some(k));
            e.choose_other(back);
            assert_eq!(e.assembly.faces[k], Some((back.body, back.id)));
            assert_eq!(e.assembly.picking, None);
            assert_eq!(e.current_hit().unwrap().id, back.id);
        }
        assert!(e.undo.is_empty());
        Ok(())
    }
    #[test]
    fn view_storage_atomic_rename_and_reopen() {
        let mut d = Document::default();
        let c = Camera {
            roll: 0.5,
            zoom: 1.75,
            pan: [0.2, 0.3],
            style: Style::Hidden,
            lens: Lens::Perspective,
            section: Some((0, 0.4, true)),
            ..Default::default()
        };
        d.views.home = Some(c);
        d.views.save(None, " Паз ", c).unwrap();
        d.views.save(None, "Торец", Camera::default()).unwrap();
        assert!(d.views.save(Some("Паз"), "Торец", c).is_err());
        assert_eq!(d.views.named["Паз"], c);
        d.views
            .save(Some("Паз"), "Сечение", Camera::default())
            .unwrap();
        assert_eq!(d.views.named["Сечение"], c);
        assert_eq!(d.file_format(), "solidarcad.sketch/12");
        let file: File = serde_json::from_slice(&d.bytes().unwrap()).unwrap();
        let d2 = File::restore(file).unwrap();
        assert!(d2.views == d.views);
        let mut data: File = serde_json::from_slice(&d2.bytes().unwrap()).unwrap();
        data.views.home.as_mut().unwrap().section = Some((3, 0., false));
        assert!(File::restore(data).is_err());
    }
    #[test]
    fn shadow_is_never_selectable() {
        let p = part();
        let render = |ground| {
            view::scene(
                &[(&p.mesh, true)],
                Camera {
                    ground,
                    ..Default::default()
                },
                [256, 200],
                None,
            )
        };
        let (img, h) = render(Ground::Off);
        for mode in [Ground::Ellipse, Ground::Projected] {
            let (other, hits) = render(mode);
            assert_eq!(hits, h);
            assert_ne!(img.pixels, other.pixels);
        }
    }
    #[test]
    fn selection_and_measure() {
        let mut nav = Navigation::default();
        nav.pick(Some(0), 1, true);
        assert_eq!(nav.picks, Some(vec![0, 1]));
        nav.pick(Some(1), 0, true);
        assert_eq!(nav.picks, Some(vec![1]));
        let a = Profile::default().sketch_frame();
        let mut b = a;
        b[3][2] = -8.;
        b[2][2] = -1.;
        assert_eq!(planes(a, b), (180., Some(8.)));
        b[2] = [1., 0., 0.];
        assert_eq!(planes(a, b), (90., None));
    }
    #[test]
    fn exact_pick_prunes_ninety_eight_boxes_and_keeps_coincident_faces() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        for i in 0..100 {
            let mut spec = part().spec;
            spec.model_id = i + 1;
            spec.component.pose.t[0] = 50. * i.saturating_sub(1) as f64;
            let p = spec.make().unwrap();
            assert_eq!(p.local_box.unwrap().1[0], 40.);
            assert_eq!(
                p.bounds(0),
                [p.spec.component.pose.t[0], p.spec.component.pose.t[0] + 40.]
            );
            e.doc.parts.push(Rc::new(p));
        }
        let r = Rect::from_min_size(pos2(32., 44.), vec2(1280., 720.));
        e.camera = Camera::default().turned(0., 0.);
        let [x, y, _] = e.scene_projection(r).unwrap().point([20., 10., 10.]);
        let xy = r.min + vec2(x, y);
        let started = std::time::Instant::now();
        for _ in 0..100 {
            let h = e.hits_at(r, xy).unwrap();
            assert!(h.len() >= 2);
            assert_eq!((h[0].body, h[1].body), (0, 1));
            assert_eq!(h[0].point, h[1].point);
        }
        println!(
            "100 picks, 100 parts, 2 coincident: {:?}",
            started.elapsed()
        );
        assert_eq!(
            e.doc
                .parts
                .iter()
                .filter(|p| p.pick_body.get().is_some())
                .count(),
            2
        );
        e.doc.selected = Some(1);
        let picked = e.hits_at(r, xy).unwrap();
        assert_eq!((picked[0].body, picked[1].body), (1, 0));
        e.doc.hidden.push(0);
        assert!(e.hits_at(r, xy).unwrap().iter().all(|h| h.body == 1));
    }
    #[test]
    fn focus_and_flip() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.doc.parts.push(Rc::new(part()));
        e.doc.selected = Some(0);
        let r = Rect::from_min_size(pos2(32., 44.), vec2(720., 600.));
        let target = [15., 12., 10.];
        for lens in [Lens::Parallel, Lens::Perspective, Lens::Hybrid] {
            e.camera = Camera {
                roll: 0.31,
                lens,
                zoom: 1.04,
                pan: [-0.1, 0.05],
                ..Default::default()
            };
            let [u, v, _] = e.scene_projection(r).unwrap().point(target);
            let xy = r.min + vec2(u, v);
            let (_, id) = e.faces_at(r, xy)[0];
            e.face = Some(Support::pick(e.doc.parts[0].local(), id).unwrap());
            let hit = e.hits_at(r, xy).unwrap()[0];
            e.select_hit(hit);
            for sign in [1., -1., 1.] {
                e.normal_view();
                let [x, y, _] = e.scene_projection(r).unwrap().point(target);
                assert!((x - 360.).abs() < 0.01 && (y - 300.).abs() < 0.01);
                assert!(e.camera.project([0., 0., 1.])[2] * sign > 0.999);
                assert_eq!(e.camera.lens, lens);
                assert_eq!(e.camera.zoom, 1.04);
            }
        }
        e.nav.motion = Some(Drag::Pan);
        e.nav.escape();
        assert!(e.nav.motion.is_none());
    }
    #[test]
    fn isolation_pick_through() {
        let a = part();
        let b = Profile {
            tool: Tool::Rect,
            points: vec![[0., 0.], [40., 20.]],
            depth: 10.,
            offset: 15.,
            ..Default::default()
        }
        .make()
        .unwrap();
        let cam = Camera::default().turned(0., 0.);
        let parts = [(&a.mesh, true), (&b.mesh, false)];
        for wire in [true, false] {
            for pick in [true, false] {
                let (img, h) =
                    view::isolate(&parts, 0, cam, [200, 160], wire, pick, None, &[], None);
                let k = 80 * 200 + 100;
                assert_eq!(h[k].0, if pick { 1 } else { 0 });
                assert_eq!(img.pixels[k].a(), 255);
            }
        }
    }
    #[test]
    fn fast_key_release_and_depth_stack() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.doc.parts.push(Rc::new(part()));
        e.doc.selected = Some(0);
        let ctx = Context::default();
        for (i, k) in [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
        ]
        .into_iter()
        .enumerate()
        {
            let events = [true, false]
                .into_iter()
                .map(|pressed| Event::Key {
                    key: k,
                    physical_key: Some(k),
                    pressed,
                    repeat: false,
                    modifiers: if pressed {
                        Modifiers::COMMAND
                    } else {
                        Modifiers::NONE
                    },
                })
                .collect();
            let _ = ctx.run(
                RawInput {
                    events,
                    modifiers: Modifiers::NONE,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        let (r, res) =
                            ui.allocate_exact_size(vec2(600., 400.), Sense::click_and_drag());
                        e.navigate_scene(ui, &res, r)
                    });
                },
            );
            assert_eq!(e.camera.yaw, VIEWS[i].1);
            assert_eq!(e.camera.tilt, VIEWS[i].2);
        }
        let r = Rect::from_min_size(pos2(20., 50.), vec2(600., 400.));
        for lens in [Lens::Parallel, Lens::Perspective] {
            e.camera = e.camera.turned(0., 0.);
            e.camera.lens = lens;
            let hits = e.faces_at(r, r.center());
            assert_eq!(hits.len(), 2);
            let f = Support::pick(e.doc.parts[0].local(), hits[0].1).unwrap();
            assert!(f.frame[2][2] > 0.999);
            e.doc.hidden.push(0);
            assert!(e.faces_at(r, r.center()).is_empty());
            e.doc.hidden.clear();
        }
    }
    #[test]
    fn example_and_axes() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.doc = File::restore(
            serde_json::from_str(include_str!("../../../../examples/view3d.sldrcad")).unwrap(),
        )
        .unwrap();
        assert_eq!(e.doc.views.named.len(), 3);
        assert!((e.doc.parts[0].volume - (48000. + 1164. * std::f64::consts::PI)).abs() < 0.001);
        for top in [true, false] {
            for (_, yaw, tilt) in VIEWS.iter().take(6) {
                e.camera = e.camera.turned(*yaw, *tilt);
                let direction = e.camera.project_axes().map(|a| a[2]);
                e.orient(top);
                e.doc.views.validate().unwrap();
                let i = if top { 4 } else { 0 };
                e.standard_view(i, VIEWS[i].1, VIEWS[i].2);
                for (dir, value) in direction.into_iter().zip(e.camera.project_axes()) {
                    assert!((dir - value[2]).abs() < 1e-4);
                }
            }
        }
        let doc = File::restore(serde_json::from_slice(&e.doc.bytes().unwrap()).unwrap()).unwrap();
        assert!(doc.views == e.doc.views);
    }
    #[test]
    fn six_normals_and_twenty_intermediate_views() {
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    if (x, y, z) == (0, 0, 0) {
                        continue;
                    }
                    let v = [x as f32, y as f32, z as f32];
                    let mut c = Camera::default();
                    c.look(v);
                    let [u, w, d] = c.project(v);
                    assert!(d > 0. && u.abs() < 1e-5 && w.abs() < 1e-5);
                }
            }
        }
    }
}

impl Editor{
    pub(in crate::editor) fn origin_visible(&self)->bool{self.nav.axes}
    pub(in crate::editor) fn viewport_action(&mut self,key:&str){
        match key {
            "comments" => self.nav.review.open = true,
            "named" => self.nav.open = true,
            "origin_view" => self.nav.axes ^= true,
            "measure" => self.nav.measure = true,
            "section" => {
                self.camera.section = if self.camera.section.is_none() {
                    Some((2, 0.5, false))
                } else {
                    None
                };
                self.texture = None;
            }
            "capture" => self.nav.capture.open = true,
            "paint" => self.nav.paint.open = true,
            "print" => self.nav.production.open = true,
            "datums" => self.nav.work.open = true,
            "colors" | "facegroups" => self.view_colors(key == "facegroups"),
            "curvature_comb" | "curvature_map" | "environment_map" | "inspect_draft"
            | "accessibility" | "isocurve" | "zebra" => {
                let mut a = std::mem::take(&mut self.nav.analysis);
                a.activate(
                    &format!("inspect.{}", key.trim_start_matches("inspect_")),
                    self,
                );
                self.nav.analysis = a;
            }
            _=>{
                let id=match key{"variants"=>"inspect.parameter_variants".into(),_=>format!("inspect.{key}")};
                let mut w=std::mem::take(&mut self.nav.work);
                w.choose(self,&id);w.open=true;
                if key!="variants"{let _=w.submit(self);}
                self.nav.work=w;
            }
        }
    }
}

impl Document{
    pub(in crate::editor) fn home_zoom(&self)->Option<f32>{self.views.home.map(|c|c.zoom)}
    #[cfg(test)]
    pub(in crate::editor) fn save_orientation(&mut self,camera:Camera){self.views.home=Some(camera);}
}

impl Document{
    pub(in crate::editor) fn local_frame(&self)->([f64;3],[[f64;3];3]){
        (self.views.frame_origin.unwrap_or_default(), self.views.frame_dirs.unwrap_or_else(||self.views.axes.unwrap_or([[1,0,0],[0,1,0],[0,0,1]]).map(|a|a.map(f64::from))))
    }
    pub(in crate::editor) fn set_local_frame(&mut self,origin:[f64;3],i:usize,j:usize)->Result<()>{
        if i>=6||j>=6||i%3==j%3{return Err("Направления X и Y должны быть перпендикулярны".into());}
        let axis=|k:usize|{let mut v=[0i8;3];v[k%3]=if k>=3{-1}else{1};v};
        let (x,y)=(axis(i),axis(j));
        self.views.frame_dirs=None;
        self.views.axes=Some([x,y,cross(x,y)]);
        self.views.frame_origin=Some(origin);
        Ok(())
    }
}

fn valid_basis([x,y,z]:[[f64;3];3])->bool{
    let unit=|v:[f64;3]|(v.iter().map(|a|a*a).sum::<f64>()-1.).abs()<1e-8;
    unit(x)&&unit(y)&&unit(z)&&(0..3).all(|i|{
        let (j,k)=((i+1)%3,(i+2)%3);
        (x[j]*y[k]-x[k]*y[j]-z[i]).abs()<1e-8
    })
}
impl Document{
    pub(in crate::editor) fn orient_frame(&mut self,origin:[f64;3],dirs:[[f64;3];3])->Result<()> {
        if !valid_basis(dirs)||origin.iter().any(|a|!a.is_finite()||a.abs()>1e6){return Err("Проверьте начало и направления осей".into());}
        self.views.axes=None;
        self.views.frame_dirs=Some(dirs);
        self.views.frame_origin=Some(origin);
        Ok(())
    }
}

impl Editor {
    pub(in crate::editor) fn construction_visible(&self,planes:bool)->bool{
        !self.nav.work.hidden && !(planes && self.nav.work.hide_planes)
    }
}
