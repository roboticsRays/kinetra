use super::*;
mod extrusion;
mod firmware;
mod folder;
#[cfg(windows)]
mod native_files;
mod storage;
#[cfg(test)]
mod sample_audit;
mod exchange;
mod lattice;
mod home;
mod model3;
mod modify;
mod viewport;
mod workspace;
mod updates;
mod settings;
pub(super) use workspace::theme;
use workspace::*;
mod assembly;
mod gpu;
mod model_tree;
mod constraints;
mod detail;
mod topology;
mod binding;
mod drawing;
pub(super) fn draw(input: &str, target: &str) -> Result<()> {
    drawing::batch(input, target, false)
}
pub(super) fn specification(input: &str, target: &str) -> Result<()> {
    drawing::batch(input, target, true)
}
mod atelier;
#[cfg(feature = "manual-audit")]
pub(crate) use atelier::manual::Manual;
pub(super) fn commands(path: &str) -> Result<()> {
    atelier::catalog(path)
}
mod preview;
pub(super) use atelier::export_choice;
pub(super) fn export_sketch(input: &str, target: &str) -> Result<()> {
    let doc = File::load(input)?;
    let spec = doc
        .selected
        .map(|i| &doc.parts[i].spec)
        .or_else(|| doc.sketches.first())
        .ok_or("Нет эскиза")?;
    atelier::batch(spec, target)
}
mod face;
mod project;
pub(super) fn export_configuration(input: &str, name: &str, target: &str) -> Result<()> {
    let doc = File::load(input)?;
    let table = doc
        .views
        .configs
        .as_ref()
        .ok_or("Нет таблицы конфигураций")?;
    doc.resolve_configuration(table, name)?
        .package(std::path::Path::new(target))
}
pub(super) fn export_components(input: &str, target: &str) -> Result<()> {
    File::load(input)?.package(std::path::Path::new(target))
}
use detail::{Controls, Detail, Kind};
use face::{FaceDraft, Feature, Support};
use serde::{Deserialize, Serialize};
use std::rc::Rc;
type Pt = [f64; 2];
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const PAPER: Color32 = Color32::from_rgb(240, 245, 252);
const BLUE: Color32 = Color32::from_rgb(8, 101, 246);
const PLANES: [&str; 3] = ["XY", "XZ", "YZ"];
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Tool {
    #[default]
    Poly,
    Rect,
    Circle,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<model3::Op>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mount: Option<extrusion::Frame>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pull: Option<extrusion::Params>,
    #[serde(skip)]
    variables: Vec<atelier::Variable>,
    #[serde(default)]
    next_stage: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resume_at: Option<u64>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    stage_labels: std::collections::BTreeMap<u64, [String; 2]>,
    #[serde(default)]
    model_id: u64,
    #[serde(default)]
    shared: Option<u64>,
    #[serde(default)]
    suppressed: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    book: Option<atelier::Book>,
    #[serde(default)]
    component: project::Component,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rules: Vec<constraints::Rule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    details: Vec<Detail>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    features: Vec<Feature>,
    plane: usize,
    tool: Tool,
    points: Vec<Pt>,
    depth: f64,
    offset: f64,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            base: None,
            mount: None,
            pull: None,
            variables: vec![],
            next_stage: 0,
            resume_at: None,
            stage_labels: Default::default(),
            model_id: 0,
            shared: None,
            suppressed: vec![],
            book: None,
            component: Default::default(),
            rules: vec![],
            features: vec![],
            details: vec![],
            plane: 0,
            tool: Tool::Poly,
            points: vec![],
            depth: 12.,
            offset: 0.,
        }
    }
}
impl Profile {
    fn outline(&self) -> Vec<Pt> {
        match (self.tool, self.points.as_slice()) {
            (Tool::Rect, &[[x, y], [u, v]]) => vec![[x, y], [u, y], [u, v], [x, v]],
            _ => self.points.clone(),
        }
    }
    fn make(&self) -> Result<Part> {
        let mut spec = self.clone();
        spec.prepare_stages()?;
        spec.resolve_values()?;
        spec.make_resolved()
    }
    fn make_resolved(mut self) -> Result<Part> {
        if self.plane >= 3
            || self.points.len() > 512
            || (self.tool != Tool::Poly && self.points.len() != 2)
        {
            return Err("Неверный профиль".into());
        }
        self.check_rules()?;
        for op in &self.features {
            op.profile().check_rules()?;
        }
        let axes = if self.mount.is_some() {
            "XY"
        } else {
            PLANES[self.plane]
        };
        let (mut body, mut volume) = if let Some(op) = &self.base {
            op.build(&self, None)?
        } else if let Some(b) = &self.book {
            b.extrude_with_params(axes, self.offset, self.depth, self.pull.as_ref())?
        } else {
            solidarcad_step::extrude(
                axes,
                &self.outline(),
                self.tool == Tool::Circle,
                self.offset,
                self.depth,
            )?
        };
        if let Some(frame) = self.mount {
            assembly::Pose::from_frame(frame).apply(&body)?;
        }
        (body, volume) = self.trim_base(body, volume)?;
        if self.features.len() > 64 {
            return Err("Предел — 64 операции на теле".into());
        }
        let depth = self.depth.abs();
        let tessellate = |body: &solidarcad_step::Body, volume: f64| -> Result<Mesh> {
            let (record, _) = body.to_record()?;
            let size = volume.cbrt().max(depth);
            let (plan, stats) =
                solidcore_tess::plan(&record, &MeshTolerance::display_of(size), size)
                    .map_err(|e| format!("{e:?}"))?;
            let (mesh, bad) = plan.evaluate();
            if mesh.triangles.is_empty() || !bad.is_empty() || !stats.unmeshed.is_empty() {
                return Err("Ошибка отображения грани".into());
            }
            Ok(mesh)
        };
        let mut mesh = tessellate(&body, volume)?;
        if self.details.len() > 64
            || self.details.iter().any(|d| d.after > self.features.len())
            || self.details.windows(2).any(|p| p[0].after > p[1].after)
        {
            return Err("Неверная последовательность операций".into());
        }
        let (nf, nd) = self.active_counts()?;
        let base_planes: Vec<_> = self.features[..nf].iter().map(|op| op.base_plane(&mesh)).collect();
        for stage in 0..=nf {
            if stage > 0 && !self.suppressed.contains(&(stage - 1)) {
                let (earlier,rest)=self.features.split_at_mut(stage-1);
                let op=&mut rest[0];
                let (id, name) = (op.id, op.name());
                let problem = |e: Box<dyn std::error::Error>| format!("Шаг #{id} · {name} · {e}");
                let check = if op.pull.is_some() {
                    op.update_local_stop(self.model_id, &mesh)
                } else {
                    op.refresh_support(&mesh, base_planes[stage - 1],earlier,&self.suppressed)
                        .map_err(|e| binding::mark(binding::Slot::Face, e))
                };
                if let Err(e) = check {
                    return Err(binding::stage(e, &self, id, name));
                }
                (body, volume) = detail::apply_feature(body, op).map_err(problem)?;
                mesh = tessellate(&body, volume)?;
            }
            for index in 0..nd {
                let d=&mut self.details[index];
                // Exclusion affects the assembly only. Keep the upstream solid for references.
                if d.after!=stage || d.disabled || matches!(d.kind,Kind::Exclude){continue;}
                if let Kind::Finish{edges,..}=&mut d.kind{
                    detail::EdgeKey::remember_stock(edges,&mesh);
                }
                let d=&self.details[index];
                (body, volume) = d
                    .run(&self, body, &mesh)
                    .map_err(|e| binding::stage(e, &self, d.id, &d.title()))?;
                mesh = tessellate(&body, volume)?;
            }
        }
        // Bounds of the B-rep, before and after placement. Display tessellation
        // does not necessarily sample extrema of circles and trimmed faces.
        let local_box = body.bounds().ok().filter(valid_box);
        let mut part = Part {
            local_box,
            local_shape: Default::default(),
            mesh_box: Default::default(),
            finish_cache: Default::default(),
            world_box: Default::default(),
            pick_body: Default::default(),
            local: None,
            local_body: Rc::new(body),
            array_record: Default::default(),
            world_body: Default::default(),
            spec: self,
            mesh,
            step: Default::default(),
            volume,
        };
        if part.spec.component.pose != assembly::Pose::default() {
            let world = tessellate(part.body()?, volume)?;
            part.local = Some(Rc::new(std::mem::replace(&mut part.mesh, world)));
        }
        Ok(part)
    }
}
type BodyBox = ([f64; 3], [f64; 3]);
fn valid_box((a, b): &BodyBox) -> bool {
    (0..3).all(|k| a[k].is_finite() && b[k].is_finite() && a[k] <= b[k])
}
// The software rasterizer also allocates depth and picking buffers for each
// pixel. Keep these bounded during motion; the first still frame restores
// full detail. Projection, hit testing and grips stay in viewport points.
fn motion_frame(r: Rect, fast: bool, camera: Camera) -> ([usize; 2], Camera) {
    let edge = if fast { 640.0 } else { 900.0 };
    let scale = (edge / r.width().max(r.height())).min(1.0);
    let size = [r.width(), r.height()].map(|v| (v * scale).round().max(2.) as usize);
    (
        size,
        Camera {
            occlusion: false,
            ..camera
        },
    )
}
// Exact model regeneration stays on the UI thread, but a burst of pointer
// events only needs one solve. Releasing the button bypasses the delay.
#[derive(Clone, Copy, Default)]
struct PreviewDelay(Option<f64>);
impl PreviewDelay {
    fn pending(self) -> bool {
        self.0.is_some()
    }

    fn defer(&mut self, ctx: &Context, dragging: bool) -> bool {
        let (now, down, moved) = ctx.input(|i| {
            (
                i.time,
                i.pointer.primary_down(),
                i.pointer.delta() != Vec2::ZERO,
            )
        });
        if dragging && down {
            if moved || self.0.is_none() {
                self.0 = Some(now + 0.075);
            }
            if let Some(deadline) = self.0.filter(|t| *t > now) {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(deadline - now));
                return true;
            }
        }
        self.0 = None;
        false
    }
}
// All tool views use the same deadline. Use logical viewport coordinates
// for grips and ray tests, even when the raster temporarily has fewer pixels.
fn preview_frame(
    ui: &Ui,
    r: Rect,
    fast: bool,
    cam: Camera,
    until: f64,
    dragging: bool,
) -> ([usize; 2], Camera) {
    let remaining = until - ui.input(|s| s.time);
    if remaining > 0. {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(remaining));
    }
    if dragging || remaining > 0. {
        motion_frame(r, fast, cam)
    } else {
        (
            [r.width(), r.height()].map(|n| n.round().max(2.) as usize),
            cam,
        )
    }
}
struct Part {
    local_box: Option<BodyBox>,
    local_shape: Rc<std::cell::OnceCell<assembly::LocalShape>>,
    mesh_box: std::cell::OnceCell<([f32; 3], [f32; 3])>,
    finish_cache: std::cell::RefCell<Option<viewport::ResolvedFinish>>,
    world_box: std::cell::OnceCell<Option<BodyBox>>,
    pick_body: std::cell::OnceCell<solidcraft_engine::kernel::Body>,
    local_body: Rc<solidarcad_step::Body>,
    array_record: std::cell::OnceCell<Rc<str>>,
    world_body: std::cell::OnceCell<Rc<solidarcad_step::Body>>,
    local: Option<Rc<Mesh>>,
    spec: Profile,
    mesh: Mesh,
    step: std::cell::OnceCell<String>,
    volume: f64,
}
impl Part {
    // Display bounds follow the actual samples, which may omit B-rep extrema.
    // All viewport overlays can share them for this immutable placement.
    fn mesh_bounds_3d(&self) -> ([f32; 3], [f32; 3]) {
        *self.mesh_box.get_or_init(|| view::scene_bounds(&[(&self.mesh, false)]))
    }
    // Keep the exact local solid immutable across joint poses. The viewport
    // needs just a mesh. References, measurements and commits need the solid.
    fn body(&self) -> Result<&solidarcad_step::Body> {
        let pose = self.spec.component.pose;
        if pose == assembly::Pose::default() {
            return Ok(&self.local_body);
        }
        if let Some(body) = self.world_body.get() {
            return Ok(body);
        }
        let body = self.local_body.copy()?;
        pose.apply(&body)?;
        Ok(self.world_body.get_or_init(|| Rc::new(body)))
    }
    fn world_box(&self) -> Option<BodyBox> {
        if self.spec.component.pose == assembly::Pose::default() {
            return self.local_box;
        }
        *self.world_box.get_or_init(|| self.body().ok()?.bounds().ok().filter(valid_box))
    }
    // STEP belongs to a specific world placement. Only export and linked
    // projections need the serialization; a failed conversion is retryable.
    fn step(&self) -> Result<&String> {
        if let Some(text) = self.step.get() {
            return Ok(text);
        }
        let text = solidarcad_step::step(self.body()?)?;
        Ok(self.step.get_or_init(|| text))
    }
}
#[derive(Clone, Default)]
struct Document {
    deferred: Vec<(Rc<Part>, bool)>,
    deferred_sketches: Vec<Profile>,
    views: viewport::Views,
    revision: u64,
    variables: Vec<atelier::Variable>,
    drawing: drawing::Settings,
    versions: Vec<Snapshot>,
    sketches: Vec<Profile>,
    hidden: Vec<usize>,
    // Visibility imposed by a join, distinct from the user's saved eye switches.
    join_hidden: std::collections::BTreeSet<u64>,
    parts: Vec<Rc<Part>>,
    selected: Option<usize>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Snapshot {
    #[serde(default)]
    views: viewport::Views,
    #[serde(default)]
    variables: Vec<atelier::Variable>,
    #[serde(default)]
    selected: Option<usize>,
    #[serde(default)]
    drawing: drawing::Settings,
    name: String,
    profiles: Vec<Profile>,
    sketches: Vec<Profile>,
    hidden: Vec<usize>,
}
#[derive(Serialize, Deserialize)]
struct File {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    parameter_workbook: bool,
    #[serde(default)]
    views: viewport::Views,
    #[serde(default)]
    variables: Vec<atelier::Variable>,
    #[serde(default)]
    selected: Option<usize>,
    #[serde(default)]
    drawing: drawing::Settings,
    #[serde(default)]
    versions: Vec<Snapshot>,
    #[serde(default)]
    sketches: Vec<Profile>,
    #[serde(default)]
    hidden: Vec<usize>,
    format: String,
    profiles: Vec<Profile>,
}
impl File {
    fn load(path: &str) -> Result<Document> {
        Self::open_tracked(path).map(|(doc,_)| doc)
    }
    fn open_tracked(path:&str) -> Result<(Document, storage::Baseline)> {
        let (doc, state) = Self::open_disk(path)?;
        Ok((folder::shared::resolve_single(path, doc)?, state))
    }
    fn open_disk(path:&str) -> Result<(Document, storage::Baseline)> {
        use std::io::Read;
        if let Some(dir)=std::path::Path::new(path).parent() {
            storage::journal::ensure_clean(dir)?;
        }
        let mut bytes=Vec::new();
        std::fs::File::open(path)?.take(32_000_001).read_to_end(&mut bytes)?;
        if bytes.len()>32_000_000 {
            return Err("Слишком большой проект".into());
        }
        let file: Self = serde_json::from_slice(&bytes)?;
        let linked = file.parameter_workbook;
        let path = std::path::Path::new(path);
        let mut baseline = storage::Baseline::new(path, &bytes);
        let mut doc = Self::restore(file)?;
        if linked {
            doc.load_parameters(path, &mut baseline)?;
        }
        baseline.base = Some(Rc::new(doc.clone()));
        Ok((doc, baseline))
    }
    fn restore(mut data: Self) -> Result<Document> {
        if !matches!(
            data.format.as_str(),
            "solidarcad.sketch/1"
                | "solidarcad.sketch/2"
                | "solidarcad.sketch/3"
                | "solidarcad.sketch/4"
                | "solidarcad.sketch/5"
                | "solidarcad.sketch/6"
                | "solidarcad.sketch/7"
                | "solidarcad.sketch/8"
                | "solidarcad.sketch/9"
                | "solidarcad.sketch/10"
                | "solidarcad.sketch/11"
                | "solidarcad.sketch/12"
                | "solidarcad.sketch/13"
                | "solidarcad.sketch/14"
                | "solidarcad.sketch/15"
                | "solidarcad.sketch/16"
                | "solidarcad.sketch/17"
                | "solidarcad.sketch/18"
                | "solidarcad.sketch/19"
                | "solidarcad.sketch/20"
                | "solidarcad.sketch/21"
                | "solidarcad.sketch/22"
                | "solidarcad.sketch/23"
                | "solidarcad.sketch/24"
                | "solidarcad.sketch/25"
                | "solidarcad.sketch/26"
                | "solidarcad.sketch/27"
                | "solidarcad.sketch/28"
                | "solidarcad.sketch/29"
                | "solidarcad.sketch/30"
                | "solidarcad.sketch/31"
                | "solidarcad.sketch/32"
                | "solidarcad.sketch/33"
                | "solidarcad.sketch/34"
                | "solidarcad.sketch/35"
                | "solidarcad.sketch/36"
                | "solidarcad.sketch/37"
                | "solidarcad.sketch/38"
                | "solidarcad.sketch/39"
                | "solidarcad.sketch/40"
                | "solidarcad.sketch/41"
                | "solidarcad.sketch/42"
                | "solidarcad.sketch/43"
                | "solidarcad.sketch/44"
                | "solidarcad.sketch/45"
                | "solidarcad.sketch/46"
                | "solidarcad.sketch/47"
                | "solidarcad.sketch/48"
                | "solidarcad.sketch/49"
                | "solidarcad.sketch/50"
                | "solidarcad.sketch/51"
        ) || data.versions.len() > 16
            || data.profiles.len() > 100
            || data.sketches.len() > 100
            || data.hidden.iter().any(|&i| i >= data.profiles.len())
        {
            return Err("Неподдерживаемый проект".into());
        }
        let mut doc = Document::default();
        data.prepare()?;
        data.views.validate()?;
        doc.views = data.views;
        doc.variables = data.variables;
        for s in &data.sketches {
            s.validate_sketch()?;
        }
        doc.drawing = data.drawing;
        doc.versions = data.versions;
        doc.sketches = data.sketches;
        doc.hidden = data.hidden;
        doc.parts = model3::arrays::restore_parts(data.profiles)?;
        doc.selected = data
            .selected
            .filter(|i| *i < doc.parts.len() && !doc.hidden.contains(i))
            .or_else(|| (0..doc.parts.len()).rev().find(|i| !doc.hidden.contains(i)));
        doc.check_sequence()?;
        doc.restore_build_sketches(!matches!(
            data.format.as_str(),
            "solidarcad.sketch/28"
                | "solidarcad.sketch/29"
                | "solidarcad.sketch/30"
                | "solidarcad.sketch/31"
                | "solidarcad.sketch/32"
                | "solidarcad.sketch/33"
                | "solidarcad.sketch/34"
                | "solidarcad.sketch/35"
                | "solidarcad.sketch/36"
                | "solidarcad.sketch/37"
                | "solidarcad.sketch/38"
                | "solidarcad.sketch/39"
                | "solidarcad.sketch/40"
                | "solidarcad.sketch/41"
                | "solidarcad.sketch/42"
                | "solidarcad.sketch/43"
                | "solidarcad.sketch/44"
                | "solidarcad.sketch/45"
                | "solidarcad.sketch/46"
                | "solidarcad.sketch/47"
                | "solidarcad.sketch/48"
                | "solidarcad.sketch/49"
                | "solidarcad.sketch/50"
                | "solidarcad.sketch/51"
        ))?;
        doc.restore_build_datums(!matches!(
            data.format.as_str(),
            "solidarcad.sketch/29"
                | "solidarcad.sketch/30"
                | "solidarcad.sketch/31"
                | "solidarcad.sketch/32"
                | "solidarcad.sketch/33"
                | "solidarcad.sketch/34"
                | "solidarcad.sketch/35"
                | "solidarcad.sketch/36"
                | "solidarcad.sketch/37"
                | "solidarcad.sketch/38"
                | "solidarcad.sketch/39"
                | "solidarcad.sketch/40"
                | "solidarcad.sketch/41"
                | "solidarcad.sketch/42"
                | "solidarcad.sketch/43"
                | "solidarcad.sketch/44"
                | "solidarcad.sketch/45"
                | "solidarcad.sketch/46"
                | "solidarcad.sketch/47"
                | "solidarcad.sketch/48"
                | "solidarcad.sketch/49"
                | "solidarcad.sketch/50"
                | "solidarcad.sketch/51"
        ))?;
        doc.check_build()?;
        doc.solve()?;
        doc.recover_pattern_guides();
        doc.refresh_dimensions(None);
        Ok(doc)
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct DraftState {
    spec: Profile,
    closed: bool,
    cut: Option<bool>,
}
struct Draft {
    backdrop: Option<atelier::Backdrop>,
    sketch_visibility: std::collections::BTreeMap<u64, bool>,
    support_name: Option<String>,
    migrated: Option<Profile>,
    recovery: Option<std::path::PathBuf>,
    reuse: bool,
    studio: Option<Box<atelier::Studio2>>,
    past: Vec<DraftState>,
    future: Vec<DraftState>,
    pending: Option<DraftState>,
    pick: constraints::Selection,
    saved: Option<usize>,
    on_face: Option<FaceDraft>,
    spec: Profile,
    index: Option<usize>,
    closed: bool,
    zoom: f32,
    pan: Vec2,
    snap: bool,
    grid: f64,
    drag: Option<usize>,
    input: Pt,
}
impl Draft {
    fn new(spec: Profile, index: Option<usize>) -> Self {
        let closed = !spec.points.is_empty();
        let mut d = Self {
            backdrop: None,
            sketch_visibility: Default::default(),
            support_name: None,
            migrated: None,
            recovery: None,
            reuse: false,
            studio: None,
            past: vec![],
            future: vec![],
            pending: None,
            pick: Default::default(),
            saved: None,
            on_face: None,
            spec,
            index,
            closed,
            zoom: 4.,
            pan: Vec2::ZERO,
            snap: false,
            grid: 5.,
            drag: None,
            input: [0., 0.],
        };
        d.fit();
        d
    }
    fn fit(&mut self) {
        if let Some(a) = &self.studio {
            a.zoom_fit(&mut self.zoom, &mut self.pan, self.on_face.as_ref());
            return;
        }
        self.pan = Vec2::ZERO;
        self.zoom = 4.;
        if let Some(fd) = &self.on_face {
            let half = fd
                .support
                .patches
                .iter()
                .flatten()
                .flatten()
                .map(|x| x.abs())
                .fold(1e-4, f64::max);
            self.zoom = (160. / half as f32).clamp(0.001, 100.);
            return;
        }
        if self.spec.points.is_empty() {
            return;
        }
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in &self.spec.points {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if self.spec.tool == Tool::Circle && self.spec.points.len() == 2 {
            let [x, y] = self.spec.points[0];
            let [u, v] = self.spec.points[1];
            let r = (x - u).hypot(y - v);
            lo = [x - r, y - r];
            hi = [x + r, y + r];
        }
        self.zoom = (330. / (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.) as f32).clamp(0.001, 100.);
        self.pan = vec2(-(hi[0] + lo[0]) as f32, (hi[1] + lo[1]) as f32) * self.zoom * 0.5;
    }
    fn add(&mut self, p: Pt) {
        if self.closed || self.spec.points.len() >= 512 {
            return;
        }
        if self.spec.points.len() >= 3 && self.spec.points[0] == p {
            self.closed = true;
            return;
        }
        if self.spec.points.last() != Some(&p) {
            self.spec.points.push(p);
        }
        if self.spec.tool != Tool::Poly && self.spec.points.len() == 2 {
            self.closed = true
        }
    }
    fn back(&mut self) {
        if !self.closed || self.spec.tool != Tool::Poly {
            self.spec.points.pop();
            let n = self.spec.points.len();
            self.spec.rules.retain(|r| r.valid_for(n));
            self.pick = Default::default();
        }
        self.closed = false;
        self.drag = None;
    }
    fn screen(&self, c: Pos2, p: Pt) -> Pos2 {
        c + self.pan + vec2(p[0] as f32, -p[1] as f32) * self.zoom
    }
    #[cfg(test)]
    fn canvas(&mut self, ui: &mut Ui) {
        self.sketch_surface(ui, false, false, false, |_, _, _, _| {});
    }
    fn sketch_surface(
        &mut self,
        ui: &mut Ui,
        pan_tool: bool,
        hide_geometry: bool,
        hide_axes: bool,
        background: impl FnOnce(&mut Draft, &Painter, Rect, bool),
    ) {
        let (r, res) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let paint = ui.painter_at(r);
        let c = r.center();
        let initial = self.studio.as_mut().is_some_and(|s| {
            s.resize(
                r.size(),
                &mut self.zoom,
                &mut self.pan,
                self.on_face.as_ref(),
            )
        });
        if pan_tool && res.dragged_by(PointerButton::Primary) || res.dragged_by(PointerButton::Secondary) || res.dragged_by(PointerButton::Middle) {
            self.pan += res.drag_delta();
        }
        let pointer = res.interact_pointer_pos().or_else(|| res.hover_pos());
        if let Some(mouse) =
            pointer.filter(|_| res.hovered() && !initial && ui.input(|i| i.focused))
        {
            let old = self.zoom;
            self.zoom =
                (old * (ui.input(|i| i.smooth_scroll_delta.y) * 0.004).exp()).clamp(0.001, 150.);
            if self.zoom != old {
                self.pan = mouse - c - (mouse - c - self.pan) * (self.zoom / old);
            }
        }
        background(self, &paint, r, initial);
        let origin = c + self.pan;
        let mut spacing = self.grid as f32 * self.zoom;
        while spacing < 12. {
            spacing *= 2.;
        }
        for k in 0..2 {
            let mut x = r.min[k] + (origin[k] - r.min[k]).rem_euclid(spacing);
            while x < r.max[k] && self.studio.as_ref().is_none_or(|a| a.grid_visible()) {
                let (mut a, mut b) = (r.min, r.max);
                a[k] = x;
                b[k] = x;
                paint.line_segment(
                    [a, b],
                    Stroke::new(
                        1.,
                        if ((x - origin[k]) / spacing).round().rem_euclid(5.) == 0. {
                            Color32::from_rgb(88, 127, 178).gamma_multiply(0.29)
                        } else {
                            Color32::from_rgb(98, 139, 193).gamma_multiply(0.16)
                        },
                    ),
                );
                x += spacing;
            }
            let (mut a, mut b) = (r.min, r.max);
            if hide_axes{continue;}
            a[k] = origin[k];
            b[k] = origin[k];
            paint.line_segment(
                [a, b],
                Stroke::new(
                    1.1,
                    if k == 0 {
                        Color32::from_rgb(74,203,162)
                    } else {
                        Color32::from_rgb(255,131,144)
                    },
                ),
            );
        }
        let (u, v) = self.axis_labels();
        if let (Some(a), Some(b)) = (&mut self.studio, &mut self.spec.book) {
            if !hide_axes {
                paint.text(pos2(r.right()-20.,origin.y-16.),Align2::CENTER_CENTER,u,FontId::proportional(14.),Color32::from_rgb(243,69,87));
                paint.text(pos2(origin.x+14.,r.top()+18.),Align2::CENTER_CENTER,v,FontId::proportional(14.),ui.colors().good);
            }
            if hide_geometry { return; }
            let mut input=res.clone();
            if pan_tool{
                res.on_hover_cursor(CursorIcon::Grab);
                input=ui.interact(Rect::NOTHING,ui.id().with("hand"),Sense::hover());
                input.rect=r;
            }
            a.sketch_axes_hidden = hide_axes;
            a.sketch_axis_labels = [u,v];
            a.canvas(ui, &paint, &input, b, origin, self.zoom, self.grid, self.snap);
            return;
        }
        let mut ghost = None;
        if let Some(mouse) = pointer {
            let q = (mouse - origin) / self.zoom;
            let snap = |v: f32| {
                let v = v as f64;
                if self.snap {
                    (v / self.grid).round() * self.grid
                } else {
                    (v * 1000.).round() / 1000.
                }
            };
            let pt = [snap(q.x), snap(-q.y)];
            let hit = |pos: Pos2| {
                self.spec
                    .points
                    .iter()
                    .position(|&p| self.screen(c, p).distance(pos) < 9.)
            };
            let under_mouse = hit(mouse);
            if res.drag_started_by(PointerButton::Primary) {
                self.drag = ui.input(|i| i.pointer.press_origin()).and_then(hit);
            }
            if res.dragged_by(PointerButton::Primary) {
                let old = self.spec.points.clone();
                if let Some(v) = self.drag.and_then(|i| self.spec.points.get_mut(i)) {
                    *v = pt;
                    self.constrain_edit(old);
                }
            } else if res.clicked() {
                if self.closed
                    && let Some(i) = under_mouse
                {
                    if self.pick.next {
                        self.pick.b = i
                    } else {
                        self.pick.a = i
                    }
                    self.pick.next = !self.pick.next;
                } else if under_mouse == Some(0) && self.spec.points.len() >= 3 {
                    self.closed = true;
                } else {
                    self.add(pt);
                }
            }
            if !self.closed {
                ghost = Some(pt);
            }
            paint.text(
                r.right_bottom() - vec2(16., 16.),
                Align2::RIGHT_BOTTOM,
                format!("{:.2}   /   {:.2} мм", pt[0], pt[1]),
                FontId::monospace(14.),
                ui.colors().ink,
            );
        }
        if res.drag_stopped() {
            self.drag = None;
        }
        let mut preview = self.spec.clone();
        if let Some(p) = ghost {
            preview.points.push(p);
        }
        let path = preview.outline();
        let pts: Vec<_> = path.iter().map(|&p| self.screen(c, p)).collect();
        let stroke = Stroke::new(2.4, if self.closed { ui.colors().accent } else { ui.colors().accent });
        if preview.tool == Tool::Circle && pts.len() == 2 {
            paint.circle_stroke(pts[0], pts[0].distance(pts[1]), stroke);
            paint.line_segment([pts[0], pts[1]], Stroke::new(1., ui.colors().muted));
        } else if pts.len() > 1 {
            if self.closed || preview.tool == Tool::Rect {
                paint.add(Shape::closed_line(pts, stroke));
            } else {
                paint.add(Shape::line(pts, stroke));
            }
        }
        for (i, &p) in self.spec.points.iter().enumerate() {
            let pos = self.screen(c, p);
            paint.circle(pos, if i == 0 { 6. } else { 4. }, Color32::WHITE, stroke);
            paint.text(
                pos + vec2(8., -6.),
                Align2::LEFT_BOTTOM,
                (i + 1).to_string(),
                FontId::monospace(12.),
                ui.colors().ink,
            );
        }
        self.marks(&paint, c);
        if let Some(p) = ghost {
            paint.circle_filled(self.screen(c, p), 4., ui.colors().accent);
        }
        paint.text(
            r.left_top() + vec2(16., 15.),
            Align2::LEFT_TOP,
            format!(
                "{}   /   Сетка {} мм",
                if self.on_face.is_some() {
                    "Грань U/V"
                } else {
                    PLANES[self.spec.plane]
                },
                self.grid
            ),
            FontId::proportional(15.),
            ui.colors().ink,
        );
    }
}

pub struct Editor {
    binding: Option<Box<binding::Picker>>,
    sk_ui: atelier::workbench::State,
    step_list: Option<atelier::StepList>,
    step_copy: String,
    nav: viewport::Navigation,
    model_tool: Option<model3::Panel>,
    scene_input: model3::keyboard::Input,
    last_action: Option<&'static str>,
    parameter_text: String,
    picking_plane: bool,
    pull: Option<extrusion::Command>,
    last_sketch: Option<u64>,
    repair: atelier::Repair,
    recovery: atelier::RecoveryPanel,
    config_panel: Option<atelier::configurations::ConfigPanel>,
    parameter_panel: Option<Vec<atelier::Variable>>,
    next_revision: u64,
    saved_revision: u64,
    baseline: Option<storage::Baseline>,
    checkpoint: folder::recovery::Checkpoint,
    model_recovery: folder::recovery::Panel,
    sessions: folder::session::Sessions,
    shell: Workspace,
    folder: Option<folder::Project>,
    uses_report: Option<Vec<folder::Usage>>,
    project_form: Option<folder::Form>,
    exchange: Option<exchange::Dialog>,
    code: firmware::Program,
    sheet: drawing::WindowState,
    assembly: assembly::Assembly,
    project: project::Panel,
    controls: Controls,
    face: Option<Support>,
    sketch_overlay: atelier::SketchOverlay,

    plate: Studio,
    legacy: bool,
    doc: Document,
    undo: Vec<Document>,
    redo: Vec<Document>,
    draft: Option<Draft>,
    plane: usize,
    camera: Camera,
    texture: Option<(Camera, [usize; 2], gpu::SceneTexture)>,
    gpu: Option<gpu::Viewport>,
    message: String,
    path: String,
    export: String,
    solo: bool,
}
impl Editor {
    fn request_switch(&mut self, source: String, destination: String) {
        if self.has_pending_changes() {
            self.project.switch = Some((source, destination));
        } else {
            self.switch_project(source, destination);
        }
    }
    fn switch_project(&mut self, source: String, destination: String) {
        if let Err(e) = self.load_workspace(&source, &destination) {
            self.message = e.to_string();
        }
    }
    pub(super) fn open_project(&mut self, path: &str) {
        self.switch_project(path.into(), path.into());
    }
    pub(super) fn open_revolution(&mut self, path: &str) {
        match self.load_workspace(path, path) {
            Ok(_) => self.revolve_sketch(),
            Err(e) => self.message = e.to_string(),
        }
    }
    pub(super) fn open_pipe(&mut self, path: &str) {
        match self.load_workspace(path, path) {
            Ok(()) => self.solid_action("pipe"),
            Err(e) => self.message = e.to_string(),
        }
    }
    pub(super) fn open_extrusion(&mut self, path: &str) {
        if let Err(e) = self.load_workspace(path, path) {
            self.message = e.to_string();
            return;
        }
        let body = self
            .doc
            .selected
            .filter(|&i| self.doc.parts[i].spec.pull.is_some())
            .or_else(|| self.doc.parts.iter().position(|p| p.spec.pull.is_some()));
        self.begin_pull(body.map(|i| (i, None)));
    }
    pub fn new(plate: Studio) -> Self {
        Self {
            binding: None,
            sk_ui: Default::default(),
            step_list: None,
            step_copy: String::new(),
            nav: Default::default(),
            model_tool: None,
            scene_input: Default::default(),
            last_action: None,
            parameter_text: String::new(),
            picking_plane: false,
            pull: None,
            last_sketch: None,
            plate,
            repair: Default::default(),
            recovery: Default::default(),
            config_panel: None,
            parameter_panel: None,
            next_revision: 0,
            saved_revision: 0,
            baseline: None,
            checkpoint: Default::default(),
            model_recovery: Default::default(),
            sessions: Default::default(),
            shell: Workspace::default(),
            folder: None,
            uses_report: None,
            project_form: None,
            exchange: None,
            code: Default::default(),
            sheet: Default::default(),
            assembly: Default::default(),
            project: Default::default(),
            legacy: false,
            controls: Controls::default(),
            face: None,
            sketch_overlay: Default::default(),

            doc: Document::default(),
            undo: vec![],
            redo: vec![],
            draft: None,
            plane: 0,
            camera: Camera::default(),
            texture: None,
            gpu: None,
            message: String::new(),
            path: "Деталь.sldrcad".into(),
            export: "Тело.step".into(),
            solo: false,
        }
    }
    fn change(&mut self, doc: Document) {
        self.change_model(doc, true);
    }
    // A valid solid can still fail contact, configuration or lattice checks
    // during commit. Keep the editable draft and the actual error in that case.
    fn apply_rebuilt_model(&mut self, doc: Document) -> bool {
        let before = self.next_revision;
        self.change(doc);
        self.next_revision != before
    }
    fn change_model(&mut self, mut doc: Document, track_link_edits: bool) {
        if doc.local_frame() != self.doc.local_frame()
            && (doc.parts.iter().filter_map(|p| p.spec.base.as_ref())
                .any(|op| op.pattern_bindings().any(|b| b.is_frame()))
                || doc.views.empty_patterns.values().any(|d| d.guides.iter().flatten()
                    .filter_map(|g| g.binding.as_ref()).any(|b| b.is_frame())))
            && let Err(e) = doc.solve_edited_inputs()
        {
            self.message = e.to_string();
            return;
        }
        if let Err(e) = doc.sync_drives(&self.doc) {
            self.message = e.to_string();
            return;
        }
        if let Err(e) = doc.check_contacts(&self.doc) {
            self.message = e.to_string();
            return;
        }
        doc.remember_position(&self.doc);
        if track_link_edits {
            doc.track_local_edits(&self.doc);
        }
        self.commit_document(doc);
    }
    fn commit_document(&mut self, mut doc: Document) {
        if !self.begin_edit() { return; }
        if let Err(e) = self.check_shared_history(&doc) {
            self.message = e.to_string();
            return;
        }
        doc.prune_drives();
        doc.capture_component_members(&self.doc);
        doc.sync_join_visibility();
        doc.views.supports.retain(|id, _| {
            doc.sketches
                .iter()
                .chain(&doc.deferred_sketches)
                .any(|s| s.model_id == *id)
        });
        doc.views.materials.retain(|id,_|doc.parts.iter().chain(doc.deferred.iter().map(|(p,_)|p)).any(|p|p.spec.model_id==*id));
        doc.views.production.retain(|id, _| {
            doc.parts
                .iter()
                .chain(doc.deferred.iter().map(|(p, _)| p))
                .any(|b| b.spec.model_id == *id)
        });
        doc.views.finishes.retain(|id, _| {
            doc.parts
                .iter()
                .chain(doc.deferred.iter().map(|(p, _)| p))
                .any(|b| b.spec.model_id == *id)
        });
        doc.sync_sequence(&self.doc);
        doc.sync_build(&self.doc);
        if let Err(e) = doc.track_configuration_edits(&self.doc) {
            self.message = format!("Изменение не применено · {e}");
            return;
        }
        // A rigid placement of the very same immutable solid only changes
        // its frame. Validate that frame now, and materialize the world B-rep
        // on the first exact query. New and rebuilt bodies still go through
        // the kernel before they enter the history.
        if let Err(e) = doc.check_build().and_then(|_| {
            doc.parts.iter().enumerate().try_for_each(|(i, part)| {
                let same = self.doc.parts.get(i).is_some_and(|old| {
                    part.spec.model_id == old.spec.model_id && Rc::ptr_eq(&part.local_body, &old.local_body)
                });
                #[cfg(test)]
                let same = same && assembly::BANK_VARIANT.get() == "current";
                if same {
                    part.spec.component.pose.validate()
                } else {
                    part.body().map(|_| ())
                }
            })
        }) {
            self.message = format!("Изменение не применено · {e}");
            return;
        }
        doc.sync_items();
        doc.refresh_dimensions(Some(&self.doc));
        if let Err(err) = doc.refresh_lattices(&self.doc) {
            self.message = format!("Изменение не применено · {err}");
            return;
        }
        self.nav.reset_selection();
        self.step_list = None;
        self.cancel_model_tool();
        self.config_panel = None;
        self.parameter_panel = None;
        self.binding = None;
        self.next_revision += 1;
        doc.revision = self.next_revision;
        self.sheet.invalidate();
        self.assembly.clear();
        self.project.changed();
        self.undo.push(std::mem::replace(&mut self.doc, doc));
        if self.undo.len() > 40 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.controls = Controls::default();
        self.face = None;
        self.nav.hit = None;
        self.texture = None;
        self.solo = false;
    }
    fn edit(&mut self, index: Option<usize>, tool: Tool) {
        if !self.begin_edit() { return; }
        if let Some(i) = index
            && let Some(base) = self.doc.parts[i].spec.base.clone()
        {
            self.edit_model(i, None, base);
            return;
        }
        self.cancel_model_tool();
        self.shell.mode = WorkspaceMode::Model;
        self.controls = Controls::default();
        self.face = None;
        self.nav.hit = None;
        self.texture = None;
        if let Some(i) = index
            && let Some(id) = self.doc.parts[i].spec.shared
            && let Some(k) = self.doc.sketches.iter().position(|v| v.model_id == id)
        {
            self.edit_saved_sketch(k);
            return;
        }
        let spec = index
            .map(|i| self.doc.parts[i].spec.clone())
            .unwrap_or(Profile {
                tool,
                plane: self.plane,
                ..Default::default()
            });
        self.plane = spec.plane;
        self.draft = Some(Draft::new(spec, index));
        self.message.clear();
    }
    fn commit(&mut self) {
        let Some(d) = &self.draft else { return };
        if d.unfinished() {
            self.message = "Сначала завершите команду или нажмите Esc".into();
            return;
        }
        if !d.closed {
            self.message = "Сначала замкните профиль".into();
            return;
        }
        if d.index.is_none() && self.doc.parts.len() >= 100 {
            self.message = "Предел проекта — 100 тел".into();
            return;
        }
        if d.migration_unchanged() && d.index.is_some() {
            self.draft = None;
            self.message.clear();
            return;
        }
        let mut next = self.result_spec(d);
        next.seed(&self.doc.variables);
        let source = d
            .saved
            .filter(|_| d.reuse || self.doc.used_by_body(d.spec.model_id));
        if source.is_some() {
            next.shared = Some(d.spec.model_id);
            next.model_id = 0;
        }
        if next.model_id == 0 {
            next.model_id = self.doc.next_id();
        }
        if let Some(id) = next.shared
            && source.is_none()
            && !self.doc.matches_source(&next, id)
        {
            self.message =
                "Геометрию связанного эскиза нужно менять в дереве эскизов. Можно отключить связь."
                    .into();
            return;
        }
        if d.index
            .is_some_and(|i| self.doc.parts.get(i).is_some_and(|p| p.spec == next))
        {
            self.draft = None;
            self.message.clear();
            return;
        }
        let mut doc = self.doc.clone();
        if let Some(k) = d.saved {
            if source.is_some() {
                doc.sketches[k] = d.spec.clone()
            } else {
                doc.sketches.remove(k);
            }
        }
        let row = d.index.unwrap_or(doc.parts.len());
        doc.hidden.retain(|&x| x != row);
        doc.selected = Some(row);
        let rebuilt = if d.index.is_some() {
            doc.edit_profile(row, next)
        } else {
            next.make().and_then(|part| {
                doc.parts.push(Rc::new(part));
                if d.saved.is_some() {
                    doc.solve_edited_inputs()
                } else {
                    doc.solve()
                }
            })
        };
        if let Err(e) = rebuilt {
            self.offer_binding(&*e);
            self.message = format!("Ошибка построения · {e}");
            return;
        }
        if self.apply_rebuilt_model(doc) {
            self.camera = Camera::default();
            self.draft = None;
            self.message = format!("Тело {} перестроено", self.doc.selected.unwrap_or(row) + 1);
        }
    }
    fn file(&mut self, mode: u8) -> Result<()> {
        if matches!(mode, 1 | 3) && let Some(who)=self.edit_owner() && !self.has_pending_changes() {
            return Err(format!("Только просмотр · редактирует {who}").into());
        }
        if matches!(mode, 1 | 3) && self.shared_save_needed() {
            return self.save_all();
        }
        if matches!(mode, 1 | 3) && self.folder.is_some() {
            self.take_edit()?;
            self.verify_edit()?;
        }
        let path = if mode == 2 {
            self.export.trim()
        } else {
            self.path.trim()
        };
        let file = std::path::PathBuf::from(path);
        let ext = file
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if mode == 2 {
            if !matches!(ext.as_str(), "step" | "stp") {
                return Err("Укажите расширение .step".into());
            }
        } else if ext != "sldrcad" {
            return Err("Укажите расширение .sldrcad".into());
        }
        if mode == 0 {
            let (doc, baseline) = File::open_tracked(path)?;
            self.change(doc);
            self.baseline = Some(baseline);
            self.saved_revision = self.doc.revision;
            self.project.saved();
            self.camera = Camera::default();
            return Ok(());
        }
        if mode == 2 {
            let step = self.doc.parts[self.doc.selected.ok_or("Выберите тело")?].step()?;
            project::write_file(&file, step.as_bytes(), false)?;
        } else {
            let baseline = self.baseline.as_ref().filter(|b| mode == 3 && b.expected(&file).is_some());
            let expected = match (mode, baseline) {
                (3, Some(b)) => b.expected(&file),
                (3, None) => Some(storage::current(&file)?.ok_or("Выберите обычный файл")?),
                _ => None,
            };
            let mut save = storage::Batch::default();
            let state = self.doc.stage_model(&mut save, &file, expected, baseline)?;
            if let Some(p) = &self.folder {
                save.depend_on(p.root.join("project.sldrproj"),p.shared.version().0);
                save.commit_project(&p.root)?;
            } else {save.commit()?;}
            self.baseline = Some(state);
            self.checkpoint.finish();
            self.saved_revision = self.doc.revision;
            self.project.saved();
            self.remember(self.project_location());
            self.release_idle_edits();
        }
        Ok(())
    }
    fn save_as(&mut self, path: String) {
        if path.trim().is_empty() {
            self.message = "Введите имя модели".into();
            return;
        }
        let target = std::path::Path::new(&path);
        let confirmed = target.extension().is_some();
        let path = if target.extension().is_none() {
            target.with_extension("sldrcad").display().to_string()
        } else if path.to_lowercase().ends_with(".sldrcad") {
            path
        } else {
            self.message = "Укажите файл .sldrcad".into();
            return;
        };
        if self.folder.is_some() {
            self.message = match self.save_copy(&path) {
                Ok(()) => "Копия сохранена".into(),
                Err(e) => e.to_string(),
            };
            return;
        }
        let target = std::path::Path::new(&path);
        let exists = target.exists();
        if exists && target.parent().is_some_and(|p| p.join("project.sldrproj").is_file()) {
            self.message = "Откройте деталь через проект или сохраните под новым именем".into();
            return;
        }
        // The native Save dialog has its own overwrite confirmation.
        if exists && (!cfg!(windows) || !confirmed) {
            self.project.replace = Some(path);
            return;
        }
        let old = std::mem::replace(&mut self.path, path);
        match self.file(if exists { 3 } else { 1 }) {
            Ok(()) => self.message = "Файл сохранён".into(),
            Err(e) => {
                self.path = old;
                self.message = e.to_string();
            }
        }
    }
    fn io(&mut self, mode: u8) {
        let mode = if mode == 1 {
            let tracked = self.baseline.as_ref()
                .is_some_and(|b| b.expected(std::path::Path::new(&self.path)).is_some());
            if self.folder.is_none() && !tracked {
                self.shell.save_path = Some(self.path.clone());
                return;
            }
            3
        } else {
            mode
        };
        self.message = match self.file(mode) {
            Ok(()) => if mode == 0 {
                "Проект открыт"
            } else {
                "Файл сохранён"
            }
            .into(),
            Err(e) => format!("{e}"),
        };
    }
    fn ribbon(&mut self, ui: &mut Ui) {
        if self.draft.is_none() {
            self.model_bar(ui);
            return;
        }
        if self.draft.as_ref().is_some_and(|d| d.studio.is_some()) {
            self.studio_bar(ui);
            return;
        }
        ui.spacing_mut().item_spacing = vec2(6., 6.);

        let mut save_sketch = false;
        ui.horizontal_wrapped(|ui| {
            let button = |ui: &mut Ui, s: &str, enabled: bool| {
                ui.add_enabled(enabled, Button::new(s).min_size(vec2(0., 32.)))
                    .clicked()
            };

            for (tool, name) in [
                (Tool::Poly, "Ломаная"),
                (Tool::Rect, "Прямоугольник"),
                (Tool::Circle, "Окружность"),
            ] {
                let active = self.draft.as_ref().is_some_and(|d| d.spec.tool == tool);
                if tool_button(ui, tool, name, active) {
                    if let Some(d) = &mut self.draft {
                        if d.spec.points.is_empty() {
                            d.spec.tool = tool;
                            self.message.clear();
                        } else if !active {
                            self.message =
                                "Сначала очистите контур или завершите текущую операцию".into();
                        }
                    }
                }
            }
            ui.separator();
            if let Some(d) = &mut self.draft {
                if button(ui, "Расширенный эскиз", d.closed) {
                    match d.upgrade() {
                        Ok(()) => self.message.clear(),
                        Err(e) => self.message = e.to_string(),
                    }
                }
                if button(ui, "Отменить", !d.past.is_empty()) {
                    d.rewind(false)
                }
                if button(ui, "Повторить", !d.future.is_empty()) {
                    d.rewind(true)
                }
                if button(ui, "Назад", !d.spec.points.is_empty()) {
                    d.back();
                }
                if button(ui, "Замкнуть", !d.closed && d.spec.points.len() >= 3) {
                    d.closed = true;
                }
                if button(ui, "Очистить", !d.spec.points.is_empty()) {
                    d.spec.points.clear();
                    d.spec.rules.clear();
                    d.pick = Default::default();
                    d.closed = false;
                    self.message.clear();
                }
                save_sketch = button(ui, "Завершить эскиз", d.closed);
                if button(ui, "Отмена", true) {
                    self.draft = None;
                    self.message.clear();
                }
            }
        });
        if save_sketch {
            self.finish_sketch();
        }
    }
    fn tree(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
            icon(ui, "FolderOpen", r);
            ui.add(Label::new(RichText::new(stem(&self.path)).size(16.).strong()).truncate());
        });
        ui.separator();
        let show_planes = ui.ctx().screen_rect().height() >= 780. || self.picking_plane;
        if show_planes {
            heading(ui, "НАЧАЛО КООРДИНАТ");
            for (i, s) in ["XY    Сверху", "XZ    Спереди", "YZ    Справа"]
                .into_iter()
                .enumerate()
            {
                if ui
                    .add_enabled_ui(
                        !self.draft.as_ref().is_some_and(|d| d.on_face.is_some()),
                        |ui| nav_row(ui, "Plane", s, self.picking_plane && self.plane == i, 30.),
                    )
                    .inner
                    .clicked()
                {
                    self.controls = Controls::default();
                    self.face = None;
                    self.nav.hit = None;
                    self.texture = None;
                    self.plane = i;
                    if self.picking_plane {
                        self.create_sketch();
                        return;
                    }
                    if let Some(d) = &mut self.draft {
                        d.change_sketch_plane(i);
                        self.plane = d.spec.plane;
                    } else {
                        self.camera = Camera {
                            yaw: if i == 2 {
                                -std::f32::consts::FRAC_PI_2
                            } else {
                                0.
                            },
                            tilt: if i == 0 {
                                0.
                            } else {
                                std::f32::consts::FRAC_PI_2
                            },
                            zoom: 1.,
                            ..Default::default()
                        };
                    }
                }
            }
            ui.separator();
        }
        self.sketch_tree(ui);
        if self.pull.is_some() && self.doc.parts.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            heading(ui, &format!("ТЕЛА    /    {}", self.doc.parts.len()));
            if self.draft.is_none()
                && self.pull.is_none()
                && !self.picking_plane
                && self.model_tool.is_none()
            {
                self.browser_menu(ui);
            }
        });
        let mut edit = None;
        let mut pull_edit = None;
        let mut revision = None;
        let mut detail_action = None;
        ui.add_enabled_ui(
            self.draft.is_none() && self.pull.is_none() && !self.picking_plane,
            |ui| {
                let mut collapsed = None;
                for (i, depth) in self.doc.component_rows() {
                    if self.shell.tree_filter.is_empty() && collapsed.is_some_and(|n| depth > n) {
                        continue;
                    }
                    collapsed = None;
                    let p = &self.doc.parts[i];
                    if !self.shell.tree_filter.is_empty()
                        && !p
                            .spec
                            .component
                            .group
                            .to_lowercase()
                            .contains(&self.shell.tree_filter.to_lowercase())
                        && !self
                            .doc
                            .name(i)
                            .to_lowercase()
                            .contains(&self.shell.tree_filter.to_lowercase())
                    {
                        continue;
                    }
                    let n = i + 1;
                    let sel = self.doc.selected == Some(i);
                    let mut expanded = ui
                        .data_mut(|d| d.get_temp::<bool>(self.expand_key(i)))
                        .unwrap_or(sel || self.doc.parts.len() <= 3);
                    let node = ui
                        .horizontal(|ui| {
                            if depth > 0 {
                                ui.add_space((depth.min(6) * 12) as f32);
                            }
                            if ui.small_button(if expanded { "−" } else { "+" }).clicked() {
                                expanded = !expanded;
                                ui.data_mut(|d| d.insert_temp(self.expand_key(i), expanded));
                            }
                            workspace::body_row(
                                ui,
                                if self.doc.hidden.contains(&i) {
                                    "EyeOff"
                                } else if !p.spec.component.group.is_empty() {
                                    "Boxes"
                                } else {
                                    "Box"
                                },
                                &self.doc.name(i),
                                self.body_highlighted(i),
                            )
                        })
                        .inner;
                    if !expanded {
                        collapsed = Some(depth);
                    }
                    if self.doc.hidden.contains(&i) {
                        if node.clicked() {
                            self.project.reveal = Some(i)
                        }
                        continue;
                    }
                    if node.clicked() {
                        self.nav
                            .pick(self.doc.selected, i, ui.input(|s| s.modifiers.command));
                        let leader = self.nav.group_leader(i);
                        self.doc.selected = Some(leader);
                        self.plane = self.doc.parts[leader].spec.plane;
                        self.controls = Controls::default();
                        self.face = None;
                        self.nav.hit = None;
                        self.texture = None;
                        self.message.clear();
                    }
                    if viewport::local_double_click(
                        &node,
                        PointerButton::Primary,
                        Some(p.spec.model_id),
                    ) {
                        edit = Some(i)
                    }
                    if !expanded {
                        continue;
                    }
                    if !p.spec.component.group.is_empty() {
                        ui.small(format!("  Группа · {}", p.spec.component.group));
                    }
                    if let Some(op) = &p.spec.base {
                        if ui.selectable_label(false, op.title()).clicked() {
                            edit = Some(i)
                        }
                        if let Some(id) = p.spec.shared
                            && let Some(k) = self.doc.sketches.iter().position(|v| v.model_id == id)
                        {
                            ui.small(format!("  Из эскиза {}", k + 1));
                        }
                    } else {
                        if ui
                            .selectable_label(
                                false,
                                match p.spec.pull.as_ref().and_then(|p| p.angle()) {
                                    Some(a) => format!("Вращение {n} · {a}°"),
                                    None => format!("Выдавливание {n} · {} мм",
                                        (p.spec.depth.abs() * 1000.).round() / 1000.),
                                },
                            )
                            .on_hover_text("Изменить параметры операции")
                            .clicked()
                        {
                            pull_edit = Some(i);
                        }
                        let source = p
                            .spec
                            .shared
                            .and_then(|id| self.doc.sketches.iter().position(|s| s.model_id == id))
                            .map_or(n, |k| k + 1);
                        let plane = self.doc.plane_name(&p.spec);
                        if ui
                            .selectable_label(
                                false,
                                if p.spec.book.is_some() {
                                    format!("  Эскиз {source} · {plane} · Параметры")
                                } else {
                                    format!(
                                        "  Эскиз {n} · {} · связей {}",
                                        PLANES[p.spec.plane],
                                        p.spec.rules.len()
                                    )
                                },
                            )
                            .on_hover_text("Изменить исходный эскиз")
                            .clicked()
                        {
                            edit = Some(i)
                        }
                    }
                    for stage in 0..=p.spec.features.len() {
                        if stage > 0 {
                            let j = stage - 1;
                            let f = &p.spec.features[j];
                            if let Some(remove) = operation_row(
                                ui,
                                false,
                                p.spec.display_step(
                                    f.id,
                                    format!("{} {} · {} мм", f.name(), j + 1, f.depth),
                                ),
                                "Изменить операцию",
                                "Удалить эту операцию",
                            ) {
                                revision = Some((i, j, remove));
                            }
                        }

                        for (k, d) in p
                            .spec
                            .details
                            .iter()
                            .enumerate()
                            .filter(|(_, d)| d.after == stage)
                        {
                            if let Some(remove) = operation_row(
                                ui,
                                sel && self.controls.slot == Some(k),
                                p.spec.display_step(d.id, d.title()),
                                "Изменить параметры",
                                "Удалить из истории",
                            ) {
                                detail_action = Some((i, k, remove));
                            }
                        }
                    }
                }
            },
        );
        if let Some(i) = pull_edit {
            self.begin_pull(Some((i, None)));
            return;
        }
        if let Some(i) = self.project.reveal.take() {
            self.toggle_visibility(i);
        }
        if let Some((i, k, remove)) = detail_action
            && let Err(e) = self.detail_action(i, k, remove)
        {
            self.message = e.to_string();
        }
        if revision.is_some() {
            self.controls = Controls::default();
            self.texture = None;
        }
        if let Some((i, j, remove)) = revision
            && let Err(e) = self.revise(i, j, remove)
        {
            self.message = e.to_string();
        }
        if let Some(i) = edit {
            self.doc.selected = Some(i);
            self.controls = Controls::default();
            self.face = None;
            self.nav.hit = None;
            self.texture = None;
            self.edit(Some(i), Tool::Poly);
        }
        if let Some(d) = &self.draft {
            ui.colored_label(
                ui.colors().accent,
                format!(
                    "Эскиз {}  ·  {}",
                    d.index.unwrap_or(self.doc.parts.len()) + 1,
                    if d.on_face.is_some() {
                        "Грань U/V"
                    } else {
                        PLANES[d.spec.plane]
                    }
                ),
            );
            ui.label(if d.closed {
                "Контур замкнут"
            } else {
                "Редактирование"
            });
        } else if self.pull.is_none() {
            if ui.button("+ Новый эскиз").clicked() {
                self.choose_plane();
            }
            if self.doc.parts.len() > 1 && ui.checkbox(&mut self.solo, "Только выбранное").changed()
            {
                self.controls = Controls::default();
                self.face = None;
                self.nav.hit = None;
                self.texture = None;
            }
            ui.separator();
            heading(ui, "ПРОЕКТ");
            ui.horizontal(|ui| {
                if ui.button("Открыть…").clicked() {
                    self.open_form();
                }
                if ui.button("Сохранить").clicked() {
                    self.io(1)
                }
            });
            if ui.button("Создать проект…").clicked() {
                self.new_form();
            }
        }
    }
    fn inspector(&mut self, ui: &mut Ui) {
        if self.picking_plane {
            self.plane_panel(ui);
            return;
        }
        if let Some(d) = &mut self.draft {
            heading(ui, "ПАРАМЕТРЫ ЭСКИЗА");
            if d.on_face.is_some() || d.spec.mount.is_some() {
                ui.label("Плоская грань · оси U, V");
            } else {
                ui.horizontal(|ui| {
                    for (i, name) in PLANES.iter().enumerate() {
                        if ui.selectable_label(d.spec.plane == i, *name).clicked() {
                            d.change_sketch_plane(i);
                            self.plane = d.spec.plane;
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.checkbox(&mut d.snap, "Шаг сетки");
                ui.add(
                    DragValue::new(&mut d.grid)
                        .range(0.1..=100.)
                        .speed(0.1)
                        .suffix(" мм"),
                );
            });
            ui.separator();
            if d.studio.is_some() {
                atelier::Studio2::panel(d, ui, &self.doc)
            } else {
                let labels = if d.on_face.is_some() {
                    ["U", "V"]
                } else {
                    match d.spec.plane {
                        0 => ["X", "Y"],
                        1 => ["X", "Z"],
                        _ => ["Y", "Z"],
                    }
                };
                if !d.closed {
                    ui.label("Добавить по координатам");
                    coords(ui, &mut d.input, labels);
                    if ui.button("+ Добавить точку").clicked() {
                        d.add(d.input);
                    }
                }
                let before = d.spec.points.clone();
                ui.label(format!("Точки   /   {}", d.spec.points.len()));
                ScrollArea::vertical()
                    .id_salt("points")
                    .max_height(155.)
                    .show(ui, |ui| {
                        for (i, p) in d.spec.points.iter_mut().enumerate() {
                            ui.push_id(i, |ui| {
                                ui.horizontal(|ui| {
                                    ui.monospace(format!("{:02}", i + 1));
                                    coord(ui, &mut p[0], labels[0]);
                                    coord(ui, &mut p[1], labels[1]);
                                });
                            });
                        }
                    });
                if d.spec.tool == Tool::Circle && d.closed {
                    let [x, y] = d.spec.points[0];
                    let [u, v] = d.spec.points[1];
                    let mut r = (x - u).hypot(y - v);
                    ui.horizontal(|ui| {
                        ui.label("Радиус");
                        if ui
                            .add(
                                DragValue::new(&mut r)
                                    .speed(0.1)
                                    .range(0.001..=50000.)
                                    .suffix(" мм"),
                            )
                            .changed()
                        {
                            d.spec.points[1] = [x + r, y];
                        }
                    });
                }
                ui.separator();
                d.constrain_edit(before);
                d.rule_panel(ui);
            }
        } else if let Some(i) = self.doc.selected {
            let p = &self.doc.parts[i];
            nav_row(
                ui,
                if self.face.is_some() { "Layers" } else { "Box" },
                &self.doc.name(i),
                true,
                39.,
            );
            heading(ui, "ГЕОМЕТРИЯ");
            if let Some(link) = &p.spec.component.source {
                ui.label(format!("Источник · {}", link.file));
            }
            if ui.button("Состав и размещение").clicked() {
                self.project.table = true;
            }
            let primitive = p.spec.base.is_some();
            let properties = if let Some(op) = &p.spec.base {
                let span = |i: usize| match p.local_box {
                    Some((lo, hi)) => format!("{:.3} мм", hi[i] - lo[i]),
                    None => {
                        let [lo, hi] = Part::mesh_bounds(p.local(), i);
                        format!("≈ {:.3} мм", hi - lo)
                    }
                };
                vec![
                    ("Основа", op.title()),
                    ("Габарит X", span(0)),
                    ("Габарит Y", span(1)),
                    ("Габарит Z", span(2)),
                ]
            } else if let Some(angle) = p.spec.pull.as_ref().and_then(|p| p.angle()) {
                vec![
                    ("Основа", "Вращение".to_owned()),
                    ("Плоскость", self.doc.plane_name(&p.spec).to_string()),
                    ("Угол поворота", format!("{angle}°").replace('.', ",")),
                ]
            } else {
                vec![
                    ("Плоскость", self.doc.plane_name(&p.spec).to_string()),
                    ("Глубина", format!("{:.3} мм", p.spec.depth.abs())),
                    (
                        "Смещение",
                        format!(
                            "{:.3} мм",
                            p.spec.pull.as_ref().map_or(p.spec.offset, |p| p.start)
                        ),
                    ),
                ]
            };
            for (name, value) in properties
                .into_iter()
                .chain([("Объём", format!("{:.2} мм³", p.volume))])
            {
                ui.horizontal(|ui| {
                    ui.colored_label(ui.colors().muted, name);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(value);
                    });
                });
            }
            ui.separator();
            if p.spec.pull.is_some() {
                let params = p.spec.pull.as_ref().unwrap();
                let action = if params.is_revolve() {
                    "Изменить вращение"
                } else {
                    ui.horizontal(|ui| {
                        ui.colored_label(ui.colors().muted, "Угол уклона");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(format!("{:.2}°", params.taper).replace('.', ","));
                        });
                    });
                    "Изменить выдавливание"
                };
                if ui
                    .add_sized(
                        [ui.available_width(), 36.],
                        Button::new(RichText::new(action).color(ui.colors().accent)).fill(ui.colors().panel),
                    )
                    .clicked()
                {
                    self.begin_pull(Some((i, None)));
                    return;
                }
                ui.separator();
            }
            if !p.spec.features.is_empty() {
                ui.small("Щёлкните операцию в дереве для правки. Крестик удаляет её.");
            }
            if let Some(face) = &self.face {
                heading(ui, &format!("ГРАНЬ {}  /  ЭСКИЗ", face.id + 1));
                if ui.add(primary("Эскиз на грани")).clicked() {
                    self.create_sketch();
                }
                ui.separator();
            } else {
                ui.label("Выберите плоскую грань для нового эскиза.");
            }
            if ui
                .button(if primitive {
                    "Изменить основу"
                } else {
                    "Изменить эскиз"
                })
                .clicked()
            {
                self.edit(Some(i), Tool::Poly);
            }
            if self.selection_actions(ui) {
                return;
            }
            ui.separator();
            heading(ui, "STEP  /  ВЫБРАННОЕ ТЕЛО");
            ui.add(TextEdit::singleline(&mut self.export).desired_width(185.));
            if ui.button("Экспорт STEP").clicked() {
                self.io(2)
            }
        } else {
            if self.folder.is_some() {
                self.project_guide(ui);
                return;
            }
            heading(ui, "НАЧАЛО РАБОТЫ");
            ui.label("1. Нажмите «Создать эскиз» и выберите плоскость.");
            ui.label("2. Замкните контур и завершите эскиз.");
            ui.label("3. Нажмите «Выдавливание» и выберите область.");
            ui.separator();
            for (label, file) in [
                ("Параметрический эскиз", "sketcher.sldrcad"),
                ("Эскиз XYZ", "sketch-3d.sldrcad"),
                ("Узел с сопряжениями", "mated.sldrcad"),
                ("Разрез и посадка", "fit.sldrcad"),
                ("Сечение и допуски", "section.sldrcad"),
                ("Спецификация", "spec.sldrcad"),
                ("Проверка коллизии", "interference.sldrcad"),
                ("Узел с ограничениями", "assembly.sldrcad"),
                ("Массив и скругления", "pattern.sldrcad"),
                ("Выступ и сквозной вырез", "face-demo.sldrcad"),
                ("Пример с 3 телами", "studio.sldrcad"),
            ] {
                if ui.add_sized([207., 32.], Button::new(label)).clicked() {
                    let source = home::sample_path(file);
                    self.request_switch(source, format!("Копия-{file}"));
                }
            }
        }
    }

    fn scene(&mut self, ui: &mut Ui) {
        // Only the renderer sees the solved trial. Saves, history and the tree
        // always use the committed assembly, even during playback.
        if let Some(mut preview)=self.assembly.preview.take() {
            let original=self.camera;
            let r=ui.available_rect_before_wrap();
            if let Some(projection)=self.scene_projection(r){
                self.camera=preview.motion_camera(original,&projection,r);
            }
            std::mem::swap(&mut self.doc, &mut *preview);
            self.texture = self.assembly.preview_texture.take();
            self.scene_content(ui,true);
            self.camera=original;
            std::mem::swap(&mut self.doc, &mut *preview);
            self.assembly.preview_texture = self.texture.take();
            self.assembly.preview=Some(preview);
        } else {
            self.scene_content(ui,false);
        }
    }
    fn scene_content(&mut self, ui: &mut Ui, playing:bool) {
        let (r, res) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.nav.scene_frame = Some((r, ui.ctx().pixels_per_point()));
        if !playing {
            self.handle_component_drag(ui, &res, r);
            // Only the renderer sees the preview. Autosave, the tree and undo
            // see the committed assembly until the mouse button is released.
            if let Some(mut drag) = self.assembly.placement.component.take() {
                let camera = self.camera;
                if let Some(preview) = &mut drag.preview {
                    self.camera = drag.camera;
                    std::mem::swap(&mut self.doc, preview);
                }
                self.paint_scene_content(ui, r, res, true);
                if let Some(preview) = &mut drag.preview {
                    std::mem::swap(&mut self.doc, preview);
                    self.camera = camera;
                }
                self.assembly.placement.component = Some(drag);
                return;
            }
        }
        self.paint_scene_content(ui, r, res, playing);
    }
    fn paint_scene_content(&mut self, ui: &mut Ui, r: Rect, res: Response, playing: bool) {
        let painter = ui.painter_at(r);
        if !self.doc.views.modules.ready(ui.ctx()) {
            painter.text(r.center(), Align2::CENTER_CENTER, "Подготовка моделей STEP…", FontId::proportional(16.), ui.colors().ink);
            self.texture = None;
            return;
        }
        if !playing && self.model_tool.as_ref().is_some_and(|p| p.key() == "pipe") {
            self.navigate_scene(ui, &res, r);
            if self.nav.grid {
                self.scene_grid(&painter, r);
            }
            self.pipe_scene(ui, &painter, r, &res);
            self.draw_triad(&painter, r);
            return;
        }
        if !playing && self.interaction_scene(ui,&res,r,&painter) {
            self.draw_triad(&painter,r);
            return;
        }
        let joint_input = self.assembly.placement.blocked_drag
            || (playing && self.assembly.picking.is_none())
            || (!self.body_command()
                && !self.direct_datum()
                && !self.direct_shape()
                && self.pull.is_none()
                && self.model_tool.is_none()
                && !self.controls.picking()
                && self.handle_joint_scene(ui, &res, r));
        let fit = !joint_input
            && !self.arranging()
            && !self.controls.dimension.dragging()
            && !self.controls.second_dimension.dragging()
            && !self.pull.as_ref().is_some_and(|c| c.dragging())
            && self.navigate_scene(ui, &res, r);
        // Keep the cheaper frame between successive wheel / orbit events.
        // Schedule the final full-resolution frame even if the pointer stops.
        let now = ui.input(|s| s.time);
        if self.pull.is_none()
            && !fit
            && self.texture.as_ref().is_some_and(|(cam, _, _)| {
                cam.yaw != self.camera.yaw
                    || cam.tilt != self.camera.tilt
                    || cam.roll != self.camera.roll
                    || cam.pan != self.camera.pan
                    || cam.zoom != self.camera.zoom
            })
        {
            self.nav.motion_until = now + 0.12;
        }
        let navigating = now < self.nav.motion_until;
        if navigating {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(
                self.nav.motion_until - now,
            ));
        }
        if self.nav.grid {
            self.scene_grid(&painter, r);
        }
        if self.picking_plane && self.doc.no_extra_geometry()
            && (self.doc.parts.is_empty() || self.doc.selected.is_none())
            && self.doc.datum_planes().next().is_some()
        {
            let projection = self.paint_sketches(&painter, r);
            let planes = self.paint_datums(&painter, r, projection);
            self.pick_sketch_support(&res, &painter, None, fit, projection, &planes);
            return;
        }
        if self.picking_plane && self.doc.parts.is_empty() && self.doc.no_extra_geometry() {
            if let Some(i) = plane_picker(&res, &painter, r, self.camera, self.nav.plane_scale(), "Выберите плоскость эскиза") {
                self.plane = i;
                self.create_sketch();
            }
            return;
        }
        if self.pull.is_some() {
            self.pull_scene(ui, &painter, r, &res);
            self.draw_triad(&painter, r);
            return;
        }
        if !self.doc.parts.is_empty() && self.doc.selected.is_none() && self.doc.no_extra_geometry()
            && !(0..self.doc.parts.len()).any(|i|self.in_scene(i)) {
            self.model_context(&res);
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Все тела скрыты. Выберите тело в дереве.",
                FontId::proportional(16.),
                ui.colors().ink,
            );
            return;
        }
        if self.doc.parts.is_empty()
            && self.doc.no_extra_geometry()
            && self.doc.sketches.is_empty()
            && self.doc.views.active_datums() == 0
            && self.doc.views.build.at.is_some()
        {
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Построение приостановлено до создания тел",
                FontId::proportional(16.),
                ui.colors().ink,
            );
            if ui
                .put(
                    Rect::from_center_size(r.center() + vec2(0., 36.), vec2(192., 30.)),
                    Button::new("Восстановить сборку"),
                )
                .clicked()
            {
                if let Err(e) = self.roll_build(self.doc.build_range().1) {
                    self.message = e.to_string();
                }
            }
            return;
        }
        if self.doc.parts.is_empty() && self.doc.no_extra_geometry() {
            let projection = self.paint_sketches(&painter, r);
            self.paint_datums(&painter, r, projection);
            if self.construction_scene(projection) { self.draw_triad(&painter,r); return; }
            self.paint_analysis(&painter, r);
            if !self.doc.sketches.is_empty() {
                return;
            }
            if self.doc.views.active_datums() != 0 && self.doc.views.build.at.is_some() {
                return;
            }
            if self.is_assembly() {
                painter.text(
                    r.center() - vec2(0., 14.),
                    Align2::CENTER_CENTER,
                    "Пустая сборка",
                    FontId::proportional(22.),
                    ui.colors().ink,
                );
                painter.text(
                    r.center() + vec2(0., 18.),
                    Align2::CENTER_CENTER,
                    if self.sk_ui.classic {
                        "Выберите «Вставить деталь» на панели сборки"
                    } else {
                        "В меню «Сборка» выберите «Вставить компонент»"
                    },
                    FontId::proportional(14.),
                    ui.colors().muted,
                );
                return;
            }
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Нажмите «Создать эскиз» для выбора плоскости",
                FontId::proportional(16.),
                ui.colors().muted,
            );
            return;
        }
        let factor = if self.nav.fast {
            (1000. / r.width().max(r.height())).min(1.)
        } else {
            (2800. / r.width().max(r.height())).min(2.)
        };
        let (size, render_camera) = if playing || self.dragging_joint() || navigating {
            motion_frame(r, self.nav.fast, self.camera)
        } else {
            let size = [
                (r.width() * factor).max(2.) as usize,
                (r.height() * factor).max(2.) as usize,
            ];
            (size, self.camera)
        };
        if self
            .texture
            .as_ref()
            .is_none_or(|(cam, s, _)| *cam != render_camera || *s != size)
        {
            let trial=self.doc.selected.and_then(|i|self.trial_body(i).cloned().map(|p|(i,p)));
            let lattice=(0..self.doc.parts.len()).find_map(|i|self.lattice_preview(i).map(|m|(i,m)));
            let mut selected = 0;
            let visible: Vec<_> = self.doc.parts.iter().enumerate()
                .filter(|(i, _)| self.in_scene(*i))
                .enumerate()
                .map(|(slot, (i, part))| {
                    if Some(i) == self.doc.selected {
                        selected = slot;
                    }
                    let body = trial.as_ref().filter(|v| v.0 == i).map_or(part, |v| &v.1);
                    (body.as_ref(), self.body_highlighted(i) && trial.is_none())
                }).collect();
            let mut parts: Vec<_> = visible.iter().map(|(p, active)| (&p.mesh, *active)).collect();
            if let Some((i, mesh)) = &lattice
                && let Some(slot) = (0..self.doc.parts.len()).filter(|row| self.in_scene(*row)).position(|row| row == *i)
            {
                parts[slot] = (mesh.as_ref(), false);
            }
            let cam = Camera {
                zoom: render_camera.zoom * 1.14,
                ..render_camera
            };
            let face = self
                .face
                .as_ref()
                .map(|f| f.id)
                .or_else(|| self.current_hit().map(|h| h.id));
            let face=if self.direct_datum() || self.doc.selected.is_some_and(|i|self.trial_body(i).is_some()){None}else{face};
            let show_neighbors = self.has_neighbors();
            let mut finishes = self.scene_finishes(false);
            self.tint_joint_selection(&mut finishes, parts.len());
            if let Some((_,part))=&trial {
                finishes.resize_with(parts.len(),Default::default);
                if let Some(style)=finishes.get_mut(selected){self.trial_finish(part,style);}
            }
            let devices = if self.solo || show_neighbors {
                Vec::new()
            } else {
                self.doc.views.modules.meshes(None)
            };
            if !devices.is_empty() {
                finishes.resize_with(parts.len(), Default::default);
                for (mesh, finish, _) in &devices {
                    parts.push((mesh, false));
                    finishes.push(finish.clone());
                }
            }
            if !self.solo && !show_neighbors && !self.doc.views.meshes.is_empty() {
                finishes.resize_with(parts.len(), Default::default);
                for source in self.doc.visible_stls() {
                    if self.lattice_replacing(source.id){continue;}
                    for mesh in source.display() {
                        parts.push((mesh, false));
                        finishes.push(view::Finish {
                            base: Some([115, 163, 201, 255]),
                            triangles: source.lattice.is_none(),
                            ..Default::default()
                        });
                    }
                }
            }
            let frame = if self.editing_pattern().is_some() {
                self.doc.body_bounds(None)
            } else if trial.is_none() && lattice.is_none() && self.doc.no_extra_geometry() {
                self.doc.body_bounds(if self.solo {self.doc.selected} else {None})
            } else {
                None
            };
            let native = if !self.picking_plane && !self.controls.picking() && !show_neighbors
                && trial.is_none() && lattice.is_none() && parts.len() == visible.len()
                && let (Some(bounds), Some(gpu)) = (frame, self.gpu.as_mut())
            {
                gpu.draw(&visible, cam, size, bounds, face.map(|id| (selected, id)), &finishes)
            } else {
                None
            };
            let texture = native.unwrap_or_else(|| {
                let pick = if self.controls.picking() && trial.is_none() {
                    Some((self.controls.picked.as_slice(), &mut self.controls.pixels))
                } else {
                    None
                };
                let (img, hits) = if show_neighbors {
                    view::isolate(
                        &parts,
                        selected,
                        cam,
                        size,
                        self.nav.surround == 2,
                        self.nav.pick_others,
                        face,
                        &finishes,
                        pick,
                    )
                } else {
                    view::scene_finished(
                        &parts,
                        cam,
                        size,
                        face.map(|id| (selected, id)),
                        pick,
                        frame,
                        &finishes,
                    )
                };

                if self.picking_plane {
                    self.sk_ui.face_picker.set_hits(hits);
                }
                gpu::SceneTexture::Cpu(ui.ctx().load_texture("scene", img, TextureOptions::LINEAR))
            });
            self.texture = Some((render_camera, size, texture));
        }
        if let Some((_, _, tex)) = &self.texture {
            painter.image(
                tex.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        let projection = self.paint_sketches(&painter, r);
        let planes = self.paint_datums(&painter, r, projection);
        if self.construction_scene(projection) { self.draw_triad(&painter,r); return; }
        if self.picking_plane {
            self.pick_sketch_support(&res, &painter, Some(size), fit, projection, &planes);
            return;
        }
        self.paint_analysis(&painter, r);
        self.paint_joints(&painter, r, playing);
        if joint_input {
            self.draw_triad(&painter, r);
            return;
        }
        if self.pick_direct_shape(&res)
            || self.body_command_overlay(ui, &res, &painter, fit)
            || self.finish_overlay(ui, &res, &painter, fit)
        {
            self.draw_triad(&painter, r);
            return;
        }
        if (res.clicked() || res.secondary_clicked())
            && !fit
            && let Some(pos) = res.interact_pointer_pos()
        {
            if self.controls.current.is_some() || self.controls.mirror.is_some() {
                return;
            }
            if !res.clicked() || !self.review_click(r, pos) {
                self.pick_in_scene(ui, &res, r, pos);
            }
            ui.ctx().request_repaint();
        }
        self.model_context(&res);
        self.draw_triad(&painter, r);
    }
    fn pick_in_scene(&mut self, ui: &Ui, res: &Response, r: Rect, pos: Pos2) {
        self.nav.candidates.clear();
        let hits = match self.hits_at(r, pos) {
            Ok(h) => h,
            Err(err) => {
                self.message = err.to_string();
                return;
            }
        };
        let context = res.secondary_clicked();
        let additive = !context && ui.input(|s| s.modifiers.command);
        if let Some(&hit) = hits.first() {
            let (i, id) = (hit.body, hit.id);
            if context {
                self.nav.candidates = hits;
            }
            // A context click within an existing group addresses that group.
            // Still collect the ray so "Select Other" works through its members.
            if context && self.context_targets_group(i) {
                return;
            }
            self.face = None;
            self.nav.hit = None;
            self.texture = None;
            self.message.clear();
            if self.nav.filter == viewport::PickFilter::Component && self.assembly.picking.is_none()
            {
                match self.pick_component(i, additive) {
                    Err(e) => self.message = e.to_string(),
                    Ok(()) if res.clicked() && !hit.is_cut() => self.paint_click(),
                    _ => {}
                }
                return;
            }
            self.nav.pick(
                self.doc.selected,
                i,
                additive && self.assembly.picking.is_none(),
            );
            self.doc.selected = Some(i);
            if additive && self.assembly.picking.is_none() {
                self.finish_group_toggle(i);
                return;
            }
            if hit.is_cut() {
                if self.assembly.picking.is_some() {
                    self.message =
                        "Сечение не является гранью для сопряжения. Выберите исходную грань."
                            .into();
                } else {
                    if self.nav.filter == viewport::PickFilter::Face {
                        self.select_hit(hit);
                    }
                    self.message = format!(
                        "{} · {}. Для выбора исходной грани используйте правую кнопку.",
                        self.doc.name(i),
                        hit.caption()
                    );
                    if self.nav.look
                        && let Some(n) = hit.normal
                    {
                        self.focus_normal(hit.point.map(|v| v as f32), n.map(|v| v as f32));
                    }
                }
            } else {
                if res.clicked()
                    && let Some(k) = self.assembly.picking.take()
                {
                    self.assembly.pick_face(k, (i, id));
                    self.message = format!("Выбрана грань {}", id + 1);
                    return;
                }
                if self.nav.filter != viewport::PickFilter::Face {
                    self.message = self.doc.name(i);
                } else {
                    self.select_hit(hit);
                    self.message = if self.face.is_some() {
                        "Для построения на этой грани нажмите «Эскиз на грани»".into()
                    } else {
                        format!("Грань {} · измерения доступны в контекстном меню", id + 1)
                    };
                }
                if res.clicked() {
                    self.paint_click();
                }
            }
            if self.nav.look && self.current_hit().is_some() {
                self.normal_view();
                self.nav.look = false;
            }
        } else if res.clicked()
            && self.history_editable()
            && !ui.input(|s| s.modifiers.command)
            && self.assembly.picking.is_none()
        {
            self.clear_model_selection();
        }
    }
    fn draw_triad(&self, painter: &Painter, r: Rect) {
        if !self.nav.compass {
            return;
        }
        let o = r.left_bottom() + vec2(60., -60.);
        for (axis, name, color) in [
            ([1., 0., 0.], "X", Color32::from_rgb(188, 82, 74)),
            ([0., 1., 0.], "Y", painter.colors().good),
            ([0., 0., 1.], "Z", painter.colors().accent),
        ] {
            let [u, v, _] = self.camera.project(axis);
            let dir = vec2(u, v);
            if dir.length() > 0.05 {
                painter.arrow(o, dir * 36., Stroke::new(2., color));
                painter.text(
                    o + dir * 48.,
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(14.),
                    color,
                );
            }
        }
    }
}
fn heading(ui: &mut Ui, name: &str) {
    ui.label(RichText::new(name).color(ui.colors().muted).strong().size(12.));
}
fn coord(ui: &mut Ui, v: &mut f64, label: &str) {
    ui.add_sized(
        [74., 25.],
        DragValue::new(v)
            .prefix(format!("{label} "))
            .speed(0.1)
            .max_decimals(3),
    );
}
fn coords(ui: &mut Ui, pt: &mut Pt, labels: [&str; 2]) {
    ui.horizontal(|ui| {
        for i in 0..2 {
            coord(ui, &mut pt[i], labels[i]);
        }
    });
}
// Reserve the delete button before laying out a potentially multi-line name.
// Expanding the fixed side panel here would leave a gap before the viewport.
fn operation_row(
    ui: &mut Ui,
    selected: bool,
    label: String,
    edit: &str,
    delete: &str,
) -> Option<bool> {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x - 22.).max(1.);
        let name = ui
            .allocate_ui_with_layout(vec2(width, 0.), Layout::top_down(Align::Min), |ui| {
                ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
                ui.selectable_label(selected, label).on_hover_text(edit)
            })
            .inner;
        if ui.small_button("×").on_hover_text(delete).clicked() {
            Some(true)
        } else {
            name.clicked().then_some(false)
        }
    })
    .inner
}

// Preserve the order and multiplicity of shortcut events in a slow frame.
fn history_keys(ctx: &Context) -> Vec<bool> {
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|event| match event {
                Event::Key {
                    key: key @ (Key::Z | Key::Y),
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command && !modifiers.alt => Some(*key == Key::Y || modifiers.shift),
                _ => None,
            })
            .collect()
    })
}

// Windows may deliver key-down, key-up and modifier release in one frame.
// Match the modifiers carried by the key event, not the end-of-frame state.
fn command_key(ctx: &Context, key: Key) -> Option<Modifiers> {
    ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            Event::Key {
                key: k,
                pressed: true,
                modifiers,
                ..
            } if *k == key && modifiers.command && !modifiers.alt => Some(*modifiers),
            _ => None,
        })
    })
}
pub(super) const MIN_WORKBENCH: [f32; 2] = [960., 620.];

fn needs_window_fit(view: &ViewportInfo) -> bool {
    if view.maximized == Some(true) || view.fullscreen == Some(true) || view.minimized == Some(true)
    {
        return false;
    }
    let Some(rect) = view.inner_rect else {
        return false;
    };
    if !rect.is_finite() || !rect.is_positive() {
        return false;
    }
    if rect.width() + 1. < MIN_WORKBENCH[0] || rect.height() + 1. < MIN_WORKBENCH[1] {
        return true;
    }
    let Some(monitor) = view.monitor_size else {
        return false;
    };
    // eframe clamps the initial client area to the full monitor, which
    // doesn't leave space for the title bar and taskbar.
    let outer = view.outer_rect.filter(|r| r.is_finite() && r.is_positive());
    let size = outer.map_or(rect.size(), |r| r.size().max(rect.size()));
    monitor.is_finite()
        && monitor.x > 0.
        && monitor.y > 0.
        && (size.x > monitor.x + 1. || size.y >= monitor.y - 1.)
}

#[test]
fn dpi_fit_accounts_for_initial_monitor_clamp_and_decorations() {
    let mut v = ViewportInfo {
        monitor_size: Some(vec2(1280., 800.)),
        inner_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.))),
        ..Default::default()
    };
    assert!(needs_window_fit(&v));
    v.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 774.)));
    v.outer_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1216., 808.)));
    assert!(needs_window_fit(&v));
    v.outer_rect = None;
    v.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 690.)));
    assert!(!needs_window_fit(&v));
}

#[test]
fn dpi_change_fits_a_normal_window_larger_than_the_monitor() {
    let mut v = ViewportInfo {
        inner_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.))),
        ..Default::default()
    };
    assert!(!needs_window_fit(&v));
    for scale in [1., 1.5, 2.] {
        v.monitor_size = Some(vec2(2560., 1600.) / scale);
        assert_eq!(needs_window_fit(&v), scale == 2.);
    }
    v.maximized = Some(true);
    assert!(!needs_window_fit(&v));
    v.maximized = Some(false);
    v.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 680.)));
    assert!(!needs_window_fit(&v));
}

#[test]
fn dpi_change_fits_windows_that_retained_their_physical_pixel_size() {
    let mut v = ViewportInfo {
        inner_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.) / 2.)),
        monitor_size: Some(vec2(1280., 800.)),
        ..Default::default()
    };
    assert!(needs_window_fit(&v));
    v.minimized = Some(true);
    assert!(!needs_window_fit(&v));
    v.minimized = Some(false);
    v.maximized = Some(true);
    assert!(!needs_window_fit(&v));
    v.maximized = Some(false);
    v.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::ZERO));
    assert!(!needs_window_fit(&v));
    v.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, MIN_WORKBENCH.into()));
    assert!(!needs_window_fit(&v));
}

impl eframe::App for Editor {
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut RawInput) {
        let scene = self.draft.is_none() && !self.legacy && self.nav.optics.is_none();
        self.scene_input
            .scene(ctx, raw, scene && self.model_tool.is_none());
        if scene && let Some(panel) = self.model_tool.as_mut() {
            panel.prepare_input(ctx, raw);
        } else if scene {
            self.document_shortcuts(ctx, raw);
        }
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        native_files::attach(ctx, _frame);
        // A DPI transition can retain either physical pixels or logical points.
        // Fit to the work area if the window no longer fits the screen or the UI.
        if let Some(size) = ctx.input(|i| {
            let view = i.viewport();
            needs_window_fit(view).then(|| {
                let monitor = view
                    .monitor_size
                    .filter(|s| s.is_finite() && s.x > 0. && s.y > 0.)
                    .unwrap_or(vec2(1280., 800.));
                (monitor * 0.85).clamp(MIN_WORKBENCH.into(), vec2(1440., 900.))
            })
        }) {
            // Store a usable normal size before maximizing, so Restore works.
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        let prev_cut = self.camera.section;
        self.workbench(ctx);
        if self.camera.section != prev_cut {
            self.nav.hit = None;
            self.face = None;
            self.nav.candidates.clear();
            self.texture = None;
            ctx.request_repaint();
        }
    }
}
impl Editor {
    fn workbench(&mut self, ctx: &Context) {
        if self.binding.is_some() {
            self.binding_view(ctx);
            return;
        }
        self.watch_team(ctx);
        self.team_window(ctx);
        if self.exchange.is_none()
            && self.draft.is_none()
            && !ctx.wants_keyboard_input()
            && !self.sk_ui.popup()
            && !ctx.memory(|m| m.any_popup_open())
            && ctx.input(|i| i.key_pressed(Key::Escape))
            && self.nav.optics.take().is_none()
        {
            self.stop_direct();
            self.cancel_model_tool();
            self.controls = Controls::default();
            self.nav.escape();
            self.step_list = None;
            self.face = None;
            self.nav.hit = None;
            self.texture = None;
            self.message.clear();
        }
        if let Some(d) = &mut self.draft {
            d.studio_start();
            d.spec.seed(&self.doc.variables);
            // Menus and combo boxes need their Escape before the underlying tool.
            // egui 0.31 tracks menu bars separately from popup memory.
            let popup = self.sk_ui.popup() || ctx.input(|i| !i.events.is_empty())
                && ctx.memory(|m| {
                    m.any_popup_open()
                        || m.areas()
                            .visible_layer_ids()
                            .iter()
                            .any(|id| id.order == Order::Foreground)
                });
            if !popup
                && !ctx.wants_keyboard_input()
                && self.shell.target.is_none()
                && self.recovery.prompt
            {
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    self.recovery.prompt = false;
                }
            } else if !popup && !ctx.wants_keyboard_input() && self.shell.target.is_none() {
                for redo in history_keys(ctx) {
                    d.rewind(redo)
                }
                if d.studio.is_some() {
                    d.sketch_keys(ctx)
                } else {
                    if ctx.input(|i| i.key_pressed(Key::Enter)) && d.spec.points.len() >= 3 {
                        d.closed = true
                    }
                    if ctx.input(|i| i.key_pressed(Key::Backspace)) {
                        d.back()
                    }
                }
            }
            d.sync_studio();
            d.track(ctx.input(|i| i.pointer.any_down()) || ctx.wants_keyboard_input());
        }
        self.recovery_ui(ctx);
        self.repair_window(ctx);
        self.project_windows(ctx);
        self.folder_dialog(ctx);
        self.parameter_window(ctx);
        self.config_window(ctx);
        self.dialogs(ctx);
        self.show_workspace(ctx);
        self.ribbon_popups(ctx);
        self.exchange_ui(ctx);
        self.finish_edit_frame();
        if let Some(next) = self.shell.next_theme.take()
            && let Err(err) = appearance::apply(ctx, next)
        {
            self.message = format!("Не удалось сохранить тему для следующего запуска — {err}");
        }
    }

    fn show_workspace(&mut self, ctx: &Context) {
        if self.mode() == WorkspaceMode::Home {
            self.home(ctx);
            return;
        }
        if !self.legacy && (self.picking_plane || self.draft.as_ref().is_some_and(|d| d.studio.is_some())) {
            self.sketch_workspace(ctx);
            return;
        }
        if !self.legacy && self.mode() == WorkspaceMode::Model && self.draft.is_none() && !self.sk_ui.classic {
            self.solid_workspace(ctx);
            return;
        }
        self.header(ctx);
        if self.legacy {
            self.plate.status(ctx);
            SidePanel::left("part")
                .exact_width(264.)
                .resizable(false)
                .frame(panel_frame(ctx, 16))
                .show(ctx, |ui| {
                    self.workspace_selector(ui, 72.);
                    ScrollArea::vertical().show(ui, |ui| self.plate.panel(ui));
                });
            self.plate.viewport(ctx);
            return;
        }
        self.footer(ctx);
        if self.draft.is_none() {
            self.document_tabs(ctx);
        }
        match self.mode() {
            WorkspaceMode::Home => ctx.request_repaint(),
            WorkspaceMode::Drawing => self.drawing_ui(ctx),
            WorkspaceMode::Code => self.code_workspace(ctx),
            WorkspaceMode::Sim => self.simulation_workspace(ctx),
            _ => self.cad(ctx),
        }
    }
    fn cad(&mut self, ctx: &Context) {
        if self.draft.is_none() {
            self.step_window(ctx);
            self.view_window(ctx);
            self.mate_window(ctx)
        }
        TopBottomPanel::top("tools")
            .frame(panel_frame(ctx, 6))
            .show(ctx, |ui| {
                if self.nav.fold && self.draft.is_none() {
                    ui.horizontal(|ui| {
                        if ui.button("Развернуть ленту").clicked() {
                            self.nav.fold = false;
                        }
                        if ui.button("Создать эскиз").clicked() {
                            self.choose_plane();
                        }
                        if ui.button("Выдавливание").clicked() {
                            self.begin_pull(None);
                        }
                        self.model_menu(ui);
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    if self.draft.is_some() {
                        self.workspace_selector(ui, 62.);
                    }
                    ScrollArea::horizontal()
                        .id_salt("cad-ribbon")
                        .auto_shrink([false, true])
                        .show(ui, |ui| self.ribbon(ui));
                });
            });
        let sketch = self.draft.is_some();
        if !sketch {
            self.history_bar(ctx);
        }
        let width = (ctx.screen_rect().width() * 0.177).clamp(222., 295.);
        let width = self.tree_width(width, ctx);
        if !self.shell.hide_left {
            SidePanel::left("tree")
                .exact_width(width)
                .resizable(false)
                .frame(panel_frame(ctx, 13))
                .show(ctx, |ui| {
                    title(
                        ui,
                        if sketch {
                            "Дерево эскиза"
                        } else {
                            if self.is_assembly() {
                                "Дерево сборки"
                            } else {
                                "Дерево модели"
                            }
                        },
                    );
                    if !sketch {
                        ui.add(
                            TextEdit::singleline(&mut self.shell.tree_filter)
                                .hint_text("Поиск по телам")
                                .desired_width(f32::INFINITY)
                                .margin(7),
                        );
                    }
                    ui.separator();
                    self.tree_contents(ui, sketch);
                });
        }
        if !self.shell.hide_right {
            SidePanel::right("inspect")
                .exact_width(if sketch {
                    (width + 18.).max(250.)
                } else {
                    (ctx.screen_rect().width() * 0.22).clamp(293., 370.)
                })
                .resizable(false)
                .frame(panel_frame(ctx, if !sketch && ctx.screen_rect().height() < 770. {
                    9
                } else {
                    14
                }))
                .show(ctx, |ui| {
                    if !sketch && self.nav.optics.is_some() {
                        self.optics_panel(ui);
                        return;
                    }
                    if self.pull.is_some() {
                        self.pull_panel(ui);
                        return;
                    }
                    if !sketch && self.model_tool.is_some() {
                        self.model_panel(ui);
                        return;
                    }
                    if !sketch && let Some(i)=self.doc.selected
                        && (self.controls.current.is_some() || self.controls.mirror.is_some()) {
                        self.detail_panel(ui,i);
                        return;
                    }
                    title(
                        ui,
                        if sketch {
                            "Параметры инструмента"
                        } else {
                            "Свойства"
                        },
                    );
                    ui.separator();
                    ui.spacing_mut().item_spacing.y = 8.;
                    ScrollArea::vertical()
                        .id_salt((
                            "right",
                            self.draft
                                .as_ref()
                                .and_then(|d| d.studio.as_ref())
                                .map(|a| a.active_key()),
                        ))
                        .show(ui, |ui| self.inspector(ui));
                });
        }
        CentralPanel::default()
            .frame(Frame::new().fill(ctx.colors().pair(if self.draft.is_some() { WHITE } else { PAPER }, ctx.colors().canvas)))
            .show(ctx, |ui| {
                if self.draft.is_some() {
                    let outer = ui.available_rect_before_wrap();
                    let area = Rect::from_min_max(outer.min + vec2(21., 21.), outer.max);
                    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                        self.draft_canvas(ui, false, false, false);
                    });
                    if let Some(d) = &self.draft {
                        rulers(ui, outer, area.center() + d.pan, d.zoom, d.grid);
                    }
                } else {
                    let r = ui.available_rect_before_wrap();
                    if self.play_history_frame(ui, r) {
                        return;
                    }
                    self.scene(ui);
                    self.camera_controls(ui, r);
                    self.navigation_bar(ui, r);
                    self.assembly_marker(ui, r);
                }
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_edit_and_reload() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/studio.sldrcad").into();
        e.file(0).unwrap();
        assert_eq!(e.doc.parts.len(), 3);
        assert!((e.doc.parts[2].volume - 4800.).abs() < 1e-5);
        e.edit(Some(0), Tool::Poly);
        e.draft.as_mut().unwrap().spec.depth = 0.;
        e.commit();
        assert!(e.draft.is_some());
        assert_eq!(e.doc.parts[0].spec.depth, 8.);
        e.draft.as_mut().unwrap().spec.depth = 9.;
        e.commit();
        assert_eq!(e.doc.parts[0].spec.depth, 9.);
        e.edit(None, Tool::Rect);
        let d = e.draft.as_mut().unwrap();
        d.spec.plane = 2;
        d.spec.offset = 5.;
        d.spec.depth = 7.;
        d.add([0., 0.]);
        d.add([30., 20.]);
        assert!(d.closed);
        e.commit();
        assert_eq!(e.doc.parts.len(), 4);
        let m = &e.doc.parts[3].mesh;
        assert!(m.positions.iter().all(|v| v.x >= 4.999 && v.x <= 12.001));
        let dir = std::env::temp_dir().join(format!(
            "solidarcad-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        e.path = dir.join("Проверка.sldrcad").to_string_lossy().into();
        e.file(1).unwrap();
        assert!(e.file(1).is_err());
        e.file(0).unwrap();
        assert_eq!(e.doc.parts.len(), 4);
        e.export = dir.join("body.step").to_string_lossy().into();
        e.file(2).unwrap();
        assert!(
            std::fs::read_to_string(&e.export)
                .unwrap()
                .contains("MANIFOLD_SOLID_BREP")
        );
        std::fs::remove_file(e.export).unwrap();
        std::fs::remove_file(e.path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

fn tool_button(ui: &mut Ui, tool: Tool, name: &str, active: bool) -> bool {
    let width = if tool == Tool::Rect { 135. } else { 109. };
    let (r, res) = ui.allocate_exact_size(vec2(width, 54.), Sense::click());
    let painter = ui.painter();
    let color = if active { Color32::WHITE } else { ui.colors().accent };
    let bg = if active {
        ui.colors().accent
    } else if res.hovered() {
        ui.colors().pair(Color32::from_rgb(215, 232, 248), ui.colors().border)
    } else {
        ui.colors().canvas
    };
    painter.rect_filled(r, 5., bg);
    let c = r.center_top() + vec2(0., 17.);
    let stroke = Stroke::new(1.8, color);
    match tool {
        Tool::Circle => {
            painter.circle_stroke(c, 10., stroke);
            painter.circle_filled(c, 2., color);
        }
        Tool::Rect => {
            let b = Rect::from_center_size(c, vec2(28., 17.));
            painter.rect_stroke(b, 0., stroke, StrokeKind::Middle);
            for p in [b.min, b.max] {
                painter.circle_filled(p, 2.7, color);
            }
        }
        Tool::Poly => {
            let v = vec![
                c + vec2(-15., 7.),
                c + vec2(-5., -7.),
                c + vec2(6., 4.),
                c + vec2(15., -7.),
            ];
            for p in &v {
                painter.circle_filled(*p, 2.5, color);
            }
            painter.add(Shape::line(v, stroke));
        }
    }
    painter.text(
        r.center_bottom() - vec2(0., 5.),
        Align2::CENTER_BOTTOM,
        name,
        FontId::proportional(14.),
        if active { color } else { ui.colors().ink },
    );
    res.clicked()
}
fn plane_picker(
    res: &Response,
    painter: &Painter,
    r: Rect,
    cam: Camera,
    extent: f32,
    title:&str,
) -> Option<usize> {
    let c = r.center() + vec2(0., 10.) + Vec2::from(cam.pan) * r.width().min(r.height());
    let scale = (r.width() * 0.28)
        .min((r.height() - 120.).max(60.) * 0.36)
        .min(151.)
        * cam.zoom.clamp(0.5, 1.35)
        * extent;
    let [x, y, z] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|basis| {
        let [x, y, d] = cam.project(basis);
        vec2(x, y) * scale * if d < 0. { -1. } else { 1. }
    });
    let groups = [
        (x, y, painter.colors().accent),
        (x, z, Color32::from_rgb(12, 143, 128)),
        (y, z, Color32::from_rgb(132, 88, 181)),
    ];
    let mut bounds = Rect::NOTHING;
    for (u, v, _) in groups {
        if (u.x * v.y - u.y * v.x).abs() > 1. {
            for p in [Vec2::ZERO, u, v, u + v] {
                bounds.extend_with(p.to_pos2());
            }
        }
    }
    let origin = c - bounds.center().to_vec2();
    let mut selected = None;
    for (i, (u, v, col)) in groups.into_iter().enumerate() {
        let area = (u.x * v.y - u.y * v.x).abs();
        if area < 1. {
            continue;
        }
        let poly = [origin, origin + u, origin + u + v, origin + v];
        let hover = res.hover_pos().is_some_and(|p| in_quad(p, &poly));
        if hover {
            res.clone().on_hover_cursor(CursorIcon::PointingHand);
            if res.clicked() {
                selected = Some(i);
            }
        }
        painter.add(Shape::convex_polygon(
            poly.to_vec(),
            col.gamma_multiply(if hover { 0.33 } else { 0.12 }),
            Stroke::new(1.5, col),
        ));
        if area > scale * 18. {
            painter.text(
                poly[0].lerp(poly[2], 0.5),
                Align2::CENTER_CENTER,
                PLANES[i],
                FontId::proportional(17.),
                col,
            );
        }
    }
    painter.circle_filled(origin, 3.8, painter.colors().ink);
    if r.height() > 310. {
        painter.text(
            c - vec2(0., bounds.height() * 0.5 + 30.),
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(19.),
            painter.colors().ink,
        );
        painter.text(
            c + vec2(0., bounds.height() * 0.5 + 25.),
            Align2::CENTER_CENTER,
            "Щёлкните по XY, XZ или YZ",
            FontId::proportional(14.),
            painter.colors().muted,
        );
    }
    selected
}
