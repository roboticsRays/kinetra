//! Persistent, replayable sketch operations. Only local modelling commands may be replayed.
use super::*;
use serde_json::{Value as V, json};
use solidcraft_engine::{Session, sketch};
pub(super) mod workbench;
mod batch;
mod camera;
mod changes;
mod clipboard;
mod command_search;
mod diagnostics;
mod display;
mod dimension_input;
mod forms;
mod history;
mod inline;
use clipboard::Snapshot;
pub(super) mod configurations;
mod journal;
pub(super) mod parameters;
mod placement;
mod projection;
mod references;
mod regions;
mod sources;
mod stages;
use journal::{Journal, StepData};
pub(in crate::editor) use stages::{Build, FolderEdit, StepList};
mod exchange;
mod recovery;
mod repair;
use history::{Action, Clipboard};
pub(super) use parameters::Variable;
pub(super) use recovery::RecoveryPanel;
use regions::{RegionRef, solve_error};
pub(super) use repair::Repair;
#[cfg(test)]
mod audit;
mod interaction;
mod axes;
mod measure;
mod modify;
mod patterns;
mod selection;
#[cfg(feature = "manual-audit")]
pub(crate) mod manual;
mod preview3d;
#[cfg(test)]
mod regression;
#[cfg(any(test, feature = "manual-audit"))]
mod samples;
pub(super) use preview3d::{Backdrop, SketchOverlay};
static AUTO_FACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
type Op = (String, V);
const BASIS: [Pt; 3] = [[0., 0.], [1., 0.], [0., 1.]];
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
pub(super) struct Book {
    #[serde(skip)]
    variables: Vec<Variable>,
    #[serde(default)]
    pub(super) depth_expr: String,
    // Frozen model contours are kept as trimmed analytic curves. They do not
    // create an extra sketch or depend on a mutable tessellation face number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) face_regions: Vec<cad_values::Region2>,
    #[serde(default)]
    pub(super) offset_expr: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reference: Option<Reference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    source_ops: Vec<Op>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<sources::Source>,
    #[serde(default)]
    source_plane: usize,
    #[serde(default)]
    source_world: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_mount: Option<extrusion::Frame>,
    // Older books were evaluated in XY. Keep that convention until the
    // user explicitly attaches a reference in the current sketch frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reference_mount: Option<extrusion::Frame>,
    #[serde(default)]
    ops: Journal,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    actions: Vec<Action>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    clips: Vec<Clipboard>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    links: Vec<Link>,
    #[serde(default)]
    region: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    boundary: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    choices: Vec<RegionRef>,
    #[serde(default)]
    frame: Option<[Pt; 3]>,
}
impl Book {
    pub(super) fn pull_regions(&self) -> Result<Vec<sketch::Profile>> {
        if !self.face_regions.is_empty() {
            return extrusion::face_profiles(&self.face_regions);
        }
        let session = self.replay()?;
        let st = session.model.state();
        let ss = st
            .sketch(session.active_sketch.ok_or("Нет эскиза")?)
            .ok_or("Нет геометрии")?;
        if let Some(e) = solve_error(&ss.report) {
            return Err(e.into());
        }
        Ok(ss.profiles.clone())
    }
    pub(super) fn picked_regions(&self, ps: &[sketch::Profile]) -> Result<Vec<usize>> {
        self.resolve(ps)
    }
    pub(super) fn set_regions(&mut self, ps: &[sketch::Profile], ids: &[usize]) -> Result<()> {
        self.region = *ids.first().ok_or("Выберите замкнутую область")?;
        self.choices = ids
            .iter()
            .map(|&i| ps.get(i).map(RegionRef::new).ok_or("Потерян контур"))
            .collect::<std::result::Result<_, _>>()?;
        self.boundary = self.choices[0].outer.clone();
        Ok(())
    }
    pub(super) fn placed(&self, [x, y]: Pt) -> Pt {
        let [o, u, v] = self.frame.unwrap_or(BASIS);
        std::array::from_fn(|i| o[i] + (u[i] - o[i]) * x + (v[i] - o[i]) * y)
    }
    pub(super) fn frame_mut(&mut self) -> &mut [Pt; 3] {
        self.frame.get_or_insert(BASIS)
    }
    pub(super) fn append_section(
        &self,
        s: &mut Session,
        name: &str,
        [u, v, _, origin]: extrusion::Frame,
    ) -> Result<Vec<String>> {
        if self.reference.is_some()
            || !self.source_ops.is_empty()
            || self.ops.len() > 2000
            || self.frame.is_some_and(|f| f != BASIS)
        {
            return Err("Для операции нужен самостоятельный эскиз без внешних проекций и преобразования координат".into());
        }
        let plane = json!({"origin":origin,"x_dir":u,"y_dir":v});
        s.execute("sketch.create", &json!({"plane":plane,"name":name}))?;
        self.play(s, self.ops.len())?;
        let curves = {
            let st = s.model.state();
            let ss = st
                .sketch(s.active_sketch.ok_or("Нет активного эскиза")?)
                .ok_or("Нет геометрии эскиза")?;
            if let Some(err) = solve_error(&ss.report) {
                return Err(err.into());
            }
            ss.sketch
                .curves
                .iter()
                .filter(|c| !c.construction)
                .map(|c| c.id.clone())
                .collect()
        };
        s.execute("sketch.finish", &json!({}))?;
        Ok(curves)
    }
    pub(super) fn model_session(&self, frame: Option<extrusion::Frame>) -> Result<Box<Session>> {
        let mut book = self.clone();
        book.reference_mount = frame;
        let mut session = book.replay()?;
        session.execute("sketch.finish", &json!({}))?;
        Ok(session)
    }
    pub(super) fn cutting_session(
        &self,
        variables: &[Variable],
    ) -> Result<(Box<Session>, u64, assembly::Pose)> {
        let mut book = self.clone();
        book.variables = variables.to_vec();
        let session = book.replay()?;
        let id = session.active_sketch.ok_or("Нет эскиза")?;
        let state = session.model.state();
        let ss = state.sketch(id).ok_or("Нет геометрии")?;
        if let Some(err) = solve_error(&ss.report) {
            return Err(err.into());
        }
        let pose = book
            .reference_mount
            .map(assembly::Pose::from_frame)
            .unwrap_or_default();
        Ok((session, id, pose))
    }
    fn replay(&self) -> Result<Box<Session>> {
        // This host only uses the core sketch families. No CAM command provider.
        solidcraft_engine::cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
        if self.ops.len() > 2000 {
            return Err("Предел истории эскиза — 2000 операций".into());
        }
        let mut s = if let Some(source) = &self.reference {
            if source.step.len() > 8_000_000 {
                return Err("Слишком большая опорная модель".into());
            }
            let mut doc = solidcraft_engine::doc::Document::new("Эскиз");
            let sf =
                solidcraft_engine::io::step_import_feature(source.step.as_bytes(), "Base.step")?;
            let id = doc.add_feature(sf.kind, Some("Base"))?;
            doc.feature_mut(id).ok_or("Нет источника")?.body_names = vec!["Base".into()];
            Box::new(Session::new(doc))
        } else {
            Box::<Session>::default()
        };
        self.install_variables(&mut s)?;
        if !self.source_ops.is_empty() {
            if self.source_ops.len() > 2000 {
                return Err("Слишком длинная история опоры".into());
            }
            let plane = PLANES
                .get(self.source_plane)
                .ok_or("Неверная плоскость Source")?;
            let plane = if let Some([x, y, _, o]) = self.source_mount {
                json!({"origin":o,"x_dir":x,"y_dir":y})
            } else if self.source_world && self.source_plane == 1 {
                json!({"origin":[0,0,0],"x_dir":[1,0,0],"y_dir":[0,0,1]})
            } else {
                json!(plane)
            };
            s.execute("sketch.create", &json!({"plane":plane,"name":"Source"}))?;
            for (key, v) in &self.source_ops {
                self.guard(key, v)?;
                execute(&mut s, key, v)?;
                s.undo.clear();
            }
            s.execute("sketch.finish", &json!({}))?;
        }
        let plane = if let Some([x, y, _, o]) = self.reference_mount {
            json!({"origin":o,"x_dir":x,"y_dir":y})
        } else {
            json!("XY")
        };
        s.execute("sketch.create", &json!({"plane":plane}))?;
        self.play(&mut s, self.ops.len())?;
        Ok(s)
    }
    pub(super) fn validate(&self) -> Result<()> {
        if !self.face_regions.is_empty() {
            self.pull_regions()?;
            return Ok(());
        }
        let s = self.replay()?;
        let st = s.model.state();
        let ss = st
            .sketch(s.active_sketch.ok_or("Нет эскиза")?)
            .ok_or("Нет геометрии")?;
        if let Some(e) = solve_error(&ss.report) {
            return Err(e.into());
        }
        Ok(())
    }
    pub(super) fn extrude(
        &self,
        plane: &str,
        z: f64,
        h: f64,
    ) -> Result<(solidarcad_step::Body, f64)> {
        self.extrude_with_params(plane, z, h, None)
    }
    pub(super) fn straight_edges(&self) -> Result<Vec<(String, Pt, Pt)>> {
        let s = self.replay()?;
        let state = s.model.state();
        let ss = state.sketch(s.active_sketch.ok_or("Нет эскиза")?).ok_or("Нет геометрии")?;
        Ok(ss.sketch.curves.iter().filter_map(|curve| {
            let sketch::CurveKind::Line { a, b } = curve.kind else { return None };
            let (a, b) = (ss.sketch.point(a)?, ss.sketch.point(b)?);
            Some((curve.id.clone(), [a.x, a.y], [b.x, b.y]))
        }).collect())
    }
    pub(super) fn extrude_with_params(
        &self,
        plane: &str,
        z: f64,
        h: f64,
        params: Option<&extrusion::Params>,
    ) -> Result<(solidarcad_step::Body, f64)> {
        if !self.face_regions.is_empty() {
            let ps = self.pull_regions()?;
            let mut regions: Vec<_> = self
                .resolve(&ps)?
                .into_iter()
                .map(|i| ps[i].region.clone())
                .collect();
            if regions.len() > 1 {
                regions = sketch::merge_regions(&regions);
            }
            if let Some(p) = params {
                return solidarcad_step::drafted_prisms(plane, &regions, z, h, p.start, p.taper);
            }
            return solidarcad_step::prisms(plane, &regions, z, h);
        }
        let s = self.replay()?;
        let state = s.model.state();
        let ss = state
            .sketch(s.active_sketch.ok_or("Нет эскиза")?)
            .ok_or("Нет геометрии")?;
        if let Some(e) = solve_error(&ss.report) {
            return Err(e.into());
        }
        let ids = self.resolve(&ss.profiles)?;
        let mut regions: Vec<_> = ids.iter().map(|&i| ss.profiles[i].region.clone()).collect();
        if regions.len() > 1 {
            regions = sketch::merge_regions(&regions);
        }
        let (b, v) = if let Some(turn) = params.and_then(|p| p.revolution.as_ref()) {
            turn.build(plane, &regions, &ss.sketch)?
        } else if let Some(p) = params {
            solidarcad_step::drafted_prisms(plane, &regions, z, h, p.start, p.taper)?
        } else {
            solidarcad_step::prisms(plane, &regions, z, h)?
        };
        if let Some([o, a, c]) = self.frame {
            let row = |q: Pt| {
                let mut r = [0.; 4];
                let [i, j] = match plane {
                    "XZ" => [0, 2],
                    "YZ" => [1, 2],
                    _ => [0, 1],
                };
                r[i] = q[0];
                r[j] = q[1];
                r
            };
            let mut m = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], row(o)];
            let [i, j] = match plane {
                "XZ" => [0, 2],
                "YZ" => [1, 2],
                _ => [0, 1],
            };
            m[i] = row([a[0] - o[0], a[1] - o[1]]);
            m[j] = row([c[0] - o[0], c[1] - o[1]]);
            m[3][3] = 1.;
            if !m.iter().flatten().all(|x| x.is_finite() && x.abs() < 1e6)
                || (0..3).any(|i| {
                    (0..3).any(|j| {
                        ((0..3).map(|k| m[i][k] * m[j][k]).sum::<f64>()
                            - if i == j { 1. } else { 0. })
                        .abs()
                            > 1e-7
                    })
                })
            {
                return Err("Неверное преобразование эскиза".into());
            }
            b.transform(&m)?;
        }
        Ok((b, v))
    }
}
fn execute(s: &mut Session, k: &str, v: &V) -> Result<V> {
    if !v.is_object() || unsafe_input(v) {
        return Err("Неверные аргументы".into());
    }
    if k == "pattern.detach" {
        let id = v["pattern"].as_str().ok_or("Укажите массив")?;
        let key = s.active_sketch.ok_or("Нет эскиза")?;
        let sk = std::sync::Arc::make_mut(&mut s.doc).sketch_mut(key)?;
        let i = sk
            .patterns
            .iter()
            .position(|p| p.id == id)
            .ok_or("Нет массива")?;
        let pat = sk.patterns.remove(i);
        let constraints: std::collections::BTreeSet<_> =
            pat.instances.iter().flat_map(|x| &x.constraints).collect();
        sk.constraints.retain(|c|!constraints.contains(&c.id)&&!matches!(&c.kind,sketch::ConstraintKind::PatternSpacing{pattern,..} if pattern==id));
        s.refresh();
        return Ok(json!({"detached":id}));
    }
    let id = if matches!(
        k,
        "parameters.add" | "parameters.change" | "parameters.rename" | "parameters.delete"
    ) {
        k.to_owned()
    } else {
        if !allowed(k) || !v.is_object() || unsafe_input(v) {
            return Err("Команда вне режима эскиза".into());
        }
        format!("sketch.{k}")
    };
    let response = s.execute(&id, v)?;
    #[cfg(test)]
    audit::executed(&id);
    Ok(response)
}
// Kept in the journal reader for pre-existing sketches.
fn legacy_modify(k: &str) -> bool {
    matches!(k, "extend" | "scale" | "break")
}
fn allowed(k: &str) -> bool {
    legacy_modify(k) ||
    matches!(
        k,
        "insert_svg"
            | "insert_dxf"
            | "insert_airfoil"
            | "project"
            | "intersect"
            | "include_3d"
            | "project_to_surface"
            | "isoparametric_curve"
            | "spun_profile"
            | "fit_curves_to_section"
            | "intersection_curve"
            | "constraint.pierce"
            | "break_link"
            | "freeze_link"
            | "repair_link"
            | "resume_link"
            | "link_visibility"
            | "remove_link"
            | "update_references"
            | "references"
            | "auto_project"
            | "draw.dimensioned"
            | "constraint.horizontal_vertical"
            | "constraint.polygon"
            | "centerline"
            | "infinite"
            | "detach_point"
            | "toggle_driven"
            | "toggle_diameter"
            | "dimension_text"
            | "dimension_tolerance"
            | "offset.break"
            | "group.properties"
            | "group.open"
            | "group.close"
            | "unlink_curve_group"
            | "set_color"
            | "options"
            | "loose_ends"
            | "loose_ends.tie"
            | "auto_constrain_from_datum"
            | "merge_lines"
            | "spline.handles"
            | "spline.insert_point"
            | "spline.remove_point"
            | "spline.reset_handles"
            | "spline.reverse"
            | "spline.control_knots"
            | "spline.fit_tolerance"
            | "trim.path"
            | "replace"
            | "transform"
            | "equation_curve.edit"
            | "edit_text"
            | "blend_curve"
            | "chain"
            | "move_points"
            | "solve"
            | "move_point"
            | "constrainer"
            | "drag"
            | "drag_end"
            | "snap"
            | "glyphs"
            | "drawing_bounds"
            | "equation_curve"
    ) || GROUPS
        .iter()
        .flat_map(|x| x.1)
        .any(|x| x.0 == k && !k.starts_with('@'))
}

struct Trace {
    id: String,
    path: Vec<Pt>,
    infinite: bool,
    axis: bool,
    projected: bool,
    ink: Option<([u8; 3], f64)>,
    guide: bool,
}
#[derive(Default)]
struct Scene {
    solution: Option<sketch::SolveReport>,
    dimension_roles: std::collections::BTreeMap<String, bool>,
    dimensions_by_param: std::collections::BTreeMap<String, String>,
    patterns: Vec<(String, usize, Vec<String>)>,
    xyz: std::collections::BTreeMap<String, [f64; 3]>,
    wire_points: std::collections::BTreeMap<String, (String, usize)>,
    open_ends: Vec<Pt>,
    view: sketch::SketchView,
    refs: Vec<(String, String)>,
    hidden: Vec<String>,
    groups: Vec<String>,
    points: Vec<(String, Pt, bool)>,
    lines: Vec<Trace>,
    rules: Vec<(String, String, Option<Pt>)>,
    areas: Vec<f64>,
    profiles: Vec<sketch::Profile>,
    error: Option<String>,
    determined: Vec<String>,
    redundant: Vec<String>,
    dimension_ids: Vec<String>,
    participants: std::collections::BTreeMap<String, Vec<String>>,
    status: String,
    params: Vec<(String, String)>,
}
impl Scene {
    fn read(s: &mut Session) -> Result<Self> {
        let mut out = Self::default();
        let list = s.execute("parameters.list", &json!({}))?;
        if let Some(arr) = list.as_array().or_else(|| list["parameters"].as_array()) {
            for p in arr {
                if let Some(name) = p["name"].as_str() {
                    out.params.push((
                        name.into(),
                        p["expression"]
                            .as_str()
                            .map(String::from)
                            .unwrap_or_else(|| p["value"].to_string()),
                    ))
                }
            }
        }
        let state = s.model.state();
        let ss = state
            .sketch(s.active_sketch.ok_or("Нет эскиза")?)
            .ok_or("Пустой эскиз")?;
        let sk = &ss.sketch;
        {
            out.open_ends = sketch::loose_ends(sk)
                .open
                .into_iter()
                .filter_map(|i| sk.points.get(i).map(|p| [p.pos.x, p.pos.y]))
                .collect();
        }
        out.view = s
            .doc
            .sketch(s.active_sketch.ok_or("Нет эскиза")?)?
            .view
            .clone();
        let datum_links: std::collections::BTreeMap<_,_> = sk.links.iter().filter_map(|l| {
            if let sketch::LinkSource::SketchAxis { name } = &l.source {
                Some((l.id.as_str(), name.as_str()))
            } else {None}
        }).collect();
        let datum = |id: &Option<String>| id.as_deref().and_then(|k|datum_links.get(k).copied());
        for link in &sk.links {
            if datum_links.contains_key(link.id.as_str()) { continue; }
            out.refs.push((
                link.id.clone(),
                format!(
                    "{} · {:?} {} {}",
                    link.id,
                    link.kind,
                    if link.hidden { "скрыта" } else { "" },
                    if link.frozen {
                        "заморожена"
                    } else {
                        ""
                    }
                ),
            ));
        }
        let invisible = |id: &Option<String>| {
            id.as_ref().is_some_and(|id| {
                sk.view.hide_projected || sk.links.iter().any(|l| &l.id == id && l.hidden)
            })
        };
        let r = &ss.report;
        out.patterns = sk
            .patterns
            .iter()
            .map(|p| (p.id.clone(), p.instances.len() + 1, p.entities.clone()))
            .collect();
        out.solution = Some(r.clone());
        out.error = solve_error(r);
        out.redundant = r.redundant.clone();
        out.status = out.error.clone().unwrap_or_else(|| {
            let dof = r.shown_dof();
            let state = if dof == 0 {
                "Определён"
            } else {
                "Не полностью определён"
            };
            if r.redundant.is_empty() {
                format!("{state} · Степени свободы  {dof}")
            } else {
                format!(
                    "{state} · Свободы {dof} · Избыточные {}",
                    r.redundant.join(", ")
                )
            }
        });
        if let Some(w) = &r.wires {
            out.status.push_str(&format!(
                " · 3D {}{}",
                w.dof,
                if w.uncounted { " (оценка)" } else { "" }
            ));
        }
        for (pt, &fixed) in sk.points.iter().zip(&r.point_determined) {
            if fixed {
                out.determined.push(pt.id.clone())
            }
        }
        for (c, &fixed) in sk.curves.iter().zip(&r.curve_determined) {
            if fixed {
                out.determined.push(c.id.clone())
            }
        }
        for p in sk.points.iter() {
            if datum(&p.link).is_some() {
                out.hidden.push(p.id.clone());
                continue;
            }
            if invisible(&p.link) {
                out.hidden.push(p.id.clone())
            }
            out.points.push((p.id.clone(), [p.pos.x, p.pos.y], p.fixed))
        }
        for (i, c) in sk.curves.iter().enumerate() {
            if datum(&c.link).is_some() || invisible(&c.link) || c.construction && sk.view.hide_construction {
                continue;
            }
            out.lines.push(Trace {
                id: c.id.clone(),
                path: sk.polyline(i).into_iter().map(|p| [p.x, p.y]).collect(),
                infinite: c.infinite,
                axis: c.centerline,
                projected: c.link.is_some(),
                guide: c.construction,
                ink: None,
            })
        }
        for wire in &sk.wires {
            if invisible(&wire.link) {
                continue;
            }
            let project = |x: f64, y: f64, z: f64| [x - 0.42 * z, y + 0.42 * z];
            out.lines.push(Trace {
                id: wire.id.clone(),
                path: wire.pts.iter().map(|p| project(p.x, p.y, p.z)).collect(),
                infinite: false,
                axis: false,
                projected: wire.link.is_some(),
                guide: false,
                ink: wire
                    .ink_diameter
                    .map(|r| (wire.ink_color.unwrap_or([33, 100, 170]), r)),
            });
            for (i, p) in wire.fit.iter().enumerate() {
                let id = if wire.fit.len() == 1 {
                    wire.id.clone()
                } else if i == 0 {
                    format!("{}.start", wire.id)
                } else if i == wire.fit.len() - 1 {
                    format!("{}.end", wire.id)
                } else if wire.arc.is_some() {
                    format!("{}.through", wire.id)
                } else {
                    format!("{}.{}", wire.id, i + 1)
                };
                out.xyz.insert(id.clone(), [p.x, p.y, p.z]);
                out.wire_points.insert(id.clone(), (wire.id.clone(), i));
                out.points.push((id, project(p.x, p.y, p.z), false));
            }
        }
        for c in &sk.wire_constraints {
            let mut label = format!("{:?}", c.kind)
                .split(' ')
                .next()
                .unwrap_or("")
                .to_owned();
            if let Some(value) = c.kind.value() {
                out.dimension_ids.push(c.id.clone());
                out.dimension_roles.insert(c.id.clone(), c.driven);
                if let Some(name) = c.param.as_ref().or(c.driven_param.as_ref()) {
                    out.dimensions_by_param.insert(name.clone(), c.id.clone());
                    label = name.clone();
                }
                let (v, unit) = if c.kind.is_angle() {
                    (value.to_degrees(), "°")
                } else {
                    (value, " мм")
                };
                label = format!("{label} = {v:.3}{unit}");
                if c.driven {
                    label = format!("({label})");
                }
            }
            let mut ids = Vec::new();
            for p in c.kind.points() {
                if let Some((id, _)) = out
                    .wire_points
                    .iter()
                    .find(|(_, v)| v.0 == p.wire && v.1 == p.index)
                {
                    ids.push(id.clone());
                }
                ids.push(p.wire);
            }
            ids.sort();
            ids.dedup();
            out.participants.insert(c.id.clone(), ids);
            out.rules.push((c.id.clone(), label, None))
        }
        for g in &sk.groups {
            out.groups.push(g.id.clone())
        }
        for c in &sk.constraints {
            let mut ids = sk.constraint_points(&c.kind);
            ids.retain(|&i| datum(&sk.points[i].link).is_none());
            if c.kind.is_dimension() {
                out.dimension_ids.push(c.id.clone());
                out.dimension_roles.insert(c.id.clone(), c.driven);
                if let Some(name) = c.param.as_ref().or(c.driven_param.as_ref()) {
                    out.dimensions_by_param.insert(name.clone(), c.id.clone());
                }
            }
            out.participants.insert(
                c.id.clone(),
                ids.iter()
                    .filter_map(|&i| sk.points.get(i).map(|p| p.id.clone()))
                    .chain(
                        c.kind
                            .indices()
                            .1
                            .into_iter()
                            .filter_map(|i| sk.curves.get(i).map(|c| datum(&c.link).unwrap_or(&c.id).to_owned())),
                    )
                    .collect(),
            );
            let mid = (!ids.is_empty()).then(|| {
                std::array::from_fn(|j| {
                    ids.iter().map(|&i| [sk.points[i].pos.x,sk.points[i].pos.y][j]).sum::<f64>() / ids.len() as f64
                })
            });
            let name = format!("{:?}", c.kind);
            let mut label = name.split([' ', '{', '(']).next().unwrap_or("").to_string();
            if let Some(n) = c.param.as_ref().or(c.driven_param.as_ref()) {
                label = format!(
                    "{} = {}",
                    n,
                    out.params
                        .iter()
                        .find(|p| &p.0 == n)
                        .map(|p| p.1.as_str())
                        .unwrap_or(&label)
                )
            }
            if let Some(text) = display::dim_text(c) {
                label = if let Some(n) = c.param.as_ref().or(c.driven_param.as_ref()) {
                    format!("{n} = {text}")
                } else {
                    text
                };
            }
            out.rules.push((c.id.clone(), label, mid));
        }
        out.profiles = ss.profiles.clone();
        out.areas = ss.profiles.iter().map(|p| p.area).collect();
        Ok(out)
    }
}

type Item = (&'static str, &'static str);
const GROUPS: &[(&str, &[Item])] = &[
    (
        "Создание",
        &[
            ("@select", "Выбор"),
            ("line", "Отрезок"),
            ("line.midpoint", "От середины"),
            ("point", "Точка"),
            ("rectangle.two_point", "Прямоугольник"),
            ("rectangle.center", "Из центра"),
            ("rectangle.edge_center", "От середины ребра"),
            ("rectangle.three_point", "По 3 точкам"),
            ("rectangle.rounded", "С радиусом"),
            ("circle.center", "Окружность"),
            ("circle.two_point", "По диаметру"),
            ("circle.three_point", "По 3 точкам ○"),
            ("arc.center_point", "Дуга из центра"),
            ("arc.three_point", "Дуга 3 точки"),
            ("arc.tangent", "Касательная дуга"),
            ("ellipse", "Эллипс"),
            ("conic", "Коника"),
        ],
    ),
    (
        "Фигуры и кривые",
        &[
            ("polygon.inscribed", "Вписанный"),
            ("polygon.circumscribed", "Описанный"),
            ("polygon.edge", "По стороне"),
            ("slot.center_to_center", "Паз по центрам"),
            ("slot.overall", "По габариту"),
            ("slot.center_point", "Паз из центра"),
            ("slot.arc_center", "Дуговой паз"),
            ("slot.arc_three_point", "Дуговой по 3 точкам"),
            ("circle.two_tangent", "2 касательные"),
            ("circle.three_tangent", "3 касательные"),
            ("spline.fit_point", "Сплайн"),
            ("spline.control_point", "По полюсам"),
            ("spline.control_point_5", "Степень 5"),
            ("text", "Текст"),
            ("equation_curve", "По уравнению"),
        ],
    ),
    (
        "Изменить",
        &[
            ("fillet", "Скругление"),
            ("chamfer.equal_distance", "Фаска"),
            ("chamfer.two_distance", "Фаска 2 длины"),
            ("chamfer.distance_angle", "Фаска по углу"),
            ("offset", "Смещение"),
            ("trim", "Обрезать"),
            ("point.divide", "Разделить"),
            ("merge_lines", "Объединить"),
            ("trim.path", "Обрезать росчерком"),
            ("copy", "Копировать"),
            ("cut", "Вырезать"),
            ("paste", "Вставить"),
            ("construction", "Вспомогательная"),
            ("centerline", "Осевая"),
            ("infinite", "Бесконечная"),
            ("delete", "Удалить"),
        ],
    ),
    (
        "Размеры и связи",
        &[
            ("dimension", "Размер"),
            ("constraint.horizontal", "Горизонталь"),
            ("constraint.vertical", "Вертикаль"),
            ("constraint.coincident", "Совпадение"),
            ("constraint.tangent", "Касание"),
            ("constraint.equal", "Равенство"),
            ("constraint.parallel", "Параллельность"),
            ("constraint.perpendicular", "Перпендикулярность"),
            ("constraint.fix", "Фиксация"),
            ("constraint.midpoint", "Середина"),
            ("constraint.concentric", "Концентричность"),
            ("constraint.collinear", "Коллинеарность"),
            ("constraint.symmetry", "Симметрия"),
            ("constraint.curvature", "Кривизна G2"),
            ("constraint.polygon", "Правильный многоугольник"),
            ("auto_constrain", "Автосвязи"),
        ],
    ),
    (
        "Копии и проекции",
        &[
            ("@project", "Проекция"),
            ("@intersect", "Пересечение"),
            ("@region", "Область"),
            ("move", "Переместить / копировать"),
            ("mirror", "Зеркало"),
            ("pattern.rectangular", "По сетке"),
            ("pattern.circular", "По кругу"),
            ("group.make", "Группа"),
            ("loose_ends", "Разрывы"),
            ("loose_ends.tie", "Связать концы"),
            ("@files", "SVG / DXF"),
            ("inspect", "Диагностика"),
            ("@more", "Команды"),
        ],
    ),
    (
        "3D",
        &[
            ("brush_3d", "Кисть"),
            ("edit_ink", "Стиль штриха"),
            ("move_ink", "Перенос штриха"),
            ("scale_ink", "Масштаб штриха"),
            ("paste_ink", "Копия штриха"),
            ("erase_ink", "Стереть штрих"),
            ("point3d", "Точка XYZ"),
            ("line3d", "Отрезок XYZ"),
            ("arc3d", "Дуга XYZ"),
            ("spline3d", "Сплайн XYZ"),
            ("spline3d.control_point", "По полюсам XYZ"),
            ("blend_curve3d", "Сопряжение XYZ"),
            ("constraint.along_axis", "Вдоль оси"),
            ("constraint.on_plane", "На плоскости"),
            ("move3d", "Сместить точку"),
        ],
    ),
    (
        "Связи и правка",
        &[
            ("constraint.horizontal_vertical", "Авто H/V"),
            ("blend_curve", "Переход"),
            ("spline.insert_point", "Вставить узел"),
            ("spline.remove_point", "Удалить узел"),
            ("spline.reverse", "Обратить"),
            ("spline.control_polygon", "Каркас сплайна"),
            ("spline.handles", "Показать ручки"),
            ("spline.reset_handles", "Сброс ручек"),
            ("auto_constrain_from_datum", "Авто от базы"),
            ("dimension_tolerance", "Допуск размера"),
            ("group.open", "Открыть группу"),
            ("group.close", "Закрыть группу"),
            ("group.ungroup", "Разгруппировать"),
            ("toggle_driven", "Справочный"),
            ("toggle_diameter", "Ø / R"),
            ("offset.break", "Разорвать оффсет"),
        ],
    ),
    (
        "Построения",
        &[
            ("crosshairs", "Оси начала"),
            ("construction_line", "По точкам"),
            ("construction_line.horizontal", "Горизонтальная"),
            ("construction_line.vertical", "Вертикальная"),
            ("construction_line.angle", "По углу"),
            ("construction_line.parallel", "Параллельная"),
            ("construction_line.perpendicular", "Перпендикулярная"),
            ("construction_line.bisector", "Биссектриса"),
            ("construction_line.tangent_at", "Касательная в точке"),
            ("construction_line.tangent_external", "Из внешней точки"),
            ("construction_line.tangent_two", "Общая касательная"),
        ],
    ),
    (
        "Кривые и правка",
        &[
            ("equation_curve.edit", "Править формулу"),
            ("spline.control_knots", "Узловой сплайн"),
            ("spline.fit_tolerance", "Аппроксимация"),
            ("edit_text", "Править текст"),
            ("transform", "Преобразование"),
            ("move_point", "Точка в U,V"),
            ("move_points", "Сдвиг точек"),
            ("detach_point", "Отделить точку"),
            ("group.properties", "Свойства группы"),
            ("unlink_curve_group", "Исключить из связи"),
            ("constrainer", "Близкое ограничение"),
            ("dimension_text", "Сброс подписи"),
            ("chain", "Цепочка"),
        ],
    ),
    (
        "Внешняя геометрия",
        &[
            ("project", "Проекция со связью"),
            ("include_3d", "Включить 3D"),
            ("intersect", "Сечение"),
            ("project_to_surface", "На поверхность"),
            ("intersection_curve", "Линия пересечения"),
            ("constraint.pierce", "Прокол"),
            ("isoparametric_curve", "Изолиния"),
            ("fit_curves_to_section", "Контур сечения"),
            ("spun_profile", "Профиль вращения"),
            ("replace", "Заменить эскиз"),
        ],
    ),
    (
        "Ссылки",
        &[
            ("references", "Показать ссылки"),
            ("update_references", "Обновить"),
            ("freeze_link", "Заморозить"),
            ("resume_link", "Возобновить"),
            ("break_link", "Разорвать связь"),
            ("link_visibility", "Видимость"),
            ("repair_link", "Переназначить"),
            ("remove_link", "Удалить"),
        ],
    ),
    (
        "Настройка и анализ",
        &[
            ("options", "Отображение"),
            ("set_color", "Цвет"),
            ("auto_project", "Автопроекция"),
            ("snap", "Проверка привязки"),
            ("solve", "Решение"),
            ("glyphs", "Значки связей"),
            ("drawing_bounds", "Габариты SVG / DXF"),
        ],
    ),
];
fn label(k: &str) -> &str {
    if k=="@measure"{return "Измерить";}
    GROUPS
        .iter()
        .flat_map(|x| x.1)
        .find(|x| x.0 == k)
        .map_or(k, |x| x.1)
}
fn needed(k: &str) -> usize {
    match k {
        "construction_line" => 2,
        "spline.control_knots" | "spline.fit_tolerance" | "brush_3d" => usize::MAX,
        k if k.starts_with("construction_line.") => 1,
        "line3d" => 2,
        "arc3d" => 3,
        "trim.path" | "spline3d" | "spline3d.control_point" => usize::MAX,
        "point3d"
        | "point"
        | "text"
        | "arc.tangent"
        | "circle.two_tangent"
        | "circle.three_tangent" => 1,
        "line"
        | "line.midpoint"
        | "rectangle.two_point"
        | "rectangle.rounded"
        | "rectangle.center"
        | "circle.center"
        | "circle.two_point"
        | "polygon.inscribed"
        | "polygon.circumscribed"
        | "polygon.edge" => 2,
        "slot.center_to_center"
        | "slot.overall"
        | "slot.center_point"
        | "rectangle.edge_center"
        | "rectangle.three_point"
        | "circle.three_point"
        | "arc.center_point"
        | "arc.three_point"
        | "ellipse"
        | "conic" => 3,
        "slot.arc_center" | "slot.arc_three_point" => 4,
        "spline.fit_point" | "spline.control_point" | "spline.control_point_5" => usize::MAX,
        _ => 0,
    }
}
fn dist(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn val(s: &str) -> V {
    s.trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_or_else(|_| json!(s.trim()), |v| json!(v))
}
pub(super) struct Studio2 {
    feedback: diagnostics::Feedback,
    source_prefix: String,
    exchange: exchange::Options,
    motion: Option<(String, Vec<Pt>)>,
    batch_values: Option<Vec<(String, String)>>,
    conflicts: Vec<String>,
    pattern_count: [String; 2],
    pattern_edit: String,
    queued_tool: Option<String>,
    workplane: usize,
    orbit_point: Option<[f64; 3]>,
    continuation: bool,
    source_id: u64,
    new_name: String,
    recent: Vec<(Book, Box<Session>)>,
    cache: Option<Book>,
    session: Option<Box<Session>>,
    pending_copy: Option<(Rc<Snapshot>, u32)>,
    paste_received: bool,
    history: history::Timeline,
    scene: Scene,
    tab: usize,
    tool: String,
    picks: Vec<String>,
    mirror: selection::Mirror,
    pattern: patterns::Pattern,
    last_edge: Option<selection::EdgeClick>,
    offset_chain: bool,
    offset_options: modify::OffsetOptions,
    move_pivot: Option<Pt>,
    picking_pivot: bool,
    pub(super) sketch_axes_hidden: bool,
    pub(super) sketch_axis_labels: [&'static str; 2],
    measurement: Vec<Pt>,
    measure_refs: [Option<String>;2],
    xy: Vec<Pt>,
    z_values: Vec<f64>,
    forms: forms::Forms,
    level: f64,
    axis: usize,
    filename: String,
    editing: Option<(String, String)>,
    filters: [bool; 4],
    box_start: Option<Pt>,
    pressed: Option<(Pt, Option<String>)>,
    change_preview: Option<(Op, std::result::Result<changes::Delta, String>)>,
    cycle: usize,
    cycle_pos: Option<Pt>,
    bypass_infer: bool,
    separate: bool,
    at: Pt,
    guide: bool,
    palette: interaction::Palette,
    magnet: bool,
    show: bool,
    show_dims: bool,
    dim_precision: usize,
    dim_stack: bool,
    #[cfg(test)]
    canvas_origin: Pos2,
    view_size: Vec2,
    fit_pending: bool,
    ids: bool,
    amount: String,
    second: String,
    angle: f64,
    n: usize,
    ny: usize,
    copy: bool,
    chain: bool,
    driven: bool,
    kind: String,
    text: String,
    name: String,
    expression: String,
    command: String,
    raw: String,
    search: command_search::Search,
    report: String,
    dims: [String; 3],
    entry: inline::Entry,
    auto_dim: bool,
    locate: bool,
    polar: bool,
    span: f64,
    direction: f64,
    drag: Option<String>,
    live: Option<forms::Preview>,
    start_drag: Pt,
    ink_color: [u8; 3],
    guide_length: String,
    guide_distance: String,
    solution: usize,
    projections: Vec<Vec<Pt>>,
    projection_picker: Option<projection::Picker>,
    source: usize,
    associative: bool,
    projected_from: Option<usize>,
}
impl Studio2 {
    fn new(tool: Tool) -> Self {
        Self {
            feedback: Default::default(),
            source_prefix: String::new(),
            exchange: Default::default(),
            motion: None,
            batch_values: None,
            conflicts: vec![],
            pattern_count: Default::default(),
            pattern_edit: String::new(),
            queued_tool: None,
            workplane: 0,
            orbit_point: None,
            continuation: false,
            source_id: 0,
            new_name: String::new(),
            recent: vec![],
            cache: None,
            session: None,
            pending_copy: None,
            paste_received: false,
            history: Default::default(),
            scene: Scene::default(),
            tab: 0,
            tool: match tool {
                Tool::Poly => "line",
                Tool::Circle => "circle.center",
                Tool::Rect => "rectangle.two_point",
            }
            .into(),
            picks: vec![],
            mirror: Default::default(),
            pattern: Default::default(),
            last_edge: None,
            offset_chain: false,
            offset_options: Default::default(),
            move_pivot: None,
            picking_pivot: false,
            sketch_axes_hidden: false,
            sketch_axis_labels: ["X","Y"],
            measurement: vec![],
            measure_refs: Default::default(),
            xy: vec![],
            z_values: vec![],
            forms: Default::default(),
            level: 0.,
            axis: 0,
            filename: "sketch.svg".into(),
            editing: None,
            filters: [true; 4],
            box_start: None,
            pressed: None,
            change_preview: None,
            cycle: 0,
            cycle_pos: None,
            bypass_infer: false,
            separate: false,
            at: [0.; 2],
            guide: false,
            palette: Default::default(),
            magnet: true,
            show: true,
            show_dims: true,
            dim_precision: 6,
            dim_stack: false,
            #[cfg(test)]
            canvas_origin: Pos2::ZERO,
            view_size: vec2(640., 480.),
            fit_pending: true,
            ids: false,
            amount: "5".into(),
            second: "10".into(),
            angle: 0.,
            n: 6,
            ny: 1,
            copy: false,
            chain: true,
            driven: false,
            kind: "auto".into(),
            text: "Кинетра".into(),
            name: "L".into(),
            expression: "60 mm".into(),
            command: "draw.dimensioned".into(),
            raw: "{}".into(),
            search: Default::default(),
            report: String::new(),
            dims: Default::default(),
            entry: Default::default(),
            auto_dim: false,
            locate: false,
            polar: false,
            span: 25.,
            direction: 0.,
            drag: None,
            live: None,
            start_drag: [0.; 2],
            ink_color: [33, 100, 170],
            guide_length: String::new(),
            guide_distance: String::new(),
            solution: 0,
            projections: vec![],
            projection_picker: None,
            source: 0,
            associative: true,
            projected_from: None,
        }
    }
    fn request_tool(&mut self, k: &str) {
        if !self.xy.is_empty() && !(self.continuation && self.xy.len() == 1) {
            self.queued_tool = Some(k.into());
        } else {
            self.choose(k)
        }
    }
    fn choose(&mut self, k: &str) {
        if self.feedback.duplicate {
            self.picks.clear();
        }
        self.pattern_count = Default::default();
        self.offset_options = Default::default();
        if matches!(k, "pattern.circular" | "pattern.rectangular") {
            self.n = 3;
            self.ny = 3;
        } else if self.is_pattern() {
            self.n = 6;
            self.ny = 1;
        }
        self.pattern_edit.clear();
        self.feedback = Default::default();
        self.conflicts.clear();
        self.queued_tool = None;
        self.continuation = false;
        self.z_values.clear();
        self.measurement.clear();
        self.measure_refs = Default::default();
        self.tool = k.into();
        self.clear_selection_state();
        if matches!(k, "mirror" | "pattern.circular" | "pattern.rectangular" | "move") {
            self.prepare_objects();
        } else if !axes::accepts_axis(k) {
            self.picks.retain(|id| !axes::is_axis(id));
        }
        if self.is_profile_edit() {
            self.prepare_profile_edit();
        }
        if k == "move" {
            self.copy = false;
        }
        self.box_start = None;
        self.pressed = None;
        self.change_preview = None;
        self.cycle = 0;
        self.palette.reopen = true;
        self.palette.pending = true;
        self.palette.hint.clear();
        self.second = if k == "move" {
            "0"
        } else if k == "pattern.rectangular" {
            "40"
        } else if k == "dimension_tolerance" {
            "0.1"
        } else {
            "10"
        }
        .into();
        self.reset_projection_preview();
        self.reset_fields();
        self.init_form(k);
        self.xy.clear();
        self.palette.refs.clear();
        self.report.clear();
        self.live = None;
        self.drag = None;
        if needed(k) > 0
            && !k.starts_with("construction_line")
            && !matches!(
                k,
                "arc.tangent" | "circle.two_tangent" | "circle.three_tangent"
            )
        {
            self.picks.clear()
        }
        self.angle = match k {
            "pattern.circular" => 360.,
            "chamfer.distance_angle" => 45.,
            _ => 0.,
        };
        self.amount = match k {
            "move" => "0",
            "pattern.rectangular" => "40",
            "scale" | "scale_ink" => "2",
            "brush_3d" | "edit_ink" => "1",
            "offset" => "2",
            "dimension_tolerance" => "0.1",
            "conic" => "0.5",
            "dimension" => "",
            "fillet" => "3",
            _ => "5",
        }
        .into()
    }
    fn refresh(&mut self, b: &Book) -> Result<()> {
        if let Some(c) = &self.cache
            && c != b
            && c.variables == b.variables
            && c.ops == b.ops
            && c.actions == b.actions
            && c.clips == b.clips
            && c.links == b.links
            && c.source_ops == b.source_ops
            && c.source_world == b.source_world
            && c.source_mount == b.source_mount
            && c.reference_mount == b.reference_mount
            && c.source_plane == b.source_plane
            && c.reference == b.reference
        {
            self.cache = Some(b.clone());
        }
        if self.cache.as_ref() != Some(b) {
            let mut s = self.resume(b)?;
            let scene = Scene::read(&mut s)?;
            self.install_session(b, s, scene);
        }
        Ok(())
    }
    fn install_session(&mut self, b: &Book, s: Box<Session>, scene: Scene) {
        self.scene = scene;
        self.pressed = None;
        self.change_preview = None;
        self.remember_session();
        self.cache = Some(b.clone());
        self.session = Some(s);
        self.mark_projections(b);
        self.editing = None;
        self.batch_values = None;
        self.motion = None;
        self.conflicts.clear();
        self.feedback = Default::default();
        self.report.clear();
        self.history = Default::default();
        self.xy.clear();
        self.reset_fields();
        self.continuation = false;
        self.palette.refs.clear();
        self.picks.clear();
        self.clear_selection_state();
        self.live = None;
        self.drag = None;
    }
    fn run(&mut self, b: &mut Book, mut ops: Vec<Op>) -> Result<()> {
        self.feedback = Default::default();
        if ops.is_empty() {
            return Ok(());
        }
        self.refresh(b)?;
        self.conflicts.clear();
        if ops.len() == 1 && ops[0].0 == "copy" {
            let v = ops.pop().unwrap().1;
            let s = self.session.as_mut().ok_or("Нет сеанса")?;
            execute(s, "copy", &v)?;
            self.pending_copy = Some((
                Snapshot::capture(s, s.sketch_clipboard.as_ref().ok_or("Буфер пуст")?)?,
                0,
            ));
            self.report = "Скопировано".into();
            return Ok(());
        }
        let mut clip = None;
        if ops.len() == 1 && ops[0].0 == "paste" {
            let (frozen, pastes) = self
                .pending_copy
                .as_ref()
                .ok_or("Сначала скопируйте или вырежьте геометрию")?;
            clip = Some(Clipboard {
                at: b.ops.len(),
                paste: b.ops.len(),
                params: V::Null,
                frozen: Some(frozen.clone()),
                pastes: *pastes,
            });
        }
        let style = self.palette.style;
        let typed = style >= 2
            && matches!(self.tool.as_str(), "line" | "line.midpoint")
            && ops.len() == 1
            && matches!(ops[0].0.as_str(), "line" | "line.midpoint" | "draw.dimensioned");
        if b.ops.len() + ops.len() + usize::from(typed) > 2000 {
            return Err("Предел истории эскиза — 2000 операций".into());
        }
        let anchors = if ops.len()==1 && (ops[0].0==self.tool || ops[0].0=="draw.dimensioned") {
            self.axis_anchors()
        } else {Vec::new()};
        let mut trial = Box::new(self.session.as_ref().ok_or("Нет сеанса")?.scratch());
        let s = &mut *trial;
        if let Some(copy) = &clip
            && let Some(data) = &copy.frozen
        {
            data.install(s, copy.pastes)?;
        }
        let mut created = Vec::new();
        let mut reply = V::Null;
        let result = (|| -> Result<Scene> {
            for (k, v) in &ops {
                b.guard(k, v)?;
                reply = execute(s, k, v)?;
                if k == "drag_end"
                    && let Some(msg) = reply["constraint"]["error"].as_str()
                {
                    return Err(format!("Привязка отклонена · {msg}").into());
                }
                if k.starts_with("constraint.")
                    && reply["redundant"] == true
                    && reply["created"]["constraints"]
                        .as_array()
                        .is_some_and(|v| v.is_empty())
                {
                    self.feedback.duplicate = true;
                    if let Some(id) = reply["constraint"].as_str() {
                        self.picks = vec![id.into()]
                    }
                    return Err(format!(
                        "Уже задано · {}",
                        reply["constraint"].as_str().unwrap_or(k)
                    )
                    .into());
                }
                for name in ["warnings", "param_warnings"] {
                    if let Some(values) = reply[name].as_array() {
                        self.feedback.warnings.extend(values.iter().map(|v| {
                            v.as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| v.to_string())
                        }));
                    }
                }
                created.extend(history::outputs(&reply));
            }
            if typed {
                let state = s.model.state();
                let sk = &state
                    .sketch(s.active_sketch.ok_or("Нет эскиза")?)
                    .ok_or("Нет геометрии")?
                    .sketch;
                let id = sk.curves.last().ok_or("Нет отрезка")?.id.clone();
                let op = if style == 2 { "centerline" } else { "infinite" };
                let v = json!({"curves":[id],"value":true});
                execute(s, op, &v)?;
                ops.push((op.to_string(), v));
            } else if self.guide && self.has_line_style() && ops.len()==1
                && (ops[0].0==self.tool || ops[0].0=="draw.dimensioned")
                && (needed(&self.tool) > 0 || self.tool == "equation_curve")
            {
                // Some composite creators only mark their centre curves. Only
                // promote new geometry, never the tangent or snapped references.
                let active=s.active_sketch.ok_or("Нет эскиза")?;
                let before=self.session.as_ref().unwrap().model.state();
                let old=&before.sketch(active).ok_or("Нет исходной геометрии")?.sketch;
                let state=s.model.state();
                let sk=&state.sketch(active).ok_or("Нет геометрии")?.sketch;
                let old_ids=old.curves.iter().map(|c|&c.id).collect::<std::collections::BTreeSet<_>>();
                let curves=sk.curves.iter().filter(|c|!c.construction && !old_ids.contains(&c.id))
                    .map(|c|&c.id).collect::<Vec<_>>();
                let points=sk.points.iter().filter(|p|self.tool=="point" && !p.construction && old.points.iter().all(|q|q.id!=p.id))
                    .map(|p|&p.id).collect::<Vec<_>>();
                if !curves.is_empty() || !points.is_empty() {
                    if b.ops.len()+ops.len()>=2000 {
                        return Err("Предел истории эскиза — 2000 операций".into());
                    }
                    let mut v=json!({"value":true});
                    if !curves.is_empty(){v["curves"]=json!(curves);}
                    if !points.is_empty(){v["points"]=json!(points);}
                    execute(s,"construction",&v)?;
                    ops.push(("construction".into(),v));
                }
            }
            for (op, result) in self.attach_axes(s,&anchors)? {
                if b.ops.len()+ops.len()>=2000 {
                    return Err("Предел истории эскиза — 2000 операций".into());
                }
                created.extend(history::outputs(&result));
                ops.push(op);
            }
            let scene = Scene::read(s)?;
            if let Some(ref error) = scene.error {
                self.conflicts = scene.rejected_entities().into_iter().collect();
                return Err(error.clone().into());
            }
            // A blocked mouse drag is not an edit. Discard its trial session too,
            // so replay, undo and the live solver all start at exactly the same state.
            if self.tool == "@select"
                && ops
                    .first()
                    .is_some_and(|(k, _)| matches!(k.as_str(), "move_point" | "drag"))
                && scene.rules.len() == self.scene.rules.len()
                && scene
                    .rules
                    .iter()
                    .zip(&self.scene.rules)
                    .all(|(a, b)| a.0 == b.0 && a.1 == b.1)
                && scene.points.len() == self.scene.points.len()
                && scene
                    .points
                    .iter()
                    .zip(&self.scene.points)
                    .all(|(p, q)| p.0 == q.0 && dist(p.1, q.1) < 1e-8)
                && scene.lines.len() == self.scene.lines.len()
                && scene.lines.iter().zip(&self.scene.lines).all(|(a, b)| {
                    a.id == b.id
                        && a.path.len() == b.path.len()
                        && a.path.iter().zip(&b.path).all(|(p, q)| dist(*p, *q) < 1e-8)
                })
            {
                return Err("Положение не изменилось. Проверьте размеры и ограничения.".into());
            }
            #[cfg(test)]
            {
                audit::committed(&ops, s);
                audit::example(self, b, &ops, s);
            }
            Ok(scene)
        })();
        match result {
            Err(e) => {
                if !self.feedback.duplicate {
                    self.explain_failure(&ops);
                }
                Err(e)
            }
            Ok(scene) => {
                self.motion = None;
                if ops.iter().any(|o| o.0 == "cut") {
                    let source = self.session.as_ref().ok_or("Нет сеанса")?;
                    let data = trial.sketch_clipboard.as_ref().ok_or("Буфер пуст")?;
                    self.pending_copy = Some((Snapshot::capture(source, data)?, 0));
                } else if clip.is_some()
                    && let Some((_, n)) = &mut self.pending_copy
                    && let Some(data) = &trial.sketch_clipboard
                {
                    *n = data.pastes;
                }
                trial.undo.clear();
                self.remember_session();
                self.session = Some(trial);
                if ops.last().is_some_and(|o| o.0 == "drag_end") {
                    self.report = if let Some(error) = reply["constraint"]["error"].as_str() {
                        format!("Привязка отклонена · {error}")
                    } else {
                        "Привязка сохранена".into()
                    };
                } else if ops.last().is_some_and(|o| {
                    o.0 == "loose_ends" || o.0 == "inspect" || self.tool == "@more"
                }) {
                    self.report = reply.to_string().chars().take(900).collect()
                } else {
                    self.report.clear()
                }
                for (k, v) in &ops {
                    if k == "parameters.rename"
                        && let (Some(old), Some(new)) = (v["name"].as_str(), v["new_name"].as_str())
                    {
                        for formula in [&mut b.depth_expr, &mut b.offset_expr] {
                            *formula =
                                solidcraft_engine::doc::expr::rename_reference(formula, old, new)
                        }
                    }
                }
                let drawing = ops
                    .iter()
                    .any(|(k, _)| needed(k) > 0 || k == "draw.dimensioned");
                if ops.iter().any(|(k, _)| {
                    matches!(k.as_str(), "auto_constrain" | "auto_constrain_from_datum")
                }) && let Some(message) =
                    diagnostics::auto_profile_change(&self.scene.areas, &scene.areas)
                {
                    self.feedback.warnings.push(message);
                }
                if ops.len() == 1 && modify::corner(&ops[0].0)
                    && let Some(ids) = b.corner_selection(&self.scene, &scene)
                {
                    b.set_regions(&scene.profiles, &ids)?;
                } else {
                    b.update_selection(&self.scene, &scene, drawing);
                }
                self.scene = scene;
                if let Some(clip) = clip {
                    b.clips.push(clip);
                }
                self.change_preview = None;
                self.feedback.changed = true;
                self.feedback.created = created.clone();
                b.append_action(ops, created);
                self.mark_projections(b);
                if b.selected(&self.scene).is_none() && !b.boundary.is_empty() {
                    self.report="Проверьте границы и отверстия. Выберите область заново или отмените правку.".into();
                }
                self.cache = Some(b.clone());
                self.clear_selection_state();
                self.xy.clear();
                if drawing || needed(&self.tool) == 0 && !self.fields().is_empty() {
                    self.reset_fields();
                }
                self.palette.refs.clear();
                self.picks.clear();
                Ok(())
            }
        }
    }
    fn one(&mut self, b: &mut Book, key: &str, v: V) {
        if let Err(e) = self.run(b, vec![(key.into(), v)]) {
            self.report = e.to_string()
        }
    }
    fn args(&self) -> Result<V> {
        let k = self.tool.as_str();
        let q = &self.xy;
        let ids = &self.picks;
        let m = val(&self.amount);
        let w = val(&self.second);
        let need = needed(k);
        if (need != usize::MAX && q.len() < need) || (need == usize::MAX && q.len() < 2) {
            return Err("Укажите точки на поле или введите координаты".into());
        }
        let a = q.first().copied().unwrap_or(self.at);
        let b = q.get(1).copied().unwrap_or(self.at);
        let c = q.get(2).copied().unwrap_or(self.at);
        let id = |i: usize| ids.get(i).ok_or("Выберите геометрию на поле или в списке");
        let r = dist(a, b);
        let ang = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
        let xyz: Vec<_> = q
            .iter()
            .enumerate()
            .map(|(i, &[x, y])| [x, y, self.z_values.get(i).copied().unwrap_or(self.level)])
            .collect();
        let mut v = match k {
            "crosshairs" | "inspect" => json!({}),
            "spline.control_polygon" => json!({"curve":id(0)?}),
            "construction_line" => json!({"at":a,"through":b}),
            s if s.starts_with("construction_line.") => {
                let mode = &s[18..];
                let mut v = json!({"at":a});
                if !matches!(mode, "horizontal" | "vertical" | "angle") {
                    v["curve"] = json!(id(0)?)
                }
                if matches!(mode, "bisector" | "tangent_two") {
                    v["curve2"] = json!(id(1)?)
                }
                if mode == "angle" {
                    v["angle"] = json!(self.angle)
                }
                if matches!(mode, "horizontal" | "vertical" | "parallel")
                    && !self.guide_distance.is_empty()
                {
                    v["offset"] = val(&self.guide_distance)
                }
                if matches!(
                    mode,
                    "horizontal" | "vertical" | "angle" | "parallel" | "perpendicular"
                ) && !self.guide_length.is_empty()
                {
                    v["length"] = val(&self.guide_length)
                }
                if self.solution > 0 {
                    v["solution"] = json!(self.solution)
                }
                v
            }
            "brush_3d" => json!({"points":xyz,"diameter":m,"color":self.ink_color}),
            "paste_ink" | "move_ink" | "erase_ink" | "edit_ink" | "scale_ink" => {
                let session = self.session.as_ref().ok_or("Нет эскиза")?;
                let sk = session.active_sketch.ok_or("Нет эскиза")?;
                let state = session.model.state();
                let ss = state.sketch(sk).ok_or("Нет геометрии")?;
                let mut strokes = vec![];
                for name in ids {
                    let wire = ss
                        .sketch
                        .wires
                        .iter()
                        .find(|x| x.id == *name && x.ink_diameter.is_some())
                        .ok_or("Выберите штрих целиком")?;
                    if k == "paste_ink" {
                        let pts: Vec<_> = wire
                            .fit
                            .iter()
                            .map(|q| [q.x + self.at[0], q.y + self.at[1], q.z + self.level])
                            .collect();
                        strokes.push(json!({"points":pts,"diameter":wire.ink_diameter,"color":wire.ink_color.unwrap_or(self.ink_color)}))
                    } else {
                        strokes.push(json!({"sketch":sk,"wire":name}))
                    }
                }
                if strokes.is_empty() {
                    return Err("Выберите штрих".into());
                }
                let mut v = json!({"strokes":strokes});
                if k == "edit_ink" {
                    v["diameter"] = m.clone();
                    v["color"] = json!(self.ink_color)
                }
                if k == "move_ink" {
                    v["by"] = json!([self.at[0], self.at[1], self.level])
                }
                if k == "scale_ink" {
                    v["factor"] = m
                }
                v
            }
            "trim.path" => json!({"points":q}),
            "copy" | "cut" => json!({"entities":ids}),
            "paste" => json!({"at":self.at}),
            "dimension_tolerance" => json!({"dimension":id(0)?,"tolerance":{"plus":m,"minus":w}}),
            "spline.handles" => json!({"curve":id(0)?}),
            "auto_constrain_from_datum" => {
                json!({"datum":ids.first().map_or("origin",String::as_str)})
            }
            "line3d" | "spline3d" | "spline3d.control_point" => json!({"points":xyz}),
            "point3d" => json!({"point":xyz[0]}),
            "arc3d" => json!({"start":xyz[0],"through":xyz[1],"end":xyz[2]}),
            "move3d" => self.xyz_args(id(0)?, [self.at[0], self.at[1], self.level]),
            "constraint.along_axis" => json!({"line":id(0)?,"axis":(["x","y","z"][self.axis])}),
            "constraint.on_plane" => json!({"point":id(0)?,"plane":(["xy","yz","xz"][self.axis])}),
            "blend_curve3d" | "blend_curve" => json!({"a":id(0)?,"b":id(1)?}),
            "spline.insert_point" => json!({"curve":id(0)?,"at":self.at}),
            "spline.remove_point" => json!({"curve":id(0)?,"point":id(1)?}),
            "spline.reverse" | "spline.reset_handles" | "offset.break" => json!({"curve":id(0)?}),
            "toggle_driven" | "toggle_diameter" => json!({"constraint":id(0)?}),
            "group.open" | "group.ungroup" => json!({"group":id(0)?}),
            "group.close" => json!({}),
            "line" | "spline.fit_point" | "spline.control_point" | "spline.control_point_5" => {
                json!({"points":q})
            }
            "line.midpoint" => json!({"mid":a,"end":b}),
            "point" => json!({"point":a}),
            "circle.center" => json!({"center":a,"radius":r}),
            "circle.two_point" | "rectangle.two_point" => json!({"p0":a,"p1":b}),
            "rectangle.rounded" => json!({"p0":a,"p1":b,"radius":m}),
            "rectangle.edge_center" => {
                json!({"anchor":a,"corner":b,"direction":[self.angle.to_radians().cos(),self.angle.to_radians().sin()]})
            }
            "rectangle.center" => json!({"center":a,"corner":b}),
            "rectangle.three_point" | "circle.three_point" => json!({"p0":a,"p1":b,"p2":c}),
            "ellipse" => json!({"center":a,"major":b,"minor":c}),
            "arc.center_point" => json!({"center":a,"start":b,"end":c}),
            "arc.three_point" => json!({"start":a,"end":b,"through":c}),
            "arc.tangent" => json!({"start":id(0)?,"end":a}),
            "circle.two_tangent" => json!({"curves":ids,"radius":m,"near":a}),
            "circle.three_tangent" => json!({"curves":ids,"near":a}),
            "conic" => json!({"start":a,"apex":b,"end":c,"rho":m}),
            "polygon.inscribed" | "polygon.circumscribed" => {
                json!({"center":a,"radius":r,"angle":ang,"sides":self.n})
            }
            "polygon.edge" => json!({"p0":a,"p1":b,"sides":self.n}),
            "slot.center_to_center" | "slot.overall" => json!({"p0":a,"p1":b,"width":m}),
            "slot.center_point" => json!({"center":a,"end":b,"width":m}),
            "slot.arc_center" => json!({"center":a,"start":b,"end":c,"width":m}),
            "slot.arc_three_point" => json!({"start":a,"end":b,"through":c,"width":m}),
            "text" => json!({"at":a,"text":self.text,"height":m,"angle":self.angle}),
            "fillet" | "chamfer.equal_distance" | "chamfer.two_distance" | "chamfer.distance_angle" => {
                let mut v = self.corner_args()?;
                v[if k == "fillet" { "radius" } else { "distance" }] = m;
                if k.ends_with("two_distance") {
                    v["distance2"] = w
                }
                if k.ends_with("angle") {
                    v["angle"] = json!(self.angle)
                }
                v
            }
            "trim" | "extend" | "break" => json!({"curve":id(0)?,"at":self.at}),
            "offset" => self.offset_args(m,w)?,
            "point.divide" => json!({"curves":ids,"segments":self.n}),
            "construction" | "centerline" | "infinite" | "group.make" => json!({"curves":ids}),
            "merge_lines" => json!({"curves":ids}),
            "constraint.polygon" => json!({"lines":ids}),
            "constraint.fix" | "delete" => json!({"entities":ids}),
            "constraint.horizontal_vertical" | "constraint.horizontal" | "constraint.vertical" => {
                match ids.as_slice() {
                    [line] if self.scene.lines.iter().any(|l| &l.id == line) => {
                        json!({"line":line})
                    }
                    [_, _]
                        if ids
                            .iter()
                            .all(|id| self.scene.points.iter().any(|p| &p.0 == id)) =>
                    {
                        json!({"points":ids})
                    }
                    _ => return Err("Выберите отрезок или две точки".into()),
                }
            }
            "constraint.symmetry" => {
                let mut v = json!({"a":id(0)?,"b":id(1)?,"line":id(2)?});
                if self.forms.alt {
                    v["mode"] = json!("lines");
                }
                v
            }
            "constraint.pierce" => self.form_args(k)?,
            _ if k.starts_with("constraint.") => json!({"a":id(0)?,"b":id(1)?}),
            "dimension" => {
                if self.axis_only() {
                    return Err("Выберите точку или кривую для размера от оси".into());
                }
                if ids.len()==2 && ids.iter().all(|id|axes::is_axis(id)) {
                    return Err("Обе оси неподвижны. Выберите ось и геометрию эскиза".into());
                }
                let mut v = json!({"entities":ids,"type":self.kind,"driven":self.driven});
                if !self.driven && !self.amount.trim().is_empty() {
                    v["value"] = m
                }
                v
            }
            "move" => {
                if self.picking_pivot {
                    return Err("Укажите центр поворота".into());
                }
                let center = self.move_center().ok_or("Выберите объекты для перемещения")?;
                json!({"entities":ids,"translate":[m,w],"angle":self.angle,"center":center,"copy":self.copy})
            }
            "scale" => json!({"entities":ids,"base":self.at,"factor":m}),
            "mirror" => self.mirror_args()?,
            "pattern.circular" => {
                json!({"entities":ids,"center":self.at,"angle":self.angle,"count":self.n})
            }
            "pattern.rectangular" => {
                json!({"entities":ids,"count":self.n,"count2":self.ny,"spacing":m,"spacing2":w})
            }
            "auto_constrain" | "loose_ends" | "loose_ends.tie" => json!({}),
            "@more" => serde_json::from_str(&self.raw)?,
            _ => self.form_args(k)?,
        };
        if matches!(k, "pattern.rectangular" | "pattern.circular") {
            for (name, t) in ["count", "count2"].into_iter().zip(&self.pattern_count) {
                if !t.is_empty() {
                    v[name] = json!(parameters::decimal(t))
                }
            }
            if !self.pattern_edit.is_empty() {
                v["pattern"] = json!(self.pattern_edit);
                if self.picks.is_empty() {
                    v.as_object_mut().unwrap().remove("entities");
                }
            }
        }
        self.size_args(k, &mut v)?;
        if k == "move" && v["translate"][0].as_f64() == Some(0.)
            && v["translate"][1].as_f64() == Some(0.)
            && v["angle"].as_f64().is_some_and(|a| a % 360. == 0.)
        {
            return Err("Задайте сдвиг или угол поворота".into());
        }
        if matches!(k, "pattern.circular" | "pattern.rectangular") {
            self.pattern_args(&mut v)?;
        }
        self.use_refs(k, &mut v);
        // A three-point arc accepts a positive sweep only. The dimension solver
        // treats it as counterclockwise, so pass the endpoints (including their
        // snap references) in that order to keep the chosen side of the chord.
        if k == "arc.three_point"
            && !self.expression("sweep").trim().is_empty()
            && (b[0] - a[0]) * (c[1] - a[1]) > (b[1] - a[1]) * (c[0] - a[0])
        {
            let start = v["start"].take();
            v["start"] = v["end"].take();
            v["end"] = start;
        }
        if self.guide
            && need > 0
            && !spatial(k)
            && k != "trim.path"
            && !k.starts_with("construction_line")
        {
            v["construction"] = json!(true)
        }
        Ok(v)
    }
    fn apply(&mut self, b: &mut Book) {
        if self.feedback.duplicate && self.tool.starts_with("constraint.") {
            return;
        }
        self.feedback.changed = false;
        let k = if self.tool == "@more" {
            self.command.clone()
        } else {
            self.tool.clone()
        };
        match self.args() {
            Ok(v) if k == "auto_project" => {
                let value = v["value"]
                    .as_bool()
                    .unwrap_or(!AUTO_FACE.load(std::sync::atomic::Ordering::Relaxed));
                AUTO_FACE.store(value, std::sync::atomic::Ordering::Relaxed);
                self.report = if value {
                    "Автопроекция включена"
                } else {
                    "Автопроекция отключена"
                }
                .into();
            }
            Ok(v) if forms::query(&k) => {
                if let Err(e) = self.query(b, &k, &v) {
                    self.report = e.to_string()
                }
            }
            Ok(v)
                if spatial(&k)
                    && !b
                        .ops
                        .iter()
                        .any(|(name, v)| name == "options" && v["sketch_3d"] == true) =>
            {
                if let Err(e) = self.run(
                    b,
                    vec![("options".into(), json!({"sketch_3d":true})), (k, v)],
                ) {
                    self.report = e.to_string()
                }
            }
            Ok(v) => {
                let (mut name, mut params) = self.drawing_op(&k, v);
                if k == "dimension" && self.axis_angle()
                    && let Some(at) = self.entry.axis_label_at
                {
                    params["text_at"] = json!(at);
                }
                if k == "constraint.coincident" && self.dimension_axis()
                    .is_some_and(|(_,id)| !axes::is_axis(id) && self.straight_axis(id)) {
                    name = "constraint.collinear".into();
                }
                self.one(b, &name, params);
                if (matches!(k.as_str(), "mirror" | "pattern.circular" | "pattern.rectangular")
                    || self.has_modify_dialog()) && self.feedback.changed {
                    self.choose("@select");
                }
            }
            Err(e) => self.report = e.to_string(),
        }
    }
    fn point(&mut self, b: &mut Book, p: Pt) {
        self.point_ref(b, p, None)
    }
    fn point_ref(&mut self, b: &mut Book, p: Pt, mut reference: Option<String>) {
        let p = match self.sized_point(p) {
            Ok(value) => value,
            Err(e) => {
                self.entry.error = e.to_string();
                return;
            }
        };
        let typed = self.stage_has_input();
        if typed {
            reference = None
        }
        self.continuation = false;
        let n = needed(&self.tool);
        if n == 0 {
            return;
        }
        if self.xy.len() >= n {
            self.xy.pop();
        }
        self.palette.refs.resize(self.xy.len(), None);
        self.palette.refs.push(reference);
        self.z_values.truncate(self.xy.len());
        self.z_values.push(self.level);
        self.xy.push(p);
        self.entry.raw = Some(p);
        if self.xy.len() < n {
            self.next_fields();
        } else {
            let next = self.tool == "line"
                && self.chain
                && !self.scene.points.iter().any(|q| dist(q.1, p) < 1e-6);
            self.apply(b);
            if !self.xy.is_empty() {
                self.xy.pop();
                self.z_values.pop();
                self.palette.refs.pop();
                self.entry.error = diagnostics::message(&self.report);
                return;
            }
            if next && self.xy.is_empty() {
                let end = self
                    .scene
                    .lines
                    .last()
                    .and_then(|l| l.path.last())
                    .copied()
                    .unwrap_or(p);
                let id = self
                    .scene
                    .points
                    .iter()
                    .find(|q| dist(q.1, end) < 1e-7)
                    .map(|q| q.0.clone());
                self.palette.refs.push(id);
                self.continuation = true;
                self.entry.raw = Some(end);
                self.xy.push(end)
            }
        }
    }
    fn toggle(&mut self, id: String) {
        if self.pick_transform_reference(&id) {
            return;
        }
        if self.tool != "@select" && axes::is_axis(&id) && axes::accepts_axis(&self.tool) {
            self.picks.retain(|p| !axes::is_axis(p) || p == &id);
        }
        if self.tool == "move" && !self.mirror_object(&id) { return; }
        if self.is_profile_edit() && !self.prepare_edit_pick(&id) { return; }
        if self.is_pattern() {
            if let Some(i) = self.pattern.picking_direction {
                self.pick_direction(i, &id);
                return;
            }
            if self.pattern.picking_center {
                self.pick_center(Some(&id), self.at);
                return;
            }
            if !self.mirror_object(&id) { return; }
        }
        if self.tool == "mirror" {
            if self.mirror.picking_axis {
                self.pick_axis(&id);
                return;
            }
            if self.mirror.axis.as_ref() == Some(&id) || !self.mirror_object(&id) {
                return;
            }
        }
        if self.tool == "dimension" {
            self.entry.dimension_value = None;
            self.entry.axis_label_at = None;
            self.entry.dimension_tips.clear();
        }
        // A highlighted existing constraint is feedback, never a point for the next command.
        if self.feedback.duplicate {
            self.picks.clear();
            self.feedback = Default::default();
        }
        self.palette.pending = true;
        self.report.clear();
        if let Some(i) = self.picks.iter().position(|x| x == &id) {
            self.picks.remove(i);
        } else {
            // A line is a complete H/V operand. It replaces a partial point pair.
            if matches!(
                self.tool.as_str(),
                "constraint.horizontal_vertical" | "constraint.horizontal" | "constraint.vertical"
            ) && (self.scene.lines.iter().any(|l| l.id == id)
                || self.scene.lines.iter().any(|l| self.picks.contains(&l.id)))
            {
                self.picks.clear();
            }
            self.picks.push(id)
        }
    }
}
impl Studio2 {
    fn project(&mut self, doc: &Document, plane: usize, face: Option<&FaceDraft>) -> Result<()> {
        self.reset_projection_preview();
        if let Some(fd) = face {
            self.projections = projection::face_paths(&fd.support);
        } else if self.tool == "@project" {
            // The fallback panel must use the same rim and link indices as
            // the interactive picker. Hidden-line paths below are for old files.
            let frame = Profile { plane, ..Default::default() }.sketch_frame();
            self.projections = projection::linked_paths(doc, self.source, &frame, None)?;
        } else {
            let body = doc
                .parts
                .get(self.source)
                .ok_or("Для проекции создайте тело")?
                .body()?;
            if self.tool == "@intersect" {
                self.projections = solidarcad_step::slice_edges(body, plane, self.level)?
            } else {
                let mut v = solidarcad_step::views(&[body])?.swap_remove([1, 0, 2][plane]);
                for (_, mut path) in v.paths.drain(..) {
                    if plane == 2 {
                        for p in &mut path {
                            p[0] = -p[0]
                        }
                    }
                    if path.len() > 1 && !self.projections.contains(&path) {
                        self.projections.push(path)
                    }
                }
            }
        }
        self.source_id = doc.parts.get(self.source).map_or(0, |p| p.spec.model_id);
        self.projected_from = face.is_none().then_some(self.source);
        self.report = format!("Рёбер {} · выберите ребро на поле", self.projections.len());
        Ok(())
    }
    fn project_op(p: &[Pt], guide: bool) -> Op {
        projection::primitive(p, guide)
            .unwrap_or_else(|| ("line".into(), json!({"points":p,"construction":guide})))
    }
    fn fit(&self, z: &mut f32, pan: &mut Vec2, face: Option<&FaceDraft>) {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in self
            .scene
            .lines
            .iter()
            .flat_map(|x| &x.path)
            .chain(self.scene.points.iter().map(|x| &x.1))
            .chain(self.projections.iter().flatten())
            .chain(
                face.into_iter()
                    .flat_map(|f| f.support.patches.iter().flatten()),
            )
        {
            for j in 0..2 {
                lo[j] = lo[j].min(p[j]);
                hi[j] = hi[j].max(p[j]);
            }
        }
        // A manually positioned diameter can be far outside the outline.
        // Include visible label anchors and reserve their screen-space width.
        let mut margin = 140_f32;
        if self.show_dims
            && !self.scene.view.hide_dimensions
            && let Some(s) = &self.session
            && let Some(id) = s.active_sketch
            && let Some(ss) = s.model.state().sketch(id)
        {
            for c in &ss.sketch.constraints {
                if let Some(offset) = c.text
                    && let Some(frame) = sketch::dim_frame_at(&ss.sketch, &c.kind, c.text)
                    && let Some(text) = display::dim_label(c, self.dim_precision, self.dim_stack)
                {
                    // c.text is relative to the measured feature, even for
                    // diameters. Use the same transform as the dimension painter.
                    let at =
                        sketch::dim_layout(&frame, Some(offset), 1., cad_values::Vec2::ZERO).text;
                    if !at.x.is_finite() || !at.y.is_finite() {
                        continue;
                    }
                    lo[0] = lo[0].min(at.x);
                    hi[0] = hi[0].max(at.x);
                    lo[1] = lo[1].min(at.y);
                    hi[1] = hi[1].max(at.y);
                    let width = text
                        .lines()
                        .map(|line| line.chars().count())
                        .max()
                        .unwrap_or(0);
                    margin = margin.max(8. * width as f32 + 28.);
                }
            }
        }
        if lo[0].is_finite() {
            let sx = (self.view_size.x - margin).max(40.) / (hi[0] - lo[0]).max(1.) as f32;
            let sy = (self.view_size.y - 140.).max(40.) / (hi[1] - lo[1]).max(1.) as f32;
            *z = sx.min(sy).clamp(0.001, 100.);
            *pan = vec2(-(hi[0] + lo[0]) as f32, (hi[1] + lo[1]) as f32) * (*z * 0.5)
        }
    }
    pub(super) fn begin_selection(&mut self) {
        self.choose("@select");
    }
    pub(super) fn active_key(&self) -> &str {
        &self.tool
    }
    fn ribbon(&mut self, ui: &mut Ui) {
        self.orbit(ui);
        ui.horizontal(|ui| {
            let groups: &[(&str, &[(&str, &str, &str)])] = &[
                (
                    "СОЗДАНИЕ",
                    &[
                        ("@select", "MousePointer2", "Выбор"),
                        ("line", "Seg", "Отрезок"),
                        ("rectangle.two_point", "Rect", "Прямоугольник"),
                        ("circle.center", "Circ", "Окружность"),
                        ("arc.center_point", "Arc", "Дуга"),
                        ("slot.center_to_center", "Slot", "Паз"),
                        ("spline.fit_point", "Spline", "Сплайн"),
                    ],
                ),
                (
                    "ПРАВКА",
                    &[
                        ("trim", "Chop", "Обрезать"),
                        ("fillet", "Fil", "Скруглить"),
                        ("mirror", "Mir", "Зеркало"),
                        ("offset", "Offset", "Отступ"),
                    ],
                ),
                (
                    "ЗАВИСИМОСТИ",
                    &[
                        ("constraint.coincident", "Coin", "Совпадение"),
                        ("constraint.horizontal", "Horiz", "Горизонт."),
                        ("constraint.vertical", "Vert", "Вертикаль"),
                        ("constraint.parallel", "Para", "Параллель."),
                        ("constraint.tangent", "Tang", "Касание"),
                        ("constraint.equal", "Equal", "Равенство"),
                    ],
                ),
                (
                    "ПРОФИЛЬ",
                    &[
                        ("dimension", "Dim", "Размер"),
                        ("@region", "Layers", "Область"),
                    ],
                ),
            ];
            for &(caption, tools) in groups {
                bank(ui, caption, |ui| {
                    for &(id, glyph, t) in tools {
                        let width = ui.ctx().screen_rect().width();
                        if width < 1350.
                            && matches!(id, "slot.center_to_center" | "mirror" | "@region")
                            || width < 1100.
                                && matches!(
                                    id,
                                    "spline.fit_point" | "constraint.equal" | "constraint.tangent"
                                )
                        {
                            continue;
                        }
                        if workspace::sketch_tool(ui, id, glyph, t, self.tool == id).clicked() {
                            self.request_tool(id);
                            if id == "@select" {
                                self.picks.clear()
                            }
                            self.tab = GROUPS
                                .iter()
                                .position(|g| g.1.iter().any(|e| e.0 == id))
                                .unwrap_or(0);
                        }
                    }
                });
            }
        });
    }
    fn list(&mut self, ui: &mut Ui, b: &mut Book) {
        heading(ui, "ГЕОМЕТРИЯ");
        if !b.links.is_empty() {
            ui.label(format!("Связанных рёбер  {}", b.links.len()));
            self.links_ui(ui, b);
        }
        ui.label(format!(
            "Кривые  {} · Точки  {}",
            self.scene.lines.len(),
            self.scene.points.len()
        ));
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.ids, "Коды");
            ui.checkbox(&mut self.show, "Связи");
            ui.checkbox(&mut self.show_dims, "Размеры");
        });
        let mut target = None;
        for id in &self.scene.groups {
            if ui
                .selectable_label(self.picks.contains(id), format!("Группа {id}"))
                .clicked()
            {
                target = Some(id.clone())
            }
        }
        ui.collapsing("Кривые и точки", |ui| {
            for (id, kind) in self
                .scene
                .lines
                .iter()
                .map(|x| (&x.id, x.kind_name()))
                .chain(
                    self.scene
                        .points
                        .iter()
                        .map(|x| (&x.0, if x.2 { "фикс." } else { "точка" })),
                )
            {
                if ui
                    .selectable_label(self.picks.contains(id), format!("{id}  ·  {kind}"))
                    .clicked()
                {
                    target = Some(id.clone())
                }
            }
        });
        if let Some(t) = target {
            self.toggle(t)
        }
        ui.separator();
        heading(ui, "ЗАВИСИМОСТИ");
        ui.label(&self.scene.status);
        if !self.scene.open_ends.is_empty() {
            ui.label(format!(
                "Разомкнутых концов · {}",
                self.scene.open_ends.len()
            ));
        }
        ui.small("Тёмные — определены · синие — свободны · фиолетовые — проекции");
        if self.tool == "@select" {
            ui.collapsing("Фильтры выбора",|ui|{
                for (i,t) in ["Точки","Кривые","Размеры","Ограничения"].iter().enumerate(){ui.checkbox(&mut self.filters[i],*t);}
                if ui.button("Выбирать области").clicked(){self.choose("@region");}
                ui.small("Tab — другой объект. Рамка вправо — внутри, влево — пересечение. Shift добавляет, Ctrl исключает.");
            });
        }
        let mut del = None;
        ui.collapsing(
            format!("Ограничения · {}", self.scene.rules.len()),
            |ui| {
                for (id, title, _) in &self.scene.rules {
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("×").clicked() {
                            del = Some(id.clone())
                        }
                        let response = ui.selectable_label(
                            self.picks.contains(id),
                            format!(
                                "{id}  {}{}",
                                relation(title),
                                if self.scene.redundant.contains(id) {
                                    " · избыток"
                                } else {
                                    ""
                                }
                            ),
                        );
                        if response.double_clicked() {
                            self.feedback.focus = Some(id.clone());
                            self.picks = vec![id.clone()];
                        } else if response.clicked() {
                            if let Some(i) = self.picks.iter().position(|v| v == id) {
                                self.picks.remove(i);
                            } else {
                                self.picks.push(id.clone())
                            }
                        }
                    });
                }
            },
        );
        if let Some(id) = del {
            self.one(b, "delete", json!({"entities":[id]}))
        }
        ui.separator();
        self.sketch_parameters(ui, b);
        self.history_ui(ui, b);
    }
    fn sketch_parameters(&mut self, ui:&mut Ui, b:&mut Book){
        heading(ui, "ПАРАМЕТРЫ");
        for (n, e) in &self.scene.params {
            if ui.link(format!("{n} = {e}")).clicked() {
                self.name = n.clone();
                self.expression = e.clone()
            }
        }
        ui.label("Имя");
        ui.text_edit_singleline(&mut self.name);
        ui.label("Значение / формула");
        ui.text_edit_singleline(&mut self.expression);
        let existing = self.scene.params.iter().any(|x| x.0 == self.name);
        if ui
            .button(if existing {
                "Изменить"
            } else {
                "+ Параметр"
            })
            .clicked()
        {
            self.one(
                b,
                if existing {
                    "parameters.change"
                } else {
                    "parameters.add"
                },
                json!({"name":self.name,"expression":parameters::decimal(&self.expression)}),
            )
        }
        if existing {
            ui.horizontal(|ui| {
                if ui.button("Переименовать в").clicked() {
                    self.one(
                        b,
                        "parameters.rename",
                        json!({"name":self.name,"new_name":self.new_name.trim()}),
                    )
                }
                ui.text_edit_singleline(&mut self.new_name);
            });
            if ui.small_button("Удалить параметр").clicked() {
                self.one(b, "parameters.delete", json!({"name":self.name}))
            }
        }
        if ui.small_button("Изменить несколько значений").clicked() {
            self.batch_values = Some(
                self.scene
                    .params
                    .iter()
                    .filter(|(n, _)| !b.variables.iter().any(|p| &p.name == n))
                    .cloned()
                    .collect(),
            );
        }
        if let Some(rows) = &mut self.batch_values {
            for (n, v) in rows.iter_mut() {
                ui.label(n.as_str());
                ui.text_edit_singleline(v);
            }
            if ui.button("Применить вместе").clicked() {
                let mut changes = json!({});
                for (name, t) in rows.iter() {
                    if !self.scene.params.contains(&(name.clone(), t.clone())) {
                        changes[name] = json!(parameters::decimal(t));
                    }
                }
                if changes != json!({}) {
                    match self.run(
                        b,
                        vec![("parameters.change".into(), json!({"changes":changes}))],
                    ) {
                        Ok(()) => self.batch_values = None,
                        Err(e) => self.report = e.to_string(),
                    }
                }
            }
            if ui.button("Закрыть").clicked() {
                self.batch_values = None
            }
        }
    }
    fn inspector(
        &mut self,
        ui: &mut Ui,
        b: &mut Book,
        input: &mut Pt,
        doc: &Document,
        plane: usize,
        face: Option<&FaceDraft>,
        mount: Option<extrusion::Frame>,
        z: &mut f32,
        pan: &mut Vec2,
    ) {
        let k = self.tool.clone();
        let key = k.as_str();
        let need = needed(key);
        workbench::inspector_title(ui, self, key);
        if self.tool != key {
            return;
        }
        if key == "mirror" || self.is_pattern() {
            let labels = if face.is_some() || mount.is_some() {
                ("U", "V")
            } else {
                [("X", "Y"), ("X", "Z"), ("Y", "Z")][plane]
            };
            if key == "mirror" {
                self.mirror_panel(ui, b, labels);
            } else {
                self.pattern_panel(ui, b, labels);
            }
            return;
        }
        if key == "@measure" {
            ui.label("Укажите две точки либо выберите ось и точку или отрезок.");
            if let Some(reading) = self.measurement_at() {
                ui.strong(reading.label());
                if let measure::Reading::Length(a,b) = reading {
                    let [u,v] = self.sketch_axis_labels;
                    ui.label(format!("Δ{u} {:.3}   Δ{v} {:.3}", b[0]-a[0], b[1]-a[1]));
                }
                if self.measurement.len()==2 && ui.button("Измерить ещё").clicked() {
                    self.measurement.clear();
                    self.measure_refs=Default::default();
                }
            }
            return;
        }
        if let Some(msg) = b.selection_warning(&self.scene.profiles) {
            ui.colored_label(ui.colors().warning, msg);
            if key != "@region" && ui.button("Выбрать область").clicked() {
                self.choose("@region");
                return;
            }
        }
        if key == "@region" {
            self.regions_ui(ui, b);
            return;
        }
        if self.feedback.duplicate {
            ui.colored_label(
                ui.colors().warning,
                diagnostics::message(&self.report),
            );
        }
        if !matches!(key, "@files" | "@project" | "@intersect") {
            self.settings(ui, b, key);
            self.diagnostics_ui(ui, b);
        }
        if key == "@select"
            && self.picks.len() == 1
            && self
                .scene
                .points
                .iter()
                .any(|(id, _, _)| id == &self.picks[0])
            && !self.scene.xyz.contains_key(&self.picks[0])
        {
            if ui.button("Проверить подвижность точки").clicked() {
                let id = self.picks[0].clone();
                match self.probe_point(&id) {
                    Ok(dirs) => {
                        self.report = if dirs.is_empty() {
                            "Точка неподвижна".into()
                        } else {
                            "Стрелки показывают возможные малые смещения".into()
                        };
                        self.motion = Some((id, dirs));
                    }
                    Err(e) => self.report = e.to_string(),
                }
            }
        }
        if key != "@more" && !self.feedback.duplicate && !self.report.is_empty() {
            ScrollArea::vertical()
                .id_salt("report")
                .max_height(160.)
                .show(ui, |ui| {
                    ui.colored_label(
                        ui.colors().warning,
                        diagnostics::message(&self.report),
                    );
                });
        }
        if key == "@project" && self.projection_picker.is_some() {
            self.projection_panel(ui, b);
            return;
        }
        if matches!(key, "@project" | "@intersect") {
            ui.label("Щёлкните по ребру или нажмите Enter, чтобы добавить все показанные рёбра.");
            workbench::line_types(ui,self,b,34.);
            if key == "@intersect" {
                if face.is_some() {
                    ui.label("Пересечение доступно на координатной плоскости");
                    return;
                }
                if ui
                    .add(
                        DragValue::new(&mut self.level)
                            .prefix("По нормали  ")
                            .suffix(" мм")
                            .speed(0.1),
                    )
                    .changed()
                {
                    self.reset_fields();
                    self.reset_projection_preview();
                }
            }
            if face.is_none() {
                ui.horizontal(|ui| {
                    ui.label("Тело");
                    let mut i = self.source + 1;
                    ui.add(DragValue::new(&mut i).range(1..=doc.parts.len().max(1)));
                    if self.source != i - 1 {
                        self.reset_projection_preview();
                    }
                    self.source = i - 1;
                });
            }
            if face.is_none() {
                ui.checkbox(&mut self.associative, if key == "@project" {
                    projection::LINK_LABEL
                } else { "Следовать за телом" });
            }
            if ui.button("Показать рёбра").clicked() {
                if let Err(e) = self.project(doc, plane, face) {
                    self.report = e.to_string()
                } else {
                    self.fit(z, pan, face)
                }
            }
            if !self.projections.is_empty() && ui.button("Проецировать все").clicked()
            {
                self.insert_projection(b, (0..self.projections.len()).collect());
                if self.report.is_empty() {
                    self.projections.clear()
                }
            }
        }
        if key == "@files" {
            let previous_options = self.exchange.clone();
            if ui
                .add(TextEdit::singleline(&mut self.filename).id_salt("sketch_file_path"))
                .on_hover_text("Путь к файлу SVG, DXF или DAT")
                .changed()
            {
                self.report.clear();
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Проверить файл").clicked() {
                    self.report = self.inspect_file().unwrap_or_else(|e| e.to_string());
                }
                if ui
                    .button("Вставить")
                    .on_hover_text("Вставить SVG / DXF / DAT")
                    .clicked()
                {
                    self.report = match self.import(b) {
                        Ok(()) => "Добавлено".into(),
                        Err(e) => e.to_string(),
                    };
                }
            });
            self.exchange.choose_mode(ui);
            if ui.button("Записать SVG / DXF").clicked() {
                self.report = match self.export() {
                    Ok(()) => "Записано".into(),
                    Err(e) => e.to_string(),
                };
            }
            if let Some(s) = self.session.as_ref()
                && let Some(sk) = s.active_sketch.and_then(|id| s.doc.sketch(id).ok())
                && let Some((lo, hi)) = sk.bounds()
            {
                ui.small(format!(
                    "Габариты эскиза {:.4} × {:.4} мм",
                    hi.x - lo.x,
                    hi.y - lo.y
                ));
            }
            let wires = self.scene.xyz.len();
            let compose = match self.exchange.mode {
                1 => match b.resolve(&self.scene.profiles) {
                    Ok(ids) => format!(
                        "Областей {} · отверстий {}",
                        ids.len(),
                        ids.iter()
                            .map(|&i| self.scene.profiles[i].region.holes.len())
                            .sum::<usize>()
                    ),
                    Err(e) => e.to_string(),
                },
                3 => format!("Пространственных точек {wires}"),
                2 => format!(
                    "Видимых кривых {} · размеров {}",
                    self.scene.lines.len(),
                    self.scene.dimension_ids.len()
                ),
                _ => format!(
                    "Основных плоских кривых {}",
                    self.session
                        .as_ref()
                        .and_then(|s| s.doc.sketch(s.active_sketch?).ok())
                        .map_or(0, |sk| sk
                            .curves
                            .iter()
                            .filter(|c| !c.construction && !c.centerline && !c.infinite)
                            .count())
                ),
            };
            ui.label(compose);
            if wires > 0 {
                if self.exchange.mode == 3 {
                    ui.label("Только видимые кривые XYZ · проекция ломаной");
                    ui.horizontal(|ui| {
                        for (i, p) in ["XY", "XZ", "YZ"].iter().enumerate() {
                            ui.selectable_value(&mut self.exchange.plane, i, *p);
                        }
                    });
                } else {
                    ui.label(format!("Точек XYZ вне плоского экспорта · {wires}"));
                }
            }
            self.exchange.controls(ui);
            if self.exchange != previous_options {
                self.report.clear();
            }
            ui.small("Вставка и проверка до 2 МБ. Анализ габаритов без вставки до 8 МБ. Размеры и формулы сохраняются в проекте.");
            return;
        }
        if spatial(key) {
            ui.label("Рабочая плоскость XYZ · Tab меняет глубину");
            ui.horizontal(|ui| {
                for (i, p) in PLANES.iter().enumerate() {
                    ui.selectable_value(&mut self.workplane, i, *p);
                }
            });
            ui.add(
                DragValue::new(&mut self.level)
                    .prefix(["Z  ", "Y  ", "X  "][self.workplane])
                    .suffix(" мм")
                    .speed(0.1),
            );
        }
        if matches!(key, "constraint.along_axis" | "constraint.on_plane") {
            let axes = if key == "constraint.along_axis" {
                ["X", "Y", "Z"]
            } else {
                ["XY", "YZ", "XZ"]
            };
            ui.horizontal(|ui| {
                for (i, name) in axes.iter().enumerate() {
                    ui.selectable_value(&mut self.axis, i, *name);
                }
            });
        }
        if matches!(key, "@more" | "repair_link") || forms::external(key) {
            ui.collapsing("Опорная геометрия", |ui| {
                let frame = mount.or_else(|| {
                    (plane != 0).then(|| {
                        Profile {
                            plane,
                            ..Default::default()
                        }
                        .sketch_frame()
                    })
                });
                if face.is_none() {
                    ui.label(format!(
                        "Тело Base · {}",
                        if mount.is_some() {
                            "плоскость эскиза"
                        } else {
                            PLANES[plane]
                        }
                    ));
                    if let Some(reference) = &mut b.reference {
                        if reference.source.is_some()
                            && ui.button("Сохранить независимую копию").clicked()
                        {
                            reference.source = None
                        }
                    }
                    for (i, p) in doc.parts.iter().enumerate() {
                        if ui
                            .small_button(format!("Подключить тело {}", i + 1))
                            .clicked()
                        {
                            let mut next = b.clone();
                            next.reference_mount = frame;
                            let step = match p.step() {
                                Ok(text) => text.clone().into(),
                                Err(e) => {
                                    self.report = e.to_string();
                                    continue;
                                }
                            };
                            next.reference = Some(Reference {
                                source_id: p.spec.model_id,
                                source: Some(i),
                                step,
                            });
                            match self.refresh(&next) {
                                Ok(()) => {
                                    *b = next;
                                    self.report = "Опорное тело Base".into()
                                }
                                Err(e) => self.report = e.to_string(),
                            }
                        }
                    }
                }
                self.sources_ui(ui, doc, b, frame);
            });
        }
        self.form_ui(ui, key);
        if key == "@more" {
            ComboBox::from_id_salt("cmd")
                .selected_text(&self.command)
                .show_ui(ui, |ui| {
                    for spec in solidcraft_engine::cmd::command_specs() {
                        if let Some(id) = spec.id.strip_prefix("sketch.")
                            && allowed(id) && !legacy_modify(id)
                        {
                            ui.selectable_value(&mut self.command, id.to_owned(), id);
                        }
                    }
                });
            if let Some(spec) =
                solidcraft_engine::cmd::find_command(&format!("sketch.{}", self.command))
            {
                ui.collapsing("Справка", |ui| {
                    ui.label(spec.params);
                });
            }
        }
        if key == "@more" {
            self.command_arguments(ui, b);
            self.regions_ui(ui, b);
            return;
        }
        if key == "text" {
            ui.text_edit_singleline(&mut self.text);
        }
        if key == "toggle_diameter" {
            ui.small("Геометрия сохранится. Формула радиуса удваивается для диаметра, формула диаметра делится на два для радиуса. Используемый другими выражениями параметр изменить нельзя.");
        }
        if key == "dimension" {
            ui.horizontal(|ui| {
                ui.add(
                    DragValue::new(&mut self.dim_precision)
                        .range(0..=6)
                        .prefix("Знаков "),
                );
                ui.checkbox(&mut self.dim_stack, "Допуск в две строки");
            });
            ComboBox::from_id_salt("dimtype")
                .selected_text(&self.kind)
                .show_ui(ui, |ui| {
                    for (id, name) in [
                        ("auto", "Авто"),
                        ("distance", "Расстояние"),
                        ("distance_x", "По U"),
                        ("distance_y", "По V"),
                        ("distance_z", "По Z в 3D"),
                        ("length", "Длина"),
                        ("angle", "Угол"),
                        ("radius", "Радиус"),
                        ("diameter", "Диаметр"),
                        ("major", "Большая полуось"),
                        ("minor", "Малая полуось"),
                        ("arc_length", "Длина дуги"),
                        ("sweep", "Угол разворота дуги"),
                    ] {
                        if matches!(id, "arc_length" | "sweep")
                            && !self.picks.is_empty()
                            && !self.selected_arc()
                        {
                            continue;
                        }
                        ui.selectable_value(&mut self.kind, id.into(), name);
                    }
                });
            ui.checkbox(&mut self.driven, "Новый размер справочный");
            ui.label("Выберите геометрию и ось для размера от неё. Щёлкните в месте надписи или нажмите Enter.");
        }
        let field = match key {
            "dimension" if !self.driven => "Значение / выражение",
            "rectangle.rounded" | "circle.two_tangent" => "Радиус",
            "dimension_tolerance" => "Верхний допуск +",
            "conic" => "Параметр ρ",
            "text" => "Высота",
            "scale" | "scale_ink" => "Коэффициент",
            "brush_3d" | "edit_ink" => "Диаметр кисти",
            "move" => "ΔU",
            _ => "",
        };
        if !field.is_empty() {
            ui.label(field);
            ui.add(
                TextEdit::singleline(&mut self.amount)
                    .hint_text(if key == "dimension" {
                        "По геометрии"
                    } else {
                        ""
                    })
                    .background_color(ui.colors().pair(Color32::from_rgb(235, 242, 250), ui.colors().wash)),
            );
        }
        if matches!(
            key,
            "dimension_tolerance" | "move"
        ) {
            ui.label(match key {
                "move" => "ΔV",
                "dimension_tolerance" => "Нижний допуск −",
                _ => "Второе расстояние",
            });
            ui.text_edit_singleline(&mut self.second);
        }
        if key.starts_with("polygon.") || key == "point.divide" {
            let min = if key.starts_with("polygon.") { 3 } else { 2 };
            ui.add(
                DragValue::new(&mut self.n)
                    .prefix("Число  ")
                    .range(min..=500),
            );
        }
        if matches!(
            key,
            "move"
                | "rectangle.edge_center"
                | "text"
        ) {
            ui.add(DragValue::new(&mut self.angle).prefix("Угол  ").suffix("°"));
        }
        if matches!(key, "brush_3d" | "edit_ink") {
            ui.color_edit_button_srgb(&mut self.ink_color);
        }
        if matches!(key, "paste_ink" | "move_ink") {
            ui.label("Вектор переноса");
            coords(ui, &mut self.at, ["ΔX", "ΔY"]);
            ui.add(DragValue::new(&mut self.level).prefix("ΔZ  "));
        }
        if key.starts_with("construction_line.") {
            let mode = &key[18..];
            if mode == "angle" {
                ui.add(DragValue::new(&mut self.angle).prefix("Угол  ").suffix("°"));
            }
            if matches!(mode, "horizontal" | "vertical" | "parallel") {
                ui.add(TextEdit::singleline(&mut self.guide_distance).hint_text("Отступ по точке"));
            }
            if matches!(
                mode,
                "horizontal" | "vertical" | "parallel" | "perpendicular" | "angle"
            ) {
                ui.add(
                    TextEdit::singleline(&mut self.guide_length).hint_text("Длина · бесконечная"),
                );
            }
            if !matches!(mode, "horizontal" | "vertical" | "angle") {
                ui.add(
                    DragValue::new(&mut self.solution)
                        .range(0..=3)
                        .prefix("Решение  "),
                );
            }
        }
        if key == "move" {
            ui.checkbox(&mut self.copy, "Копировать");
        }
        if key == "line" {
            ui.checkbox(&mut self.chain, "Цепочка");
        }
        if !roles(key).is_empty() {
            ui.collapsing("Управляющие размеры", |ui| {
                for (&role, txt) in roles(key).iter().zip(&mut self.dims) {
                    ui.push_id(role, |ui| {
                        ui.label(match role {
                            "length" => "Длина",
                            "angle" => "Угол",
                            "radius" => "Радиус",
                            "diameter" => "Диаметр",
                            "sweep" => "Угол дуги",
                            "width" => "Ширина",
                            "height" => "Высота",
                            "major_radius" => "Большой радиус",
                            _ => "Малый радиус",
                        });
                        ui.add(TextEdit::singleline(txt).hint_text("По мыши или формула"));
                    });
                }
                if key != "arc.three_point" {
                    ui.checkbox(&mut self.auto_dim, "Размеры по построению");
                    ui.checkbox(&mut self.locate, "Привязать к началу");
                }
            });
        }
        if need > 0 {
            if self.reference_count() > 0 {
                ui.label(format!(
                    "Выбрано опор  {} / {}   {}",
                    self.picks.len(),
                    self.reference_count(),
                    self.picks.join(" · ")
                ));
                if !self.picks.is_empty() && ui.small_button("Выбрать опоры заново").clicked()
                {
                    self.picks.clear();
                    self.reset_fields();
                }
            }
            ui.label(workbench::method_hint(key).unwrap_or(match key {
                "ellipse" => "Центр · большая ось · точка",
                _ if self.waiting_for_reference() => "Выберите опорные кривые на холсте",
                "conic" => "Начало · вершина · конец",
                _ => "ЛКМ или точные координаты",
            }));
            ui.label(format!("Указано точек  {}", self.xy.len()));
            if !self.xy.is_empty() {
                ui.checkbox(&mut self.polar, "Длина и угол");
            }
            if self.polar && !self.xy.is_empty() {
                ui.add(DragValue::new(&mut self.span).suffix(" мм").speed(0.1));
                ui.add(DragValue::new(&mut self.direction).suffix("°"));
                let (s, c) = self.direction.to_radians().sin_cos();
                let a = self.xy[self.xy.len() - 1];
                *input = [a[0] + self.span * c, a[1] + self.span * s];
            } else {
                coords(
                    ui,
                    input,
                    if spatial(key) {
                        [["X", "Y"], ["X", "Z"], ["Y", "Z"]][self.workplane]
                    } else {
                        ["U", "V"]
                    },
                );
            }
            if ui.button("Добавить точку").clicked() {
                if spatial(key) {
                    let [u, v] = *input;
                    self.point_xyz(
                        b,
                        [[u, v, self.level], [u, self.level, v], [self.level, u, v]]
                            [self.workplane],
                    )
                } else {
                    self.point(b, *input)
                }
            }
            if !self.xy.is_empty() {
                if ui.small_button("Назад").clicked() {
                    self.step_back()
                }
                if ui.small_button("Отбросить незавершённое").clicked() {
                    self.choose("@select")
                }
            }
        } else {
            if key == "constraint.symmetry" {
                ui.label("Последней выберите ось");
                ui.checkbox(&mut self.forms.alt, "Симметрия прямых без привязки концов");
            }
            if matches!(key, "trim" | "extend" | "break") {
                ui.label("Укажите участок кривой");
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Выбор");
                for name in ["origin", "x", "y", "xy", "xz", "yz"] {
                    if axes::is_axis(name) && (!axes::accepts_axis(key) || self.sketch_axes_hidden) {
                        continue;
                    }
                    if matches!(name, "xy" | "yz" | "xz")
                        && (self.scene.xyz.is_empty()
                            || !matches!(
                                key,
                                "dimension"
                                    | "constraint.parallel"
                                    | "constraint.perpendicular"
                                    | "constraint.tangent"
                            ))
                    {
                        continue;
                    }
                    let caption = if axes::is_axis(name) {self.axis_label(name)} else {name};
                    if ui
                        .selectable_label(self.picks.iter().any(|s| s == name), caption)
                        .clicked()
                    {
                        self.toggle(name.into())
                    }
                }
            });
            ui.label(self.picks.join(" · "));
            if ui.small_button("Снять выбор").clicked() {
                self.picks.clear()
            }
            if matches!(
                key,
                "paste" | "move3d" | "spline.insert_point" | "move" | "scale"
            ) {
                ui.label("Центр");
                coords(ui, &mut self.at, ["U", "V"])
            }
        }
        if (need == 0 || need == usize::MAX || self.xy.len() == need)
            && !matches!(key, "@select" | "@region" | "@project" | "@intersect")
            && ui.button("Применить (Enter)").clicked()
        {
            self.apply(b)
        }
        self.regions_ui(ui, b);
    }
    fn regions_ui(&mut self, ui: &mut Ui, b: &mut Book) {
        ui.separator();
        heading(ui, "ОБЛАСТИ");
        if self.scene.areas.is_empty() {
            ui.label("Нет замкнутого контура");
        }
        let selected = b.resolve(&self.scene.profiles).unwrap_or_default();
        if !self.scene.areas.is_empty() {
            ui.small("Ctrl + щелчок — добавить или исключить область");
        }
        for (i, area) in self.scene.areas.iter().enumerate() {
            let holes = self.scene.profiles[i].hole_curves.len();
            if ui
                .selectable_label(
                    selected.contains(&i),
                    format!("{} · {:.3} мм² · отверстий {holes}", i + 1, area),
                )
                .clicked()
            {
                if ui.input(|k| k.modifiers.command) {
                    b.toggle_region(&self.scene, i)
                } else {
                    b.select_region(&self.scene, i)
                }
                self.report.clear()
            }
        }
    }
}
fn nearest(path: &[Pt], p: Pt) -> f64 {
    path.windows(2)
        .map(|w| {
            let a = w[0];
            let [x, y] = [w[1][0] - a[0], w[1][1] - a[1]];
            let t = (((p[0] - a[0]) * x + (p[1] - a[1]) * y) / (x * x + y * y).max(1e-20))
                .clamp(0., 1.);
            dist(p, [a[0] + x * t, a[1] + y * t])
        })
        .fold(f64::INFINITY, f64::min)
}
impl Studio2 {
    pub(super) fn canvas(
        &mut self,
        ui: &mut Ui,
        paint: &Painter,
        res: &Response,
        b: &mut Book,
        o: Pos2,
        z: f32,
        grid: f64,
        snap: bool,
    ) {
        #[cfg(test)]
        {
            self.canvas_origin = o;
        }
        let screen = |p: Pt| o + vec2(p[0] as f32, -p[1] as f32) * z;
        let local = |v: Pos2| [(v.x - o.x) as f64 / z as f64, (o.y - v.y) as f64 / z as f64];
        let bounds = res.rect.intersect(paint.clip_rect()).shrink(2.);
        let settings = self.modify_dialog(ui.ctx(), b, bounds);
        // Defer placement until this frame's dimension bounds are known.
        let mut id_labels = Vec::new();
        let mut snap_label = None;
        let mut queue_id = |pos: Pos2, id: &str, color, point: bool, active: bool| {
            if !bounds.expand(6.).contains(pos) {
                return;
            }
            let text = paint.layout_no_wrap(
                id.to_owned(),
                FontId::monospace(if point { 12. } else { 13. }),
                color,
            );
            let size = text.size();
            let offset = vec2(6., 5.);
            let mut at = pos + offset;
            if at.x + size.x > bounds.right() {
                at.x = pos.x - size.x - offset.x;
            }
            if point || at.y + size.y > bounds.bottom() {
                at.y = pos.y - size.y - offset.y;
            }
            if at.y < bounds.top() {
                at.y = pos.y + offset.y;
            }
            at = at.min(bounds.max - size).max(bounds.min);
            id_labels.push((Rect::from_min_size(at, size), text, color, active));
        };
        let tol = 9. / z as f64;
        let mut trim_preview = None;
        let mut ghost = None;
        let mut hover_args = None;
        let mut over = None;
        let mut snapped_axis = None;
        let project = matches!(self.tool.as_str(), "@project" | "@intersect");
        // egui 0.31 clears press_origin on release and never starts a drag
        // when all movement and button-up arrive in the same frame.
        // Preserve the actual button position (not the final cursor position).
        let press = ui.input(|i| {
            i.events.iter().rev().find_map(|e| match e {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } => Some(*pos),
                _ => None,
            })
        });
        let on_canvas = |p: Pos2| {
            res.enabled()
                && res.interact_rect.contains(p)
                && ui.ctx().layer_id_at(p) == Some(res.layer_id)
        };
        if let Some(pos) = press.filter(|_| self.tool == "@select" && self.editing.is_none()) {
            self.pressed = None;
            if on_canvas(pos) {
                let at = local(pos);
                let cycle = if self.cycle_pos.is_some_and(|q| dist(q, at) < tol * 0.5) {
                    self.cycle
                } else {
                    0
                };
                let hits = self.candidates(at, tol);
                self.pressed = Some((at, hits.get(cycle % hits.len().max(1)).cloned()));
            }
        }
        let quick = if self.tool == "@select"
            && self.drag.is_none()
            && self.box_start.is_none()
            && self.pressed.is_some()
            && ui.ctx().drag_stopped_id().is_none()
        {
            let threshold = ui.ctx().options(|o| o.input_options.max_click_dist);
            ui.input(|i| {
                i.events.iter().rev().find_map(|e| match e {
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        ..
                    } => Some(*pos),
                    _ => None,
                })
            })
            .filter(|&p| {
                on_canvas(p)
                    && self
                        .pressed
                        .as_ref()
                        .is_some_and(|(at, _)| screen(*at).distance(p) > threshold)
            })
        } else {
            None
        };
        let stopped = quick.is_some() || res.drag_stopped_by(PointerButton::Primary);
        self.commit_single(ui.ctx(), b, false);
        // A newly displayed grip or input can cover the first edge click.
        // Keep the second click on that edge within the double-click interval.
        let repeat_move = self.tool == "move" && ui.input(|i| i.pointer.interact_pos())
            .is_some_and(|p| self.pending_edge_click(ui.ctx(), p));
        let manipulating = self.editing.is_some() || !repeat_move && self.handle_size_input(res);
        if let Some(mouse) = quick
            .or_else(|| res.interact_pointer_pos())
            .or_else(|| res.hover_pos())
            .filter(|p| !manipulating && (repeat_move || !self.over_field(*p, res)))
        {
            let raw = local(mouse);
            if (res.drag_started_by(PointerButton::Primary) || quick.is_some())
                && self.tool == "@select"
            {
                let origin = self
                    .pressed
                    .as_ref()
                    .map(|(at, _)| screen(*at))
                    .or_else(|| ui.input(|i| i.pointer.press_origin()))
                    .unwrap_or(mouse);
                // egui resolves the press at the last cursor position of a frame.
                // Recover a label crossed before the first drag event from the
                // previous frame's clipped hit box, before starting a marquee.
                let label = if self.filters[2] && self.show_dims && !self.scene.view.hide_dimensions
                {
                    self.scene
                        .dimension_ids
                        .iter()
                        .rev()
                        .map(|id| (ui.id().with(("sk_dim", id)), id.clone()))
                        .find(|&(id, _)| {
                            ui.ctx().read_response(id).is_some_and(|r| {
                                r.enabled()
                                    && r.sense.senses_drag()
                                    && r.interact_rect.contains(origin)
                            })
                        })
                } else {
                    None
                };
                if let Some((id, dim)) = label {
                    if quick.is_some() {
                        self.one(b, "dimension_text", json!({"dimension":dim,"at":raw}));
                    } else {
                        ui.ctx().set_dragged_id(id);
                    }
                    self.pressed = None;
                    self.box_start = None;
                    self.drag = None;
                } else {
                    let start = local(origin);
                    self.start_drag = start;
                    self.drag = if let Some((at, target)) =
                        self.pressed.take().filter(|(at, _)| dist(*at, start) < tol)
                    {
                        self.start_drag = at;
                        target
                    } else {
                        let hits = self.candidates(start, tol);
                        hits.get(self.cycle % hits.len().max(1)).cloned()
                    };
                    self.box_start = self.drag.is_none().then_some(start);
                }
            }
            let bypass = ui.input(|i| i.modifiers.alt || i.modifiers.command);
            let mut p = if snap && !bypass && !self.scene.view.no_snap {
                raw.map(|x| (x / grid).round() * grid)
            } else {
                raw
            };
            let mut reference = None;
            self.palette.hint.clear();
            if !bypass
                && (!self.stage_has_input() || self.picking_pivot || self.pattern.picking_center)
                && (needed(&self.tool) > 0 || self.drag.is_some() || self.picking_pivot
                    || self.pattern.picking_center || self.tool=="@measure")
                && let Some(interaction::Target(mut q, id, name)) = self.snap_target(raw, z)
            {
                snapped_axis = id.as_deref().and_then(axes::snap_axis)
                    .map(|axis| if axis=="x" {"x"} else {"y"});
                if let Some(axis) = snapped_axis {
                    q = axes::project(axis,p);
                }
                if name == "Горизонталь" {
                    q[0] = p[0]
                } else if name == "Вертикаль" {
                    q[1] = p[1]
                }
                p = q;
                reference = id;
                let mode = if self.picking_pivot || self.pattern.picking_center || self.tool=="@measure" {
                    "по координате"
                } else {self.snap_mode(reference.as_deref())};
                self.palette.hint = format!("{name} · {mode} · {:.2}, {:.2}", p[0], p[1]);
                let color = Color32::from_rgb(0, 125, 94);
                let pos = screen(p);
                paint.circle_stroke(pos, 8., Stroke::new(2., color));
                let text = paint.layout(
                    format!("{name} · {mode}"),
                    FontId::proportional(13.),
                    Color32::WHITE,
                    (bounds.width() - 12.).max(1.),
                );
                let size = text.size() + vec2(12., 6.);
                let mut corner = pos + vec2(13., 15.);
                if corner.x + size.x > bounds.right() {
                    corner.x = pos.x - size.x - 13.;
                }
                if corner.y + size.y > bounds.bottom() {
                    corner.y = pos.y - size.y - 15.;
                }
                let corner = corner.min(bounds.max - size).max(bounds.min);
                let area = Rect::from_min_size(corner, size);
                snap_label = Some(area);
                paint.rect_filled(area, 4., color);
                paint.galley(corner + vec2(6., 3.), text, Color32::WHITE);
            }
            let modify = matches!(self.tool.as_str(), "trim" | "extend" | "break");
            let picking_axis = self.mirror.picking_axis || self.pattern.picking_direction.is_some();
            let mut candidates = self.candidates(raw, tol);
            if self.tool == "mirror" || self.is_pattern() {
                self.transform_candidates(&mut candidates, raw, tol);
            } else if self.tool == "move" && !self.picking_pivot {
                candidates.retain(|id| self.mirror_object(id));
            } else if self.tool == "offset" {
                candidates.retain(|id| self.scene.lines.iter().any(|l| &l.id == id));
            } else if self.waiting_for_reference() && self.tool == "arc.tangent" {
                candidates.retain(|id| self.scene.points.iter().any(|q| &q.0 == id));
            } else if modify || self.waiting_for_reference() {
                candidates.retain(|id| self.scene.lines.iter().any(|l| &l.id == id));
            }
            if self.offer_axes() && let Some(axis) = self.nearest_axis(raw,tol) {
                candidates.push(axis.into());
            }
            if self.cycle_pos.is_none_or(|q| dist(q, raw) > tol * 0.5) {
                self.cycle_pos = Some(raw);
                self.cycle = 0;
            }
            if self.tool != "mirror" && !self.is_pattern() && self.fields().is_empty() && ui.input(|k| k.key_pressed(Key::Tab)) {
                self.cycle = self.cycle.wrapping_add(1);
            }
            over = candidates
                .get(self.cycle % candidates.len().max(1))
                .cloned();
            if (res.clicked() || res.dragged_by(PointerButton::Primary))
                && let Some((_, target)) = &self.pressed
            {
                if target.is_some() || !over.as_deref().is_some_and(axes::is_axis) {
                    over = target.clone();
                }
            }
            let hit = over.clone();
            if self.tool=="@measure" && self.measurement.len()<2 {
                self.at=p;
                self.measure_refs[self.measurement.len()]=snapped_axis.map(String::from).or_else(||hit.clone());
            }
            self.preview_changes(hit.as_deref().map(|id| (id, raw)));
            if self.tool == "trim"
                && let (Some(id), Some(s)) = (&hit, &self.session)
                && let Some(k) = s.active_sketch
                && let Some(ss) = s.model.state().sketch(k)
                && let Some(mut q) = ss.sketch.points.first().map(|p| p.pos)
            {
                q.x = raw[0];
                q.y = raw[1];
                trim_preview = solidcraft_engine::cmd::trim_piece(&ss.sketch, id, q);
            }
            let space = spatial(&self.tool)
                || self
                    .drag
                    .as_ref()
                    .is_some_and(|id| self.scene.xyz.contains_key(id));
            let world = if space {
                let target = self.spatial_target(raw, self.palette.radius / z as f64, bypass);
                let xyz = if let Some((id, v)) = target {
                    self.palette.hint = format!("XYZ · {id}");
                    v
                } else {
                    let h = self
                        .drag
                        .as_ref()
                        .and_then(|id| self.scene.xyz.get(id))
                        .map_or(self.level, |p| p[[2, 1, 0][self.workplane]]);
                    placement::intersect(p, self.workplane, h)
                };
                self.entry.world = Some(xyz);
                let xyz = self.sized_world(xyz).unwrap_or(xyz);
                p = placement::project(xyz);
                let xyz_label = paint.layout_no_wrap(
                    format!("X {:.2}  Y {:.2}  Z {:.2}", xyz[0], xyz[1], xyz[2]),
                    FontId::monospace(13.),
                    ui.colors().accent,
                );
                let at = (screen(p) + vec2(12., 20.))
                    .min(bounds.max - xyz_label.size())
                    .max(bounds.min);
                paint.galley(at, xyz_label, ui.colors().accent);
                Some(xyz)
            } else {
                None
            };
            hover_args = Some((reference.clone(), world, bypass));
            if !self.fields().is_empty() {
                self.entry.raw = Some(p);
            }
            if let Some(start) = self.box_start {
                let r = Rect::from_two_pos(screen(start), mouse);
                let col = ui.colors().accent;
                paint.rect_filled(r, 0., col.gamma_multiply(0.08));
                paint.rect_stroke(r, 0., Stroke::new(1., col), StrokeKind::Inside);
                if stopped {
                    self.marquee(
                        start,
                        raw,
                        ui.input(|i| i.modifiers.shift),
                        ui.input(|i| i.modifiers.command),
                    );
                    self.box_start = None;
                }
            }
            if res.dragged_by(PointerButton::Primary)
                && let Some(id) = &self.drag
                && !self.scene.xyz.contains_key(id)
            {
                let Some(s) = self.session.as_deref() else {
                    self.report = "Нет решённого сеанса".into();
                    return;
                };
                let live = self
                    .live
                    .get_or_insert_with(|| forms::Preview::new(s, self.start_drag));
                live.update(id, p);
                if live.failed() {
                    self.report = "Перенос невозможен. Проверьте связи".into();
                }
            }
            if stopped && let Some(id) = self.drag.take() {
                if let Some(mut live) = self.live.take() {
                    live.finish();
                }
                if self.scene.xyz.contains_key(&id)
                    && let Some(xyz) = world
                {
                    self.one(b, "move3d", self.xyz_args(&id, xyz))
                } else if self.scene.lines.iter().any(|l| l.id == id) {
                    self.one(
                        b,
                        "drag",
                        json!({"entity":id,"from":self.start_drag,"to":p}),
                    )
                } else {
                    self.release_point(b, &id, p, reference.as_deref());
                }
            } else if quick.is_none() && res.clicked() {
                let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                let repeat = !project && !picking_axis && !self.pattern.picking_center && !self.picking_pivot
                    && self.repeat_edge(ui.ctx(), hit.as_deref(), mouse);
                if self.picking_pivot || self.pattern.picking_center {
                    self.pick_center(hit.as_deref(), p);
                } else if picking_axis {
                    if let Some(id) = &hit {
                        if let Some(i) = self.pattern.picking_direction {
                            self.pick_direction(i, id);
                        } else {
                            self.pick_axis(id);
                        }
                    } else {
                        self.report = "Выберите прямую линию или координатную ось".into();
                    }
                } else if repeat && !project && self.tool != "@region"
                    && let Some(id) = &hit
                {
                    if modify || self.tool=="@measure"
                        || needed(&self.tool)>0 && !self.waiting_for_reference() && self.xy.len()<=1 {
                        self.choose("@select");
                    }
                    self.select_contour(id,raw,add);
                } else if self.tool=="@measure" {
                    if self.measurement.len()>=2 {
                        self.measurement.clear();
                        self.measure_refs=[snapped_axis.map(String::from).or_else(||hit.clone()),None];
                        self.at=p;
                    }
                    self.measurement.push(p);
                } else if project && let Some(picker) = &mut self.projection_picker {
                    picker.pick(add || ui.input(|i| i.modifiers.ctrl), res.double_clicked(), mouse, raw);
                    self.report.clear();
                } else if project {
                    if let Some((i, _)) = self
                        .projections
                        .iter()
                        .enumerate()
                        .map(|(i, l)| (i, nearest(l, raw)))
                        .filter(|x| x.1 < tol)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                    {
                        self.insert_projection(b, vec![i]);
                    }
                } else if self.tool == "@region" {
                    if let Some(s) = &self.session
                        && let Some(id) = s.active_sketch
                        && let Some(ss) = s.model.state().sketch(id)
                        && let Some(mut q) = ss.sketch.points.first().map(|p| p.pos)
                    {
                        q.x = raw[0];
                        q.y = raw[1];
                        if let Some(i) = sketch::profile_at_point(&ss.profiles, q) {
                            if ui.input(|k| k.modifiers.command) {
                                b.toggle_region(&self.scene, i)
                            } else {
                                b.select_region(&self.scene, i)
                            }
                            if let Some(j) = b
                                .resolve(&ss.profiles)
                                .ok()
                                .and_then(|v| v.iter().position(|id| *id == i))
                                && let Some(key) = b.choices.get_mut(j)
                            {
                                key.witness = Some(raw);
                            }
                            self.report = format!("Область {}", i + 1)
                        }
                    }
                } else if self.waiting_for_reference() {
                    if let Some(id) = over.clone() {
                        self.toggle(id);
                        self.entry.raw = Some(p);
                    } else {
                        self.report = if self.tool == "arc.tangent" {
                            "Укажите конец кривой"
                        } else {
                            "Укажите опорную кривую"
                        }
                        .into();
                    }
                } else if needed(&self.tool) > 0 {
                    if let Some(xyz) = world {
                        self.point_xyz(b, xyz)
                    } else if needed(&self.tool)!=1 || !self.defer_single(ui.ctx(),raw,
                        selection::SingleClick::Point(p,reference.clone(),bypass)) {
                        self.bypass_infer = bypass;
                        self.point_ref(b, p, reference);
                    }
                    self.bypass_infer = false;
                } else if matches!(self.tool.as_str(), "trim" | "extend" | "break") {
                    if let Some(id) = hit {
                        self.picks = vec![id];
                        self.at = raw;
                        if !self.defer_single(ui.ctx(),raw,selection::SingleClick::Modify) {
                            self.apply(b)
                        }
                    }
                } else if let Some(id) = over.clone() {
                    if self.tool == "@select" && !add {
                        self.picks.clear();
                    }
                    self.toggle(id);
                    if self.palette.auto && self.tool.starts_with("constraint.")
                        && self.defer_single(ui.ctx(),raw,selection::SingleClick::Constraint) {
                        self.palette.pending=false;
                    } else {
                        self.check_constraint(b)
                    }
                } else if self.tool == "dimension" && !self.picks.is_empty() {
                    match self.args() {
                        Ok(mut v) => {
                            v["text_at"] = json!(raw);
                            self.one(b, "dimension", v)
                        }
                        Err(e) => self.report = e.to_string(),
                    }
                } else if !matches!(self.tool.as_str(), "mirror" | "move") && !self.is_pattern() {
                    self.picks.clear();
                    self.at = p
                }
            }
            if self.drag.is_some() || needed(&self.tool) > 0 && !self.waiting_for_reference() {
                ghost = Some(self.sized_point(p).unwrap_or(p))
            }
            paint.text(
                res.rect.right_bottom() - vec2(12., 10.),
                Align2::RIGHT_BOTTOM,
                format!("U {:.3}   V {:.3} мм", p[0], p[1]),
                FontId::monospace(14.),
                ui.colors().ink,
            );
        }
        self.check_constraint(b);
        if self.tool == "mirror" || self.is_pattern() || self.has_modify_dialog()
            || !self.fields().is_empty() && needed(&self.tool) == 0
        {
            // Recompute before drawing the fill, including when a handle
            // owns the pointer and the canvas skipped regular hit testing.
            self.preview_changes(None);
        }
        let draw = |path: &[Pt], stroke: Stroke| {
            if path.len() > 1 {
                paint.add(Shape::line(
                    path.iter().copied().map(screen).collect(),
                    stroke,
                ));
            }
        };
        if project && let Some(picker) = &self.projection_picker {
            if picker.hover.is_some() && res.hovered() {
                res.clone().on_hover_cursor(CursorIcon::PointingHand);
            }
            for (i, path) in self.projections.iter().enumerate() {
                if let Some(stroke) = picker.stroke(i) {
                    draw(path, stroke);
                }
            }
        } else if project {
            for line in &self.projections {
                draw(line, Stroke::new(3., Color32::from_rgb(151, 95, 193)))
            }
        }
        let hot = ui.colors().accent;
        if !self.sketch_axes_hidden {
            for (id,ends) in [
                ("x",[pos2(bounds.left(),o.y),pos2(bounds.right(),o.y)]),
                ("y",[pos2(o.x,bounds.top()),pos2(o.x,bounds.bottom())]),
            ] {
                if self.mirror.axis.as_deref()==Some(id) || over.as_deref()==Some(id)
                    || snapped_axis==Some(id) || self.picks.iter().any(|s|s==id)
                    || self.tool=="@measure" && self.measure_refs.iter().flatten().any(|s|s==id)
                    || self.pattern.directions.iter().flatten().any(|d| d == id) {
                    paint.line_segment(ends,Stroke::new(2.6,ui.colors().accent));
                }
            }
        }
        let selected = |id: &String| {
            self.picks.contains(id)
                || self.mirror.axis.as_ref()==Some(id)
                || self.pattern.directions.iter().flatten().any(|d| d == id)
                || over.as_ref() == Some(id)
                || self.picks.iter().any(|rule| {
                    self.scene
                        .participants
                        .get(rule)
                        .is_some_and(|ids| ids.contains(id))
                })
        };
        let shape_preview = self.change_preview.as_ref()
            .filter(|((k,_),_)| modify::corner(k) || k == "move" && !self.copy)
            .and_then(|(_,delta)|delta.as_ref().ok());
        let active = b.resolve(&self.scene.profiles).unwrap_or_default();
        if !self.scene.view.hide_profile {
            use solidcraft_engine::geom::Seg2Geom;
            let draw_region = |profile: &sketch::Profile| {
                let region=&profile.region;
                let rings:Vec<Vec<Pos2>>=std::iter::once(&region.outer)
                    .chain(&region.holes)
                    .map(|wire|wire.segs.iter()
                        .flat_map(|edge|edge.polyline(0.035))
                        .map(|q|screen([q.x,q.y])).collect())
                    .collect();
                extrusion::tint(paint,res.rect,&rings,Color32::from_rgba_premultiplied(27,41,57,57));
            };
            if let Some(ps) = shape_preview.and_then(|delta|delta.regions.as_ref()) {
                ps.iter().for_each(draw_region);
            } else {
                for &i in &active { draw_region(&self.scene.profiles[i]); }
            }
        }
        for l in &self.scene.lines {
            if self.tool != "move" && shape_preview.is_some_and(|delta|delta.added.iter().any(|edge|edge.id==l.id)) {
                continue;
            }
            let color = if self.conflicts.contains(&l.id) {
                Color32::RED
            } else if self.tool == "move" && shape_preview.is_some()
                && self.picks.contains(&l.id) && over.as_ref() != Some(&l.id) {
                Color32::from_rgb(157, 176, 202)
            } else if selected(&l.id) {
                hot
            } else if let Some(([r, g, b], _)) = l.ink {
                Color32::from_rgb(r, g, b)
            } else if l.axis {
                ui.colors().warning
            } else if l.projected {
                Color32::from_rgb(140, 72, 178)
            } else if l.guide {
                ui.colors().muted
            } else if self.scene.determined.contains(&l.id) {
                ui.colors().ink
            } else if let Some([r, g, b]) = self.scene.view.color {
                Color32::from_rgb(r, g, b)
            } else if !self.scene.view.hide_profile
                && active.iter().any(|&i| {
                    let p = &self.scene.profiles[i];
                    p.outer_curves.contains(&l.id)
                        || p.hole_curves.iter().any(|ids| ids.contains(&l.id))
                })
            {
                ui.colors().pair(Color32::from_rgb(26, 65, 112), Color32::from_rgb(200, 222, 251))
            } else {
                ui.colors().pair(Color32::from_rgb(47, 98, 161), Color32::from_rgb(200, 222, 251))
            };
            if l.axis || l.guide || l.infinite {
                let pts: Vec<_> = l.path.iter().copied().map(screen).collect();
                display::auxiliary(paint, &pts, l.axis, l.infinite, color);
            } else {
                draw(
                    &l.path,
                    Stroke::new(
                        l.ink
                            .map(|(_, d)| (d as f32 * z).clamp(1., 120.))
                            .unwrap_or(if selected(&l.id) { 3.3 } else { 2.1 }),
                        color,
                    ),
                )
            }
            if (self.ids || selected(&l.id))
                && let Some(&p) = l.path.get(l.path.len() / 2)
            {
                let anchor = match l.path.as_slice() {
                    [start, end] => screen(*start).lerp(screen(*end), 0.5),
                    _ => screen(p),
                };
                queue_id(anchor, &l.id, color, false, over.as_ref() == Some(&l.id));
            }
        }
        let dense_radius = if self.scene.points.len() > 200 {
            let spacing = (res.rect.area() / self.scene.points.len() as f32).sqrt();
            (spacing * 0.095).clamp(1.0, 3.5)
        } else {
            3.5
        };
        for (id, p, fixed) in &self.scene.points {
            if self.scene.view.hide_points || self.scene.hidden.contains(id) {
                continue;
            }
            if let Some((point, dirs)) = &self.motion
                && point == id
                && self.picks.contains(id)
            {
                for d in dirs {
                    paint.arrow(
                        screen(*p),
                        vec2(d[0] as f32, -d[1] as f32) * 28.,
                        Stroke::new(1.7, ui.colors().accent),
                    )
                }
            }
            let col = if self.conflicts.contains(id) {
                Color32::RED
            } else if selected(id) {
                hot
            } else if *fixed || self.scene.determined.contains(id) {
                ui.colors().ink
            } else {
                ui.colors().accent
            };
            paint.circle(
                screen(*p),
                if selected(id) { 5.5 } else { dense_radius },
                if *fixed { ui.colors().active } else { Color32::WHITE },
                Stroke::new(1.5, col),
            );
            if (self.ids || selected(id)) && !(id == "origin" && self.tool == "pattern.circular") {
                queue_id(screen(*p), id, col, true, over.as_ref() == Some(id));
            }
        }
        if self.tool == "pattern.circular" {
            let origin = over.as_deref() == Some("origin");
            if self.pattern.center.is_some() || origin {
                let at = if origin { o } else { screen(self.at) };
                paint.circle_filled(at, 4., ui.colors().accent);
                paint.circle_stroke(at, 8., Stroke::new(1.7, ui.colors().accent));
                if origin {
                    queue_id(at, "Начало координат", ui.colors().accent, true, true);
                }
            }
        }
        if let Some(part) = trim_preview {
            draw(
                &part.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
                Stroke::new(4., Color32::from_rgb(225, 74, 43)),
            );
        }
        self.palette.labels.clear();
        // Keep dimensions and inline input clear of the view controls.
        self.palette.labels.push(Rect::from_min_size(res.rect.min,vec2(151.,52.)));
        self.palette.labels.push(Rect::from_min_size(res.rect.right_top()-vec2(115.,0.),vec2(115.,118.)));
        let guidance=if self.tool=="@select" {None}else{
            let text=paint.layout(format!("{}   /   Сетка {} мм",label(&self.tool),grid),
                FontId::proportional(13.),ui.colors().muted,(res.rect.width()-145.).max(60.));
            let pos=res.rect.left_top()+vec2(16.,55.);
            self.palette.labels.push(Rect::from_min_size(pos,text.size()).expand(3.));
            Some((pos,text))
        };
        // Draw endpoint markers and relation leaders below captions.
        let radius = if self.scene.open_ends.len() > 200 {
            let area = res.rect.area() / self.scene.open_ends.len() as f32;
            (area.sqrt() * 0.135).clamp(1.5, 4.5)
        } else {
            5.
        };
        for q in &self.scene.open_ends {
            paint.circle_stroke(
                screen(*q),
                radius,
                Stroke::new(1.4, Color32::from_rgb(207, 85, 32)),
            );
        }
        let leader_slot = paint.add(Shape::Noop);
        let mut leaders = Vec::new();
        let hidden = if self.show_dims && !self.scene.view.hide_dimensions {
            self.dimensions(ui, paint, b, z, o)
        } else {
            Vec::new()
        };
        let mut used = std::mem::take(&mut self.palette.labels);
        used.extend(settings);
        used.extend(snap_label);
        for (i, (mut area, text, color, active)) in id_labels.into_iter().enumerate() {
            if i < 64 || active {
                area = display::place_id(area, bounds, &used);
                // At a viewport edge the label can flip back across its own segment.
                if active || !self.ids {
                    paint.rect_filled(area, 2., paint.colors().panel.gamma_multiply(220. / 255.));
                }
                used.push(area);
            }
            paint.galley(area.min, text, color);
        }
        if self.show && !self.scene.view.hide_constraints {
            for (id, name, mid) in &self.scene.rules {
                if hidden.contains(id) || self.scene.dimension_ids.contains(id) {
                    continue;
                }
                if let Some(mid) = mid {
                    let a = screen(*mid);
                    if !bounds.contains(a) {
                        continue;
                    }
                    let txt = match name.as_str() {
                        "PointOnCurve" => "●",
                        "PointAlong" => "÷",
                        "Smooth" => "G2",
                        "Pierce" => "P",
                        "PatternPoint" | "PatternRadius" => "M×",
                        "Concentric" => "◎",
                        "Collinear" => "//",
                        "Midpoint" => "M",
                        "Symmetric" | "SymmetricLines" => "S",
                        "Fix" => "F",
                        "Horizontal" | "HorizontalPoints" => "H",
                        "Vertical" | "VerticalPoints" => "V",
                        "Perpendicular" => "⊥",
                        "Parallel" => "∥",
                        "Coincident" => "●",
                        "Tangent" => "T",
                        "Equal" => "=",
                        s => s,
                    };
                    let size = vec2(7.5 * txt.chars().count() as f32 + 8., 17.);
                    let Some(boxr) = display::place_relation(a, size, bounds, &used) else {
                        continue;
                    };
                    used.push(boxr);
                    let pos = boxr.center();
                    leaders.push(Shape::line_segment([a, pos], Stroke::new(0.7, ui.colors().muted)));
                    if self.filters[3]
                        && self.tool == "@select"
                        && ui
                            .interact(boxr, ui.id().with(("rule", id)), Sense::click())
                            .on_hover_text(format!("{id} · {}", relation(name)))
                            .clicked()
                    {
                        self.picks = vec![id.clone()];
                    }
                    paint.rect(
                        boxr,
                        4.,
                        if self.picks.contains(id) {
                            Color32::LIGHT_YELLOW
                        } else {
                            ui.colors().pair(ui.colors().pair(Color32::from_rgb(244,255,250), Color32::from_rgb(20,59,53)), ui.colors().wash)
                        },
                        Stroke::new(1.,Color32::from_rgb(102,222,182)),StrokeKind::Inside
                    );
                    paint.text(pos, Align2::CENTER_CENTER, txt, FontId::monospace(12.), ui.colors().good);
                }
            }
        }
        paint.set(leader_slot, Shape::Vec(leaders));
        if !ui.input(|i| i.pointer.primary_down()) {
            self.pressed = None;
        }
        self.change_overlay(paint, res.rect, screen, &mut used);
        if self.tool=="@measure" && let Some(reading)=self.measurement_at() {
            reading.draw(paint,screen,bounds);
        }
        self.entry.dimension_tips.clear();
        if self.tool != "dimension" || self.picks.is_empty() {
            self.entry.dimension_value = None;
        }
        if self.tool == "dimension"
            && !self.picks.is_empty()
            && over.is_none()
            && self.show_dims
            && !self.scene.view.hide_dimensions
            && let Some(mouse) = res.hover_pos().or_else(||self.entry.raw.map(screen))
        {
            let at = if manipulating { self.entry.raw.unwrap_or_else(||local(mouse)) } else {local(mouse)};
            self.dimension_preview(paint, at, z, o);
        }
        if ghost.is_none() && !self.fields().is_empty() && needed(&self.tool) > 0
            && let Some(raw) = self.entry.raw
        {
            let world = if spatial(&self.tool) { self.entry.world.and_then(|v|self.sized_world(v).ok()) } else {None};
            ghost = Some(world.map(placement::project).unwrap_or_else(||self.sized_point(raw).unwrap_or(raw)));
            hover_args = Some((None,world,false));
        }
        if let Some(p) = ghost {
            let mut q = self.xy.clone();
            if spatial(&self.tool) {
                for (pt, h) in q.iter_mut().zip(&self.z_values) {
                    pt[0] -= 0.42 * h;
                    pt[1] += 0.42 * h;
                }
            }
            q.push(p);
            let preview = Stroke::new(1.7, ui.colors().accent);
            let n = needed(&self.tool);
            if n > 0
                && ((n != usize::MAX && q.len() >= n) || (n == usize::MAX && q.len() >= 2))
                && let Some((reference, world, bypass)) = hover_args
            {
                match self.trial_geometry(p, reference, world, bypass) {
                    Ok(paths) => {
                        for path in paths {
                            if self.guide && !spatial(&self.tool) {
                                let style = self.line_style().0.unwrap_or(1);
                                let pts = path.iter().copied().map(screen).collect::<Vec<_>>();
                                display::auxiliary(paint, &pts, style == 2, style == 3, preview.color);
                            } else {
                                draw(&path, preview);
                            }
                        }
                    }
                    Err(e) => {
                        let bounds = res.rect.intersect(paint.clip_rect()).shrink(4.);
                        let message = paint.layout(
                            diagnostics::message(&e.to_string())
                                .chars()
                                .take(180)
                                .collect::<String>(),
                            FontId::proportional(13.),
                            ui.colors().error,
                            bounds.width().clamp(1., 320.),
                        );
                        let at = (screen(p) + vec2(9., 38.))
                            .min(bounds.max - message.size())
                            .max(bounds.min);
                        paint.rect_filled(
                            Rect::from_min_size(at, message.size()).expand(2.),
                            3.,
                            Color32::WHITE,
                        );
                        paint.galley(at, message, ui.colors().error);
                    }
                }
            } else {
                match (self.tool.as_str(), q.as_slice()) {
                    ("circle.center", [a, b]) => {
                        paint.circle_stroke(screen(*a), dist(*a, *b) as f32 * z, preview);
                    }
                    ("circle.two_point", [a, b]) => {
                        paint.circle_stroke(
                            screen(*a).lerp(screen(*b), 0.5),
                            dist(*a, *b) as f32 * z * 0.5,
                            preview,
                        );
                    }
                    ("rectangle.two_point" | "rectangle.rounded" | "rectangle.center", [a, b]) => {
                        let [x, y] = if self.tool == "rectangle.center" {
                            [2. * a[0] - b[0], 2. * a[1] - b[1]]
                        } else {
                            *a
                        };
                        draw(&[[x, y], [x, b[1]], *b, [b[0], y], [x, y]], preview);
                    }
                    _ => draw(
                        &preview::path(&self.tool, &q, self.n, &self.amount),
                        preview,
                    ),
                }
            }
            // A rectangle's diagonal or a circle's polar angle is not one
            // of the quantities in the input strip. Avoid painting it behind
            // the keyboard hint when the preview approaches the top edge.
            if let Some(a) = self.xy.last()
                && (self.fields().is_empty() || self.tool == "line" && !self.stage_has_input())
            {
                let readout = paint.layout_no_wrap(
                    format!(
                        "{:.3} мм  {:.2}°",
                        dist(*a, p),
                        (p[1] - a[1]).atan2(p[0] - a[0]).to_degrees()
                    ),
                    FontId::monospace(13.),
                    ui.colors().accent,
                );
                let size = readout.size();
                let cursor = screen(p);
                let mut at = cursor + vec2(14., -16. - size.y);
                if at.x + size.x > bounds.right() {
                    at.x = cursor.x - 14. - size.x;
                }
                let area = Rect::from_min_size(at.min(bounds.max - size).max(bounds.min), size);
                let area = display::place_id(area, bounds, &used);
                if bounds.contains_rect(area) && !used.iter().any(|r| r.intersects(area)) {
                    paint.rect_filled(area.expand(1.), 2., paint.colors().panel.gamma_multiply(232. / 255.));
                    paint.galley(area.min, readout, ui.colors().accent);
                }
            }
            if let Some(live) = &self.live {
                for (line, &(aux, axis, infinite)) in live.lines.iter().zip(&live.roles) {
                    if aux || axis || infinite {
                        display::auxiliary(
                            paint,
                            &line.iter().copied().map(screen).collect::<Vec<_>>(),
                            axis,
                            infinite,
                            BLUE,
                        );
                    } else {
                        draw(line, preview);
                    }
                }
            }
            if let Some(id) = &self.drag
                && let Some(a) = self.scene.points.iter().find(|x| &x.0 == id)
            {
                draw(&[a.1, p], preview)
            }
            paint.circle_filled(screen(p), 4., hot);
        }
        if let Some((pos,text))=guidance{paint.galley(pos,text,ui.colors().muted);}
        self.draw_fields(ui, paint, bounds, o, z, &mut used, settings);
    }
}
impl Draft {
    pub(super) fn migration_unchanged(&self) -> bool {
        self.migrated.as_ref() == Some(&self.spec) && self.on_face.is_none()
    }
    pub(super) fn change_sketch_plane(&mut self, plane: usize) {
        if self.on_face.is_some()
            || self.spec.mount.is_some()
            || plane == self.spec.plane
            || plane >= PLANES.len()
        {
            return;
        }
        if let Some(book) = self.spec.book.as_mut()
            && (book.reference.is_some() || !book.source_ops.is_empty())
        {
            let mut next = book.clone();
            next.reference_mount = (plane != 0).then(|| {
                Profile {
                    plane,
                    ..Default::default()
                }
                .sketch_frame()
            });
            // Do not change the document if an external projection or
            // constraint cannot be replayed on the requested plane.
            if let Err(e) = next.validate() {
                if let Some(a) = self.studio.as_mut() {
                    a.report = format!("Не удалось сменить плоскость · {e}");
                }
                return;
            }
            *book = next;
        }
        self.spec.plane = plane;
        self.sync_studio();
    }
    pub(super) fn studio_start(&mut self) {
        if self.studio.is_none()
            && self.spec.book.is_none()
            && self.closed
            && self.spec.rules.is_empty()
            && !self.spec.points.is_empty()
        {
            if self.upgrade().is_ok() {
                self.migrated = Some(self.spec.clone());
            }
        }
        if self.studio.is_none() && (self.spec.book.is_some() || self.spec.points.is_empty()) {
            let auto = self.spec.book.is_none()
                && self.on_face.is_some()
                && AUTO_FACE.load(std::sync::atomic::Ordering::Relaxed);
            let mut app = Box::new(Studio2::new(self.spec.tool));
            if self.spec.book.is_some() {
                app.choose("@select")
            }
            self.spec.tool = Tool::Poly;
            let book = self.spec.book.get_or_insert_with(Default::default);
            match app.refresh(book) {
                Ok(()) => {
                    if auto && let Some(face) = self.on_face.as_ref() {
                        match app.project(&Document::default(), 0, Some(face)) {
                            Ok(()) => {
                                app.guide = true;
                                app.insert_projection(book, (0..app.projections.len()).collect());
                                app.guide = false;
                                app.projections.clear();
                            }
                            Err(e) => app.report = e.to_string(),
                        }
                    }
                    if !book.ops.is_empty() {
                        app.fit(&mut self.zoom, &mut self.pan, self.on_face.as_ref())
                    }
                }
                Err(e) => app.report = e.to_string(),
            }
            self.studio = Some(app);
        }
    }
    pub(super) fn sync_studio(&mut self) {
        if let (Some(a), Some(b)) = (&mut self.studio, &self.spec.book) {
            if let Err(e) = a.refresh(b) {
                a.report = e.to_string()
            }
            self.closed = a.cache.as_ref() == Some(b) && b.selected(&a.scene).is_some();
        }
    }
    pub(super) fn sketch_keys(&mut self, ctx: &Context) {
        if self.studio.as_ref().is_some_and(|a| a.editing.is_some()) {
            return;
        }
        let submit = ctx.input(|i| i.events.iter().any(|e| matches!(e,
            Event::Key { key: Key::Enter, pressed: true, repeat: false, modifiers, .. }
                if modifiers.is_none()
        )));
        let before = self.spec.book.as_ref().map(|b| b.ops.len());
        if submit && let Some(a) = &mut self.studio
            && a.feedback.changed && a.picks.is_empty() && (a.xy.is_empty() || a.continuation)
            && !a.stage_has_input() && !matches!(a.tool.as_str(), "@select" | "@more")
            && !ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Text(_))))
        {
            a.choose("@select");
            return;
        }
        self.dispatch_sketch_keys(ctx);
        // Intermediate dimensions only advance the current construction step.
        if submit && let (Some(a), Some(b)) = (&mut self.studio, &self.spec.book)
            && !matches!(a.tool.as_str(), "@select" | "@more")
            && (before != Some(b.ops.len()) || a.tool == "@measure" && a.measurement.len() == 2)
        {
            a.choose("@select");
            a.picks.clear();
        }
    }

    fn dispatch_sketch_keys(&mut self, ctx: &Context) {
        let (Some(a), Some(b)) = (&mut self.studio, &mut self.spec.book) else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Enter)) && a.commit_single(ctx,b,true) {
            return;
        }
        if a.is_pattern() && a.pattern_keys(ctx) {
            return;
        }
        if a.tool == "mirror" {
            if ctx.input_mut(|i|i.consume_key(Modifiers::NONE,Key::Tab) || i.consume_key(Modifiers::SHIFT,Key::Tab)) {
                a.mirror_field(!a.mirror.picking_axis,false);
                ctx.memory_mut(|m|m.stop_text_input());
                return;
            }
            if ctx.input(|i|i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
                a.mirror_field(a.mirror.picking_axis,true);
                return;
            }
        }
        // A hardware shortcut and its generated text can arrive together.
        // Leave expressions (including names of parameters) to the active editor.
        let shortcut=ctx.input(|i|i.events.iter().find_map(|e|match e{
            Event::Key{key,physical_key,pressed:true,repeat:false,modifiers,..} if modifiers.is_none() =>
                Some(physical_key.unwrap_or(*key)),
            _=>None,
        }));
        if !a.stage_has_input() && !a.editing_expression() {
            if shortcut==Some(Key::X) && a.has_line_style() {
                a.toggle_construction(b);
                return;
            }
            if shortcut==Some(Key::S) && a.xy.is_empty() {
                a.search.open();
                return;
            }
            if (a.xy.is_empty() || a.continuation) && let Some(k)=shortcut.and_then(workbench::sketch_shortcut) {
                a.request_tool(k);
                a.tab=GROUPS.iter().position(|g|g.1.iter().any(|s|s.0==k)).unwrap_or(0);
                return;
            }
        }
        // egui-winit may replace the physical keystroke with a clipboard event.
        if a.inline_keys(b, ctx) {
            return;
        }
        // Only the internal sketch clipboard supplies geometry.
        let clipboard = ctx.input(|i| {
            let mut action = None;
            for event in &i.events {
                match event {
                    Event::Copy => action = Some(Key::C),
                    Event::Cut => action = Some(Key::X),
                    Event::Paste(_) => {
                        a.paste_received = true;
                        action = Some(Key::V);
                    }
                    // egui-winit consumes Ctrl+V down without sending Paste if the
                    // system clipboard contains no text. It still sends V up.
                    Event::Key {
                        key: Key::V,
                        pressed: false,
                        modifiers,
                        ..
                    } => {
                        if !std::mem::take(&mut a.paste_received)
                            && modifiers.command
                            && !modifiers.alt
                            && a.pending_copy.is_some()
                        {
                            action = Some(Key::V);
                        }
                    }
                    Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    } if modifiers.command && !modifiers.alt => {
                        a.paste_received = *key == Key::V;
                        action = Some(*key);
                    }
                    Event::WindowFocused(false) => a.paste_received = false,
                    _ => {}
                }
            }
            action
        });
        if let Some(key) = clipboard {
            match key {
                Key::A if matches!(a.tool.as_str(),"@select" | "mirror") || a.is_pattern() => {
                    a.marquee([1e12,1e12],[-1e12,-1e12],false,false);
                    a.picks.retain(|id| id!="origin" && a.mirror.axis.as_ref()!=Some(id));
                }
                Key::C => a.one(b, "copy", json!({"entities":a.picks})),
                Key::X => a.one(b, "cut", json!({"entities":a.picks})),
                Key::V => a.one(b, "paste", json!({})),
                _ => {}
            }
            return;
        }
        if ctx.input(|i| i.modifiers.command) {
            return;
        }
        if shortcut==Some(Key::Escape) {
            a.choose("@select");
            a.picks.clear();
            a.tab=0;
        } else if let Some(k)=shortcut.and_then(workbench::sketch_shortcut) {
            a.request_tool(k);
            a.tab=GROUPS.iter().position(|g|g.1.iter().any(|s|s.0==k)).unwrap_or(0);
        }
        if ctx.input(|i| i.key_pressed(Key::Delete)) && !a.picks.is_empty() {
            a.one(b, "delete", json!({"entities":a.picks}))
        }
        if ctx.input(|i| i.key_pressed(Key::Backspace)) {
            a.step_back();
        }
        if ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e,
                    Event::Key { key: Key::Enter, pressed: true, repeat: false, modifiers, .. }
                        if modifiers.is_none()
                )
            })
        }) {
            if a.tool == "@select" {
                a.picks.clear();
                a.report.clear();
            } else if a.tool == "@project" {
                a.confirm_projection(b);
            } else if a.tool == "line" || a.tool == "@measure" {
                a.choose("@select")
            } else {
                a.apply(b)
            }
        }
    }
}
impl Editor {
    pub(super) fn finish_sketch(&mut self) {
        let Some(d) = self.draft.as_mut() else { return };
        if let (Some(a), Some(b)) = (&mut d.studio, &mut d.spec.book)
            && a.tool.starts_with("spline")
            && needed(&a.tool) == usize::MAX
            && !a.xy.is_empty()
        {
            a.apply(b);
            if !a.xy.is_empty() {
                self.message = a.report.clone();
                return;
            }
        }
        if d.unfinished() {
            self.message = "Завершите команду или нажмите Esc для отмены ввода".into();
            return;
        }
        d.sync_studio();
        if let (Some(i), Some(fd)) = (d.index, d.on_face.as_ref())
            && fd.slot == self.doc.parts[i].spec.features.len()
        {
            d.spec.mount = Some(d.world_frame(&self.doc));
            d.index = None;
            d.on_face = None;
        }
        if d.index.is_some() {
            self.commit()
        } else {
            self.store_sketch()
        }
        if self.draft.is_none() {
            self.shell.mode = WorkspaceMode::Model;
        }
    }
    pub(super) fn studio_bar(&mut self, ui: &mut Ui) {
        let Some(d) = &mut self.draft else { return };
        let Some(a) = &mut d.studio else { return };
        let mut exit = false;
        let mut save = false;
        ui.horizontal(|ui| {
            let linked = d.index.is_some_and(|i| {
                d.on_face
                    .as_ref()
                    .is_none_or(|f| f.slot < self.doc.parts[i].spec.features.len())
            });
            let ready =
                if a.tool.starts_with("spline") && needed(&a.tool) == usize::MAX && a.xy.len() >= 2
                {
                    true
                } else if linked {
                    d.closed
                } else {
                    !a.scene.lines.is_empty() || a.scene.points.iter().any(|pt| pt.0 != "origin")
                };
            save = ui
                .add_enabled(ready, primary("Завершить эскиз"))
                .on_disabled_hover_text(if linked {
                    "Для перестроения тела замкните профиль"
                } else {
                    "Постройте геометрию эскиза"
                })
                .on_hover_text(if linked {
                    "Перестроить тело и вернуться в 3D"
                } else {
                    "Сохранить эскиз в дереве и вернуться в 3D"
                })
                .clicked();
            exit = ui
                .button("Отмена")
                .on_hover_text("Выйти без сохранения правок")
                .clicked();
            ui.separator();
            ui.menu_button("Все команды", |ui| {
                for (i, (caption, items)) in GROUPS.iter().enumerate() {
                    ui.menu_button(*caption, |ui| {
                        for &(id, name) in *items {
                            if ui.selectable_label(a.tool == id, name).clicked() {
                                a.request_tool(id);
                                a.tab = i;
                                ui.close_menu()
                            }
                        }
                    });
                }
            });
            ui.separator();
            ui.menu_button("Ограничения", |ui| {
                for &(k, name) in GROUPS[3].1 {
                    if k.starts_with("constraint.")
                        && ui.selectable_label(a.tool == k, name).clicked()
                    {
                        a.request_tool(k);
                        ui.close_menu()
                    }
                }
            });
            ui.toggle_value(&mut a.forms.orbit, "Обзор 3D");
            if ui
                .button("Поиск  S")
                .on_hover_text("Найти инструмент эскиза")
                .clicked()
            {
                a.search.open();
            }
            ui.label(RichText::new(&a.scene.status).color(ui.colors().accent));
        });
        a.ribbon(ui);
        if let Some(b) = &mut d.spec.book {
            a.command_search(ui.ctx(), b);
        }
        if let Some(xyz) = a.orbit_point.take()
            && let Some(b) = d.spec.book.as_mut()
        {
            a.point_xyz(b, xyz);
        }
        if let Some(k) = a.queued_tool.clone() {
            Modal::new(Id::new("unfinished_tool")).show(ui.ctx(), |ui| {
                ui.heading("Команда не завершена");
                ui.label(format!("{} · введено точек {}", label(&a.tool), a.xy.len()));
                if ui.button("Продолжить").clicked() {
                    a.queued_tool = None
                }
                if ui.button("Отбросить незавершённое").clicked() {
                    a.choose(&k)
                }
            });
        }
        if std::mem::take(&mut a.palette.reopen) {
            self.shell.hide_right = false;
        }
        if let Some(b) = &mut d.spec.book {
            a.check_constraint(b);
        }
        if exit {
            self.draft = None;
            self.message.clear()
        } else if save {
            self.finish_sketch()
        }
    }
    pub(super) fn studio_list(&mut self, ui: &mut Ui) {
        if let Some(d) = &mut self.draft
            && let (Some(a), Some(b)) = (&mut d.studio, &mut d.spec.book)
        {
            a.list(ui, b)
        }
    }
}
impl Studio2 {
    pub(super) fn panel(d: &mut Draft, ui: &mut Ui, doc: &Document) {
        if let (Some(a), Some(b)) = (&mut d.studio, &mut d.spec.book) {
            // TextEdit consumes Enter and surrenders focus while drawing the panel.
            // Only submit the field that belonged to this inspector (never a popup).
            let submit = ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none())
                && !ui.memory(|m| m.any_popup_open())
                && ui.memory(|m| m.focused()).and_then(|id| ui.ctx().read_response(id))
                    .is_some_and(|r| r.rect.intersects(ui.clip_rect()));
            let original = submit.then(|| (a.tool.clone(), b.ops.len()));
            a.inspector(
                ui,
                b,
                &mut d.input,
                doc,
                d.spec.plane,
                d.on_face.as_ref(),
                d.spec.mount,
                &mut d.zoom,
                &mut d.pan,
            );
            if let Some((tool, before)) = original
                && a.tool == tool && !matches!(tool.as_str(), "@select" | "@more")
                && !ui.ctx().wants_keyboard_input()
            {
                if b.ops.len() == before {
                    if tool == "@project" {
                        a.confirm_projection(b);
                    } else if needed(&tool) > 0 && !a.stage_has_input() && !a.waiting_for_reference()
                        && !(needed(&tool) == usize::MAX && a.xy.len() >= 2)
                    {
                        a.point(b, d.input);
                    } else {
                        a.enter_size(b);
                    }
                }
                if before != b.ops.len() && a.tool != "@select" {
                    a.choose("@select");
                    a.picks.clear();
                }
            }
        }
    }
    pub(super) fn resize(
        &mut self,
        size: Vec2,
        z: &mut f32,
        pan: &mut Vec2,
        face: Option<&FaceDraft>,
    ) -> bool {
        if size.x < 50. || size.y < 50. {
            return false;
        }
        let fit = self.fit_pending;
        self.view_size = size;
        self.fit_pending = false;
        if fit && (!self.scene.lines.is_empty() || face.is_some()) {
            self.fit(z, pan, face)
        }
        self.focus_condition(z, pan);
        fit
    }
    pub(super) fn zoom_fit(&self, z: &mut f32, pan: &mut Vec2, face: Option<&FaceDraft>) {
        self.fit(z, pan, face)
    }
}
fn roles(k: &str) -> &'static [&'static str] {
    match k {
        "line" | "line.midpoint" => &["length", "angle"],
        "rectangle.three_point" => &["length", "angle", "width"],
        "rectangle.two_point" | "rectangle.center" | "rectangle.rounded" => &["width", "height"],
        "circle.center" | "circle.two_point" | "circle.three_point" => &["diameter", "radius"],
        "arc.center_point" | "arc.three_point" => &["radius", "diameter", "sweep"],
        "ellipse" => &["major_radius", "minor_radius"],
        "slot.center_to_center"
        | "slot.overall"
        | "slot.center_point"
        | "rectangle.edge_center" => &["length", "width"],
        "slot.arc_center" => &["radius", "sweep", "width"],
        "slot.arc_three_point" => &["width"],
        "polygon.inscribed" | "polygon.circumscribed" => &["radius"],
        "polygon.edge" => &["radius", "length"],
        _ => &[],
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Link {
    // Sketch links use the persistent model ID and curve ID. Body row
    // remapping, visibility and tessellation indices do not identify them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sketch_curve: Option<String>,
    // Older projects index the hidden-line drawing, not the model edge list.
    #[serde(default)]
    model_edge: bool,
    #[serde(default)]
    source_id: u64,
    #[serde(default)]
    frozen: bool,
    #[serde(default)]
    level: Option<f64>,
    source: usize,
    edge: usize,
    count: usize,
    op: usize,
}
impl Studio2 {
    // Model edges enter the solver as ordinary editable curves. Recover their
    // display role from each grouped command, including after a partial detach.
    fn mark_projections(&mut self, b: &Book) {
        if b.links.is_empty() {
            return;
        }
        let Some(s) = self.session.as_ref() else {
            return;
        };
        let Some(active) = s.active_sketch else {
            return;
        };
        let Ok(sk) = s.doc.sketch(active) else { return };
        let curves: std::collections::BTreeSet<_> = sk.curves.iter().map(|c| &c.id).collect();
        let linked: std::collections::BTreeSet<_> = b.links.iter().map(|l| l.op).collect();
        let mut ids = std::collections::BTreeSet::new();
        let mut unresolved = linked.clone();
        for a in b.actions.iter().filter(|a| !a.suppressed) {
            let ops = a.start..a.start + a.count;
            if linked.range(ops.clone()).next().is_none() {
                continue;
            }
            let segments = |i: usize| match &b.ops[i] {
                (k, v) if k == "line" => v["points"]
                    .as_array()
                    .map_or(0, |p| p.len().saturating_sub(1)),
                _ => 1,
            };
            let mut created = a.created.iter().filter(|id| curves.contains(id));
            // An individually deleted curve must not shift a link onto its neighbour.
            if created.clone().count() != ops.clone().map(segments).sum::<usize>() {
                continue;
            }
            for i in ops {
                let active = unresolved.remove(&i);
                for id in created.by_ref().take(segments(i)) {
                    if active {
                        ids.insert(id.clone());
                    }
                }
            }
        }
        // Old projects and partially deleted groups need the original operation
        // boundaries. Never assign a surviving neighbour by its current position.
        if !unresolved.is_empty()
            && let Ok(original) = b.projection_ids(&unresolved)
        {
            ids.extend(original);
        }
        for line in &mut self.scene.lines {
            line.projected |= ids.contains(&line.id);
        }
        if self.scene.view.hide_projected {
            self.scene.lines.retain(|l| !l.projected);
        }
    }
    fn reset_projection_preview(&mut self) {
        self.projection_picker = None;
        self.projections.clear();
        self.projected_from = None;
        self.report.clear();
    }

    fn confirm_projection(&mut self, b:&mut Book) {
        if self.projection_picker.is_some() {
            self.commit_picks(b, false);
            return;
        }
        if self.projections.is_empty() {
            if self.report.is_empty(){ self.report="Нет рёбер для проецирования".into(); }
            return;
        }
        self.insert_projection(b,(0..self.projections.len()).collect());
    }

    fn insert_projection(&mut self, b: &mut Book, mut indices: Vec<usize>) {
        let level = (self.tool == "@intersect").then_some(self.level);
        let model_edge = self.tool == "@project";
        if self.associative
            && let Some(source) = self.projected_from
        {
            // The same edge may occur both in a single pick and in "project all".
            // Separate bodies, section levels and independent copies stay distinct.
            let mut used = std::collections::BTreeSet::new();
            for link in b.links.iter().filter(|l| l.sketch_curve.is_none()) {
                let same_source = if self.source_id != 0 && link.source_id != 0 {
                    self.source_id == link.source_id
                } else {
                    source == link.source
                };
                if !same_source || link.level != level || link.source == usize::MAX {
                    continue;
                }
                if !link.frozen
                    || self.projections.get(link.edge).is_some_and(|path| {
                        b.ops.get(link.op) == Some(&Self::project_op(path, self.guide))
                    })
                {
                    used.insert(link.edge);
                }
            }
            indices.retain(|&edge| used.insert(edge));
            if indices.is_empty() {
                self.report = "Выбранные рёбра уже спроецированы".into();
                return;
            }
        }
        let start = b.ops.len();
        let ops = indices
            .iter()
            .map(|&i| Self::project_op(&self.projections[i], self.guide))
            .collect();
        if let Err(e) = self.run(b, ops) {
            self.report = e.to_string();
            return;
        }
        if self.associative
            && let Some(source) = self.projected_from
        {
            for (j, edge) in indices.into_iter().enumerate() {
                b.links.push(Link {
                    sketch_curve: None,
                    model_edge,
                    source_id: self.source_id,
                    frozen: false,
                    level,
                    source,
                    edge,
                    count: self.projections.len(),
                    op: start + j,
                })
            }
            self.mark_projections(b);
            self.cache = Some(b.clone());
        }
    }
}
impl Profile {
    pub(super) fn ready(&self, done: &[bool]) -> Result<bool> {
        for f in &self.features {
            if f.pull.as_ref().and_then(|p| p.source).is_none() && !f.profile().ready(done)? {
                return Ok(false);
            }
        }
        if self.shared.is_some() {
            return Ok(true);
        }
        if let Some(i) = self
            .book
            .as_ref()
            .and_then(|b| b.reference.as_ref()?.source)
            && !done.get(i).copied().ok_or("Не найдено опорное тело")?
        {
            return Ok(false);
        }
        for l in self
            .book
            .iter()
            .flat_map(|b| &b.links)
            .filter(|l| !l.frozen && l.sketch_curve.is_none())
        {
            if !done
                .get(l.source)
                .copied()
                .ok_or("Источник проекции не найден")?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
    pub(super) fn remap_body_positions(&mut self, map: &[usize]) -> Result<bool> {
        let mut changed = false;
        let mut apply = |id: &mut usize| -> Result<()> {
            let next = *map.get(*id).ok_or("Потеряна ссылка на компонент")?;
            changed |= *id != next;
            *id = next;
            Ok(())
        };
        for m in &mut self.component.mates {
            apply(&mut m.target)?;
        }
        if let Some(b) = &mut self.book {
            if let Some(j) = b.reference.as_mut().and_then(|r| r.source.as_mut()) {
                apply(j)?;
            }
            for link in b.links.iter_mut().filter(|l| l.sketch_curve.is_none()) {
                if link.frozen && link.source == usize::MAX {
                    continue;
                }
                apply(&mut link.source)?;
            }
        }
        for f in &mut self.features {
            let mut p = f.profile();
            if p.remap_body_positions(map)? {
                f.book = p.book;
                changed = true;
            }
        }
        Ok(changed)
    }
    pub(super) fn shift_links(&mut self, i: usize) -> Result<bool> {
        let mut changed = false;
        if let Some(j) = self
            .book
            .as_mut()
            .and_then(|b| b.reference.as_mut()?.source.as_mut())
        {
            if *j == i {
                return Err("Отсоедините опорное тело Base".into());
            }
            if *j > i {
                *j -= 1;
                changed = true
            }
        }
        for f in &mut self.features {
            let mut p = f.profile();
            if p.shift_links(i)? {
                f.book = p.book;
                changed = true
            }
        }
        for link in self.book.iter_mut().flat_map(|b| &mut b.links)
            .filter(|l| l.sketch_curve.is_none()) {
            if link.frozen && link.source == i {
                link.source = usize::MAX;
                changed = true;
                continue;
            }
            if link.source == i {
                return Err("Сначала разорвите связи проекции с этим телом".into());
            }
            if link.source != usize::MAX && link.source > i {
                link.source -= 1;
                changed = true
            }
        }
        Ok(changed)
    }
    pub(super) fn update_links(&mut self, doc: &Document) -> Result<bool> {
        let mut next = self.clone();
        let changed = next.update_links_inner(doc, self.shared.is_none())?;
        if changed {
            *self = next;
        }
        Ok(changed)
    }
    fn update_links_inner(&mut self, doc: &Document, own_sketch: bool) -> Result<bool> {
        let frame = self.sketch_frame();
        let mut changed = false;
        let n = self.active_counts()?.0;
        for f in &mut self.features[..n] {
            let mut p = f.profile();
            p.mount = Some(f.frame);
            p.component.pose = self.component.pose;
            if p.update_links_inner(doc, f.pull.as_ref().and_then(|v| v.source).is_none()).map_err(|e|binding::locate(e,[self.model_id,f.id]))? {
                f.book = p.book;
                changed = true
            }
        }
        // All projections of an inherited journal were already resolved in
        // the source frame. Replaying in a consumer frame moves their edges.
        if !own_sketch {
            return Ok(changed);
        }
        let Some(b) = &mut self.book else {
            return Ok(changed);
        };
        changed |= b.update_source(doc)?;
        if let Some(reference) = &mut b.reference
            && let Some(i) = reference.source
        {
            let part = doc.parts.get(i).ok_or("Нет опорного тела")?;
            if reference.source_id != 0 && reference.source_id != part.spec.model_id {
                return Err("Изменился идентификатор опорного тела".into());
            }
            let step = part.step()?;
            if step != &*reference.step {
                reference.step = step.clone().into();
                changed = true
            }
        }
        let world = self.component.pose.compose(assembly::Pose::from_frame(frame)).frame();
        changed |= b.update_sketch_projections(doc, &preview3d::canvas_frame(world, b.frame, self.offset))?;
        let frame = preview3d::canvas_frame(frame, b.frame, self.offset);
        let mut sources = std::collections::BTreeMap::new();
        for (index,l) in b.links.iter_mut().enumerate().filter(|(_,l)| !l.frozen && l.sketch_curve.is_none()) {
            if l.source_id != 0
                && doc
                    .parts
                    .get(l.source)
                    .is_none_or(|p| p.spec.model_id != l.source_id)
            {
                return Err("Изменился идентификатор источника проекции".into());
            }
            let key = (l.source, l.level.map(f64::to_bits), l.model_edge, l.count);
            if let std::collections::btree_map::Entry::Vacant(e) = sources.entry(key) {
                if l.model_edge {
                    let paths = projection::linked_paths(doc, l.source, &frame, Some(l.count))?;
                    e.insert((paths, references::Matches::default()));
                } else {
                    let mut a = Studio2::new(Tool::Poly);
                    a.source = l.source;
                    if let Some(h) = l.level {
                        a.choose("@intersect");
                        a.level = h
                    }
                    a.project(doc, self.plane, None)?;
                    e.insert((a.projections, references::Matches::default()));
                }
            }
            let (paths, matches) = sources
                .get_mut(&key)
                .ok_or("Нет проекции")?;
            let op = b.ops.get_mut(l.op).ok_or("Повреждена ссылка проекции")?;
            changed |= matches.rebind(l, op, paths).map_err(|e|{
                if l.model_edge {
                    binding::mark(binding::Slot::Projection(index,doc.parts[l.source].spec.model_id),e)
                }else{e}
            })?;
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fresh() -> (Studio2, Book) {
        let mut a = Studio2::new(Tool::Poly);
        let b = Book::default();
        a.refresh(&b).unwrap();
        (a, b)
    }
    fn push(a: &mut Studio2, b: &mut Book, key: &str, v: V) {
        a.run(b, vec![(key.into(), v)])
            .unwrap_or_else(|e| panic!("{key} · {e}"));
    }
    fn shape(a: &mut Studio2, b: &mut Book, k: &str, p: &[Pt]) {
        a.choose(k);
        a.xy = p.to_vec();
        let before = b.ops.len();
        a.apply(b);
        assert!(b.ops.len() > before, "{k} · {}", a.report)
    }
    #[test]
    fn holes_and_reload() {
        let (mut a, mut b) = fresh();
        shape(
            &mut a,
            &mut b,
            "rectangle.two_point",
            &[[-25., -20.], [25., 20.]],
        );
        shape(&mut a, &mut b, "circle.center", &[[0., 0.], [5., 0.]]);
        assert_eq!(a.scene.areas.len(), 2);
        b.region = a.scene.areas.iter().position(|&x| x > 1000.).unwrap();
        let p = Profile {
            book: Some(b),
            depth: 6.,
            ..Default::default()
        };
        let saved = serde_json::to_string(&p).unwrap();
        let restored: Profile = serde_json::from_str(&saved).unwrap();
        let part = restored.make().unwrap();
        assert!((part.volume - (2000. - 25. * std::f64::consts::PI) * 6.).abs() < 1e-4);
        assert!(part.step().unwrap().contains("CYLINDRICAL_SURFACE"));
    }
    #[test]
    fn expressions_and_undo() {
        let (mut a, mut b) = fresh();
        push(
            &mut a,
            &mut b,
            "parameters.add",
            json!({"name":"Width","expression":"40 mm"}),
        );
        a.choose("rectangle.two_point");
        a.dims = ["Width".into(), "Width / 2".into(), "".into()];
        a.xy = vec![[1., 1.], [32., 16.]];
        a.apply(&mut b);
        assert_eq!(b.ops.len(), 2, "{}", a.report);
        assert!((a.scene.areas[0] - 800.).abs() < 0.01);
        let old = b.clone();
        push(
            &mut a,
            &mut b,
            "parameters.change",
            json!({"name":"Width","expression":"60 mm"}),
        );
        assert!((a.scene.areas[0] - 1800.).abs() < 0.01);
        a.refresh(&old).unwrap();
        assert!((a.scene.areas[0] - 800.).abs() < 0.01);
        assert!(
            a.run(
                &mut b,
                vec![("offset".into(), json!({"curves":["missing"],"distance":5}))]
            )
            .is_err()
        );
        assert_eq!(b.ops.len(), 3);
        assert!((a.scene.areas[0] - 1800.).abs() < 0.01);
    }
    #[test]
    fn figures() {
        for (k, p) in [
            ("point", vec![[2., 2.]]),
            ("line", vec![[0., 1.], [30., 20.]]),
            ("line.midpoint", vec![[0., 1.], [30., 20.]]),
            ("rectangle.center", vec![[1., 1.], [30., 20.]]),
            (
                "rectangle.edge_center",
                vec![[1., 1.], [30., 20.], [0., 12.]],
            ),
            ("rectangle.rounded", vec![[1., 1.], [30., 20.]]),
            (
                "rectangle.three_point",
                vec![[1., 1.], [31., 1.], [30., 20.]],
            ),
            ("polygon.inscribed", vec![[1., 1.], [31., 1.]]),
            ("polygon.circumscribed", vec![[1., 1.], [31., 1.]]),
            ("polygon.edge", vec![[1., 1.], [31., 1.]]),
            ("circle.two_point", vec![[1., 1.], [31., 1.]]),
            ("circle.three_point", vec![[1., 1.], [31., 1.], [15., 10.]]),
            ("arc.center_point", vec![[1., 1.], [31., 1.], [1., 31.]]),
            ("arc.three_point", vec![[1., 1.], [31., 1.], [15., 10.]]),
            ("ellipse", vec![[1., 1.], [31., 1.], [1., 10.]]),
            ("conic", vec![[1., 1.], [31., 1.], [1., 10.]]),
            (
                "slot.center_to_center",
                vec![[1., 1.], [31., 1.], [16., 3.5]],
            ),
            ("slot.overall", vec![[1., 1.], [31., 1.], [16., 3.5]]),
            ("slot.center_point", vec![[1., 1.], [31., 1.], [16., 3.5]]),
            (
                "slot.arc_center",
                vec![[1., 1.], [31., 1.], [1., 31.], [1., 33.5]],
            ),
            (
                "slot.arc_three_point",
                vec![[1., 1.], [31., 1.], [1., 31.], [1., 33.5]],
            ),
            ("spline.fit_point", vec![[1., 1.], [31., 1.], [1., 31.]]),
            ("spline.control_point", vec![[1., 1.], [31., 1.], [1., 31.]]),
            (
                "spline.control_point_5",
                vec![[1., 1.], [31., 1.], [1., 31.]],
            ),
            ("text", vec![[1., 1.]]),
        ] {
            let (mut a, mut b) = fresh();
            shape(&mut a, &mut b, k, &p);
            assert!(!a.scene.lines.is_empty() || k == "point", "{k}");
        }
    }
    #[test]
    fn modify_and_relations() {
        for k in [
            "fillet",
            "chamfer.equal_distance",
            "chamfer.two_distance",
            "chamfer.distance_angle",
            "offset",
            "pattern.rectangular",
            "pattern.circular",
            "mirror",
            "move",
            "scale",
            "construction",
            "point.divide",
            "constraint.fix",
        ] {
            let (mut a, mut b) = fresh();
            shape(
                &mut a,
                &mut b,
                "rectangle.two_point",
                &[[10., 10.], [60., 40.]],
            );
            let lines: Vec<_> = a.scene.lines.iter().map(|x| x.id.clone()).collect();
            a.choose(k);
            a.picks = if k.starts_with("chamfer") || k == "fillet" {
                lines[..2].to_vec()
            } else {
                vec![lines[0].clone()]
            };
            if k == "mirror" {
                a.pick_axis("x")
            } else if k == "move" {
                a.set_expression("dx", "5".into());
            } else if k == "pattern.circular" {
                a.pick_center(Some("origin"), [0.; 2]);
            }
            a.apply(&mut b);
            assert_eq!(b.ops.len(), 2, "{k} · {}", a.report);
        }
    }
    #[test]
    fn link_changes_and_cycle() {
        let base = |x| {
            Profile {
                tool: Tool::Rect,
                points: vec![[2., 3.], [x, 25.]],
                ..Default::default()
            }
            .make()
            .unwrap()
        };
        let mut doc = Document::default();
        doc.parts.push(Rc::new(base(45.)));
        let (mut a, mut b) = fresh();
        a.project(&doc, 0, None).unwrap();
        assert_eq!(a.projections.len(), 4);
        a.insert_projection(&mut b, (0..4).collect());
        assert_eq!(b.links.len(), 4, "{}", a.report);
        let child = Profile {
            book: Some(b),
            depth: 1.,
            ..Default::default()
        };
        doc.parts.push(Rc::new(child.make().unwrap()));
        doc.solve().unwrap();
        doc.parts[0] = Rc::new(base(50.));
        doc.solve().unwrap();
        assert!((doc.parts[1].volume - 48. * 22.).abs() < 0.001);
        assert!(doc.unlink(0).is_err());
        let mut p = doc.parts[1].spec.clone();
        p.book.as_mut().unwrap().links[0].source = 1;
        doc.parts[1] = Rc::new(p.make().unwrap());
        assert!(doc.solve().is_err());
    }
    #[test]
    fn failed_rebuild_is_atomic_for_all_links() {
        let base = |x| {
            Profile {
                tool: Tool::Rect,
                points: vec![[2., 3.], [x, 25.]],
                ..Default::default()
            }
            .make()
            .unwrap()
        };
        let mut doc = Document::default();
        doc.parts.push(Rc::new(base(45.)));
        let (mut a, mut b) = fresh();
        a.project(&doc, 0, None).unwrap();
        a.insert_projection(&mut b, (0..4).collect());
        b.links.last_mut().unwrap().edge = usize::MAX;
        let mut spec = Profile {
            book: Some(b.clone()),
            ..Default::default()
        };
        doc.parts[0] = Rc::new(base(50.));
        assert!(spec.update_links(&doc).is_err());
        assert!(spec.book.as_ref() == Some(&b));
    }
    #[test]
    fn disallow_io_in_project() {
        let (mut a, mut b) = fresh();
        for k in [
            "file.open",
            "export_svg",
            "insert_dxf",
            "insert_svg",
            "export_dxf",
            "parameters.import",
        ] {
            assert!(
                a.run(&mut b, vec![(k.into(), json!({"path":"x"}))])
                    .is_err()
            )
        }
        assert!(b.ops.is_empty())
    }
}
fn spatial(k: &str) -> bool {
    k.contains("3d") || matches!(k, "constraint.along_axis" | "constraint.on_plane")
}
pub(super) fn unsafe_input(v: &V) -> bool {
    match v {
        V::Object(m) => m.iter().any(|(key, value)| {
            matches!(key.as_str(), "path" | "font" | "file" | "url") || unsafe_input(value)
        }),
        V::Array(a) => a.iter().any(unsafe_input),
        _ => false,
    }
}
impl Studio2 {
    fn import(&mut self, b: &mut Book) -> Result<()> {
        let path = std::path::Path::new(self.filename.trim());
        let key = match path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "svg" => "insert_svg",
            "dxf" => "insert_dxf",
            "dat" => "insert_airfoil",
            _ => return Err("Нужен SVG, текстовый DXF или DAT".into()),
        };
        let text = exchange::read_input(path)?;
        if text.trim().is_empty() {
            return Err("Пустой файл".into());
        }
        if text.contains("SOLIDARCAD_VIEW") {
            return Err("Это иллюстрация. Для вставки используйте экспорт геометрии".into());
        }
        self.run(b, vec![(key.into(), self.exchange.import_args(key, text)?)])
    }
    fn export(&mut self) -> Result<()> {
        let path = std::path::Path::new(self.filename.trim());
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "svg" | "dxf") {
            return Err("Задайте расширение .svg или .dxf".into());
        }
        let path = path.to_owned();
        if self.exchange.mode == 3 {
            return self.project_wires(&path, &ext);
        }
        if self.exchange.mode == 2 {
            return self.export_view(&path, &ext);
        }
        if self.exchange.mode == 1 {
            return self.export_regions(&path, &ext);
        }
        let mut clean = self.session.as_ref().ok_or("Нет эскиза")?.scratch();
        let id = clean.active_sketch.ok_or("Нет эскиза")?;
        let sk = std::sync::Arc::make_mut(&mut clean.doc).sketch_mut(id)?;

        // A centerline has construction=false. Never let a profile export turn it into a cut.
        for c in &mut sk.curves {
            if c.centerline || c.infinite {
                c.centerline = false;
                c.construction = true;
            }
        }
        if !sk.curves.iter().any(|c| !c.construction) {
            return Err("Нет основных плоских кривых для экспорта".into());
        }
        let mut flat = sk.clone();
        flat.curves.retain(|c| !c.construction);
        if ext == "svg"
            && let Some((lo, hi)) = flat.bounds()
            && (hi.x == lo.x || hi.y == lo.y)
        {
            let mut paths = Vec::new();
            for curve in &flat.curves {
                let sketch::CurveKind::Line { a, b } = curve.kind else {
                    return Err("Вырожденная кривая SVG".into());
                };
                let a = flat.point(a).ok_or("Нет начала")?;
                let b = flat.point(b).ok_or("Нет конца")?;
                paths.push(vec![[a.x, a.y], [b.x, b.y]]);
            }
            return self.write_paths(&path, &ext, paths);
        }
        let center = flat
            .bounds()
            .map(|(a, b)| [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5]);
        clean.refresh();
        let v = clean.execute(
            &format!("sketch.export_{ext}"),
            &self.exchange.export_args(&ext),
        )?;
        #[cfg(test)]
        audit::executed(&format!("sketch.export_{ext}"));
        let text = v[&ext]
            .as_str()
            .or_else(|| v["exported"][&ext].as_str())
            .ok_or("Пустой результат")?;
        let mut data = text.to_owned();
        if ext == "svg" {
            data = self.exchange.svg_sheet(data)?;
        }
        if ext == "svg"
            && let Some(pt) = center
        {
            data = data.replacen(
                "<svg ",
                &format!(
                    "<svg data-solidarcad-center='{}' ",
                    serde_json::to_string(&pt)?
                ),
                1,
            );
        }
        if data.trim().is_empty() {
            return Err("Пустой результат".into());
        }
        project::write_file(&path, data.as_bytes(), false)?;
        Ok(())
    }
}
pub(crate) fn export_choice(input: &str, selector: &str, mode: &str, target: &str) -> Result<()> {
    let doc = File::load(input)?;
    let (kind, index) = selector
        .split_once(':')
        .ok_or("Выберите body:N или sketch:N")?;
    let i = index
        .parse::<usize>()?
        .checked_sub(1)
        .ok_or("Нумерация с 1")?;
    let p = match kind {
        "body" => doc.parts.get(i).map(|p| &p.spec),
        "sketch" => doc.sketches.get(i),
        _ => None,
    }
    .ok_or("Объект не найден")?;
    let mut a = Studio2::new(Tool::Poly);
    a.refresh(p.book.as_ref().ok_or("Нужен эскиз с журналом")?)?;
    a.exchange.mode = match mode {
        "geometry" => 0,
        "selected" => 1,
        "view" => 2,
        "xy" | "xz" | "yz" => {
            a.exchange.plane = match mode {
                "xz" => 1,
                "yz" => 2,
                _ => 0,
            };
            3
        }
        _ => return Err("Режим geometry, selected, view, xy, xz или yz".into()),
    };
    a.filename = target.into();
    a.export()
}
pub(super) fn batch(p: &Profile, target: &str) -> Result<()> {
    let mut a = Studio2::new(Tool::Poly);
    a.refresh(p.book.as_ref().ok_or("Откройте эскиз в новом редакторе")?)?;
    a.filename = target.into();
    a.export()
}
impl Draft {
    pub(super) fn upgrade(&mut self) -> Result<()> {
        use constraints::Mode::*;
        let s = &self.spec;
        if s.book.is_some() || !self.closed || s.points.len() < 2 {
            return Ok(());
        }
        let mut b = Book::default();
        let mut a = Studio2::new(s.tool);
        let p = &s.points;
        let op = match s.tool {
            Tool::Circle => (
                "circle.center",
                json!({"center":p[0],"radius":dist(p[0],p[1]),"connect":false}),
            ),
            Tool::Rect => (
                "rectangle.two_point",
                json!({"p0":p[0],"p1":p[1],"connect":false}),
            ),
            Tool::Poly => ("line", json!({"points":p,"closed":true,"connect":false})),
        };
        a.run(&mut b, vec![(op.0.into(), op.1)])?;
        let ids = a
            .scene
            .lines
            .iter()
            .filter(|l| !l.guide)
            .map(|l| l.id.clone())
            .collect::<Vec<_>>();
        let point = |i: usize| -> Result<String> {
            if s.tool == Tool::Circle && i == 1 {
                return Err(
                    "Для периферийной точки старой окружности доступен исходный редактор".into(),
                );
            }
            a.scene
                .points
                .iter()
                .filter(|x| x.0 != "origin")
                .find(|x| dist(x.1, p[i]) < 1e-6)
                .map(|x| x.0.clone())
                .ok_or("Не найдена точка ограничения".into())
        };
        let mut ops = vec![];
        for r in &s.rules {
            let (i, j) = (r.a, r.b);
            if i >= p.len() || j >= p.len() {
                return Err("Проверьте ограничения".into());
            }
            let (k, v) = match r.mode {
                Fix => ("constraint.fix", json!({"entity":point(i)?,"fixed":true})),
                Horizontal | Vertical => (
                    if r.mode == Horizontal {
                        "constraint.horizontal"
                    } else {
                        "constraint.vertical"
                    },
                    json!({"points":[point(i)?,point(j)?]}),
                ),
                Dx | Dy | Distance => {
                    let (kind, entities) = if s.tool == Tool::Circle && r.mode == Distance {
                        ("radius", vec![ids.first().ok_or("Нет окружности")?.clone()])
                    } else {
                        (
                            match r.mode {
                                Dx => "distance_x",
                                Dy => "distance_y",
                                _ => "distance",
                            },
                            vec![point(i)?, point(j)?],
                        )
                    };
                    (
                        "dimension",
                        json!({"entities":entities,"type":kind,"value":r.value[0].abs()}),
                    )
                }
                Parallel | Perpendicular | Equal => (
                    match r.mode {
                        Parallel => "constraint.parallel",
                        Equal => "constraint.equal",
                        _ => "constraint.perpendicular",
                    },
                    json!({"a":ids.get(i).ok_or("Нет стороны")?,"b":ids.get(j).ok_or("Нет стороны")?}),
                ),
            };
            ops.push((k.into(), v))
        }
        if !ops.is_empty() {
            a.run(&mut b, ops)?
        }
        if a.scene.areas.len() != 1 {
            return Err("Не удалось перенести область".into());
        }
        let area = if s.tool == Tool::Circle {
            std::f64::consts::PI * dist(p[0], p[1]).powi(2)
        } else {
            let path = s.outline();
            path.iter()
                .zip(path.iter().cycle().skip(1))
                .map(|(x, y)| x[0] * y[1] - x[1] * y[0])
                .sum::<f64>()
                .abs()
                * 0.5
        };
        if (area - a.scene.areas[0]).abs() > 1e-6 * area.max(1.) {
            return Err("При переносе изменилась площадь".into());
        }
        let profile = &a.scene.profiles[0];
        let exact = if s.tool == Tool::Circle {
            let c = profile.centroid;
            dist([c.x, c.y], p[0]) < 1e-6
        } else {
            // Compare individual segments, not just extrema. A reflection may
            // have exactly the old area and even the same bounding rectangle.
            let outline = s.outline();
            outline.len()==a.scene.lines.len() && outline.iter().zip(outline.iter().cycle().skip(1)).all(|(&x,&y)|{
                a.scene.lines.iter().any(|l|matches!(l.path.as_slice(),[a,b] if (dist(x,*a)<1e-6 && dist(y,*b)<1e-6)||(dist(x,*b)<1e-6 && dist(y,*a)<1e-6)))
            })
        };
        if !exact || !profile.region.holes.is_empty() {
            return Err("После переноса не совпали координаты исходного контура".into());
        }
        let (old, _) = s
            .freedom()
            .ok_or("Не удалось проверить исходные ограничения")?;
        // A legacy circle used two points. The azimuth of the second point
        // does not change the circle and has no counterpart in centre/radius.
        let expected = old.saturating_sub(usize::from(s.tool == Tool::Circle));
        if let Some(report) = &a.scene.solution
            && report.shown_dof() != expected
        {
            return Err(format!(
                "Степени свободы изменились с {expected} до {}. Оставлен исходный эскиз",
                report.shown_dof()
            )
            .into());
        }
        self.spec.book = Some(b);
        self.spec.points.clear();
        self.spec.rules.clear();
        self.spec.tool = Tool::Poly;
        a.choose("@select");
        self.studio = Some(Box::new(a));
        self.track(false);
        Ok(())
    }
}
fn boundary(p: &sketch::Profile) -> Vec<String> {
    let mut key = p.outer_curves.clone();
    key.sort();
    key
}
impl Studio2 {
    fn dimensions(
        &mut self,
        ui: &mut Ui,
        paint: &Painter,
        b: &mut Book,
        z: f32,
        o: Pos2,
    ) -> Vec<String> {
        let mut ids = Vec::new();
        let mut change = None;
        let mut clicked = None;
        let inserting = self.accepts_dimension_reference();
        let mut captions = Vec::new();
        let screen = |x: f64, y: f64| o + vec2(x as f32, -y as f32) * z;
        let px = 1. / z as f64;
        if let Some(s) = self.session.as_ref()
            && let Some(id) = s.active_sketch
            && let Some(ss) = s.model.state().sketch(id)
            && let Some(first) = ss.sketch.points.first()
        {
            for c in &ss.sketch.constraints {
                let Some(f) = sketch::dim_frame_at(&ss.sketch, &c.kind, c.text) else {
                    continue;
                };
                let n = c.param.as_ref().or(c.driven_param.as_ref());
                let expr = n.and_then(|n| {
                    self.scene
                        .params
                        .iter()
                        .find(|p| &p.0 == n)
                        .map(|p| p.1.as_str())
                });
                let Some(text) = display::dim_label(c, self.dim_precision, self.dim_stack) else {
                    continue;
                };
                let mut half = first.pos;
                let size = paint
                    .layout_no_wrap(text.clone(), FontId::proportional(14.), ui.colors().ink)
                    .size()
                    + vec2(12., 7.);
                half.x = px * size.x as f64 / 2.;
                half.y = px * size.y as f64 / 2.;
                let mut layout = sketch::dim_layout(&f, c.text, px, half);
                ids.push(c.id.clone());
                let area = display::place_dimension(
                    Rect::from_center_size(screen(layout.text.x, layout.text.y), size),
                    paint.clip_rect(),
                    &self.palette.labels,
                );
                let mut pos = area.center();
                let hint = if c.driven {
                    "Справочный размер · только чтение".into()
                } else if inserting {
                    format!("Вставить в формулу · {}", n.map_or("", String::as_str))
                } else {
                    format!(
                        "{} = {} · двойной щелчок для изменения",
                        n.map_or("", String::as_str),
                        expr.unwrap_or("")
                    )
                };
                let res = ui
                    .interact(
                        area,
                        ui.id().with(("sk_dim", &c.id)),
                        if self.filters[2] && inserting {
                            Sense::click()
                        } else if self.filters[2] {
                            Sense::click_and_drag()
                        } else {
                            Sense::hover()
                        },
                    )
                    .on_hover_text(hint);
                if (res.dragged() || res.drag_stopped())
                    && let Some(p) = res.interact_pointer_pos()
                {
                    pos = p;
                }
                let mut at = first.pos;
                at.x = (pos.x - o.x) as f64 * px;
                at.y = (o.y - pos.y) as f64 * px;
                layout = sketch::dim_layout(&f, Some(sketch::encode_text(&f, at)), px, half);
                let col = if res.hovered() {
                    ui.colors().accent
                } else if c.driven {
                    ui.colors().muted
                } else {
                    ui.colors().pair(Color32::from_rgb(49, 99, 193), Color32::from_rgb(149, 199, 255))
                };
                if !display::radial_leader(paint,&f,o,z,Rect::from_center_size(pos,area.size()),col){
                    for path in layout.lines {
                        if path.len() > 1 {
                            paint.add(Shape::line(
                                path.iter().map(|q| screen(q.x, q.y)).collect(),
                                Stroke::new(1.1, col),
                            ));
                        }
                    }
                    for (at, d) in layout.arrows {
                        let tip = screen(at.x, at.y);
                        let v = vec2(d.x as f32, -d.y as f32);
                        let normal = vec2(-v.y, v.x);
                        paint.add(Shape::convex_polygon(
                            vec![
                                tip,
                                tip - v * 9. + normal * 2.6,
                                tip - v * 9. - normal * 2.6,
                            ],
                            col,
                            Stroke::NONE,
                        ));
                    }
                }
                if res.clicked() {
                    clicked = Some((c.id.clone(), res.double_clicked()));
                }
                let mut center = pos;
                if (res.dragged() || res.drag_stopped())
                    && let Some(q) = res.interact_pointer_pos()
                {
                    center = q;
                    if res.drag_stopped() {
                        change = Some((
                            "dimension_text",
                            json!({"dimension":c.id,"at":[(q.x-o.x)/z,(o.y-q.y)/z]}),
                        ))
                    }
                }
                self.palette
                    .labels
                    .push(Rect::from_center_size(center, area.size()).expand(3.));
                captions.push((Rect::from_center_size(center, area.size()), text, col));
            }
        }
        if !self.scene.xyz.is_empty() {
            self.wire_labels(ui, paint, z, o, &mut clicked);
        }
        if let Some((id, double)) = clicked {
            self.click_dimension(ui.ctx(), id, double);
        }
        // Extension lines of subsequent dimensions must not cross earlier text.
        for (area, text, col) in captions {
            paint.rect_filled(area, 3., ui.colors().panel);
            paint.text(
                area.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(14.),
                col,
            );
        }
        let mut close = false;
        if let Some((n, v)) = &mut self.editing {
            // Start over the palette so the source dimensions remain clickable
            // on a short canvas and at high display scaling.
            Window::new("Управляющий размер")
                .default_pos(pos2(ui.ctx().screen_rect().right() - 248., paint.clip_rect().top() + 8.))
                .default_size(vec2(216., 174.))
                .max_width(216.)
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(n.as_str());
                        if let Some(s) = &self.session {
                            ui.label(dimension_input::preview(&s.doc, n, v));
                        }
                    });
                    ui.small("Щёлкните размер, введите + и выберите второй.");
                    if !self.report.is_empty() {
                        ui.colored_label(ui.colors().error, diagnostics::message(&self.report));
                    }
                    let r = ui.add(
                        TextEdit::singleline(v)
                            .id(dimension_input::field(n))
                            .desired_width(210.)
                            .char_limit(4096),
                    );
                    if r.changed() && !self.report.is_empty() {
                        self.report.clear();
                        self.conflicts.clear();
                        self.feedback = Default::default();
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Перестроить").clicked()
                            || r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            change = Some((
                                "parameters.change",
                                json!({"name":n,"expression":parameters::decimal(v)}),
                            ));
                            close = true
                        }
                        if ui.button("Отмена").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true
                        }
                    });
                });
        }
        if let Some((k, v)) = change
            && let Err(e) = self.run(b, vec![(k.into(), v)])
        {
            self.report = e.to_string();
            close = false;
        }
        if close {
            self.editing = None;
            self.report.clear();
            self.conflicts.clear();
            self.feedback = Default::default();
        }
        ids
    }
}
impl Editor {
    pub(crate) fn open_first_sketch(&mut self) {
        if let Some(i) = self.doc.selected {
            self.edit(Some(i), Tool::Poly)
        } else if !self.doc.sketches.is_empty() {
            self.edit_saved_sketch(0);
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Reference {
    #[serde(default)]
    source_id: u64,
    source: Option<usize>,
    step: StepData,
}
#[cfg(test)]
mod coverage {
    use super::*;
    fn run(a: &mut Studio2, b: &mut Book, k: &str, v: V) {
        a.run(b, vec![(k.to_string(), v.clone())])
            .unwrap_or_else(|e| panic!("{k}: {v}: {e}"))
    }
    #[test]
    fn sketch_files() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/");
        let doc = File::load(&format!("{root}sketcher.sldrcad")).unwrap();
        let pi = std::f64::consts::PI;
        let expected = 8. * (6000. - (4. - pi) * 64. - 32. * pi - 240. - 25. * pi);
        assert!(
            (doc.parts[0].volume - expected).abs() < 0.01,
            "{}",
            doc.parts[0].volume
        );
        let doc = File::load(&format!("{root}sketch-3d.sldrcad")).unwrap();
        let mut a = Studio2::new(Tool::Poly);
        a.refresh(doc.sketches[0].book.as_ref().unwrap()).unwrap();
        assert!(a.scene.lines.len() >= 3);
    }
    #[test]
    fn section_and_face() {
        let mut p = Profile {
            tool: Tool::Rect,
            points: vec![[-10., -10.], [10., 10.]],
            ..Default::default()
        };
        let body = p.make().unwrap();
        let mut doc = Document::default();
        doc.parts.push(Rc::new(body));
        let mut a = Studio2::new(Tool::Poly);
        a.choose("@intersect");
        a.level = 6.;
        a.project(&doc, 0, None).unwrap();
        let mut b = Book::default();
        a.insert_projection(&mut b, (0..a.projections.len()).collect());
        assert_eq!(b.links.len(), 4, "{}", a.report);
        assert!((b.extrude("XY", 0., 1.).unwrap().1 - 400.).abs() < 1e-4);
        let mut d = Draft::new(p.clone(), None);
        d.upgrade().unwrap();
        assert_eq!(d.spec.book.unwrap().ops.len(), 1);
        p.tool = Tool::Circle;
        let mut d = Draft::new(p, None);
        d.upgrade().unwrap();
        assert_eq!(d.spec.book.unwrap().ops.len(), 1);
    }
    #[test]
    fn exact_model_projection() {
        let source = Profile {
            tool: Tool::Rect,
            points: vec![[0., 0.], [40., 20.]],
            depth: 10.,
            ..Default::default()
        }
        .make()
        .unwrap();
        let mut b = Book {
            reference: Some(Reference {
                source: None,
                source_id: 0,
                step: source.step().unwrap().clone().into(),
            }),
            ..Default::default()
        };
        let mut a = Studio2::new(Tool::Poly);
        run(
            &mut a,
            &mut b,
            "project",
            json!({"refs":[{"body":"Base","edge":[10.,0.,10.]}]}),
        );
        assert!(!a.scene.lines.is_empty());
    }
    #[test]
    fn projected_sketch() {
        let mut b = Book {
            source_ops: vec![(
                "circle.center".into(),
                json!({"center":[2,1],"radius":12,"id":"rim"}),
            )],
            ..Default::default()
        };
        let mut a = Studio2::new(Tool::Poly);
        run(
            &mut a,
            &mut b,
            "project",
            json!({"refs":[{"sketch":"Source","curve":"rim"}]}),
        );
        assert!(!a.scene.lines.is_empty());
    }
    #[test]
    fn dimensions_on_screen() {
        let mut a = Studio2::new(Tool::Poly);
        let mut b = Book::default();
        run(
            &mut a,
            &mut b,
            "line",
            json!({"points":[[2,3],[20,5]],"ids":["side"]}),
        );
        run(
            &mut a,
            &mut b,
            "constraint.horizontal",
            json!({"line":"side"}),
        );
        run(
            &mut a,
            &mut b,
            "dimension",
            json!({"entities":["side"],"value":30}),
        );
        let path = &a.scene.lines[0].path;
        assert!((dist(path[0], *path.last().unwrap()) - 30.).abs() < 1e-5);
        assert!(!a.scene.params.is_empty());
        let ctx = Context::default();
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                a.ribbon(ui);
                let painter = ui.painter().clone();
                let ids = a.dimensions(ui, &painter, &mut b, 4., pos2(350., 200.));
                assert_eq!(ids.len(), 1);
            });
        });
        let mut p = Profile {
            book: Some(b),
            ..Default::default()
        };
        p.validate_sketch().unwrap();
        p.depth = 3.;
        assert!(p.make().is_err());
    }
    #[test]
    fn repeatable_tools() {
        let mut a = Studio2::new(Tool::Poly);
        let mut b = Book::default();
        run(
            &mut a,
            &mut b,
            "line",
            json!({"points":[[1,2],[5,4]],"ids":["edge"]}),
        );
        run(&mut a, &mut b, "copy", json!({"entities":["edge"]}));
        run(&mut a, &mut b, "paste", json!({"translate":[0,10]}));
        assert_eq!(a.scene.lines.len(), 2);
        b.validate().unwrap();
    }
    #[test]
    fn spatial_ui() {
        let mut a = Studio2::new(Tool::Poly);
        let mut b = Book::default();
        a.choose("line3d");
        a.point(&mut b, [1., 1.]);
        a.level = 12.;
        a.point(&mut b, [5., 5.]);
        assert_eq!(a.scene.lines.len(), 1, "{}", a.report);
        let id = a.scene.lines[0].id.clone();
        run(
            &mut a,
            &mut b,
            "constraint.along_axis",
            json!({"line":id,"axis":"z"}),
        );
        b.validate().unwrap()
    }
    #[test]
    fn trim_and_offset() {
        let mut a = Studio2::new(Tool::Poly);
        let mut b = Book::default();
        run(
            &mut a,
            &mut b,
            "line",
            json!({"points":[[-10,1],[10,1]],"ids":["a"]}),
        );
        run(
            &mut a,
            &mut b,
            "line",
            json!({"points":[[2,-2],[2,4]],"ids":["b"]}),
        );
        run(&mut a, &mut b, "trim", json!({"curve":"a","at":[8,1]}));
        run(
            &mut a,
            &mut b,
            "circle.center",
            json!({"center":[40,40],"radius":10,"id":"rim"}),
        );
        run(
            &mut a,
            &mut b,
            "offset",
            json!({"curves":["rim"],"distance":2}),
        );
        assert!(a.scene.areas.len() >= 2);
    }
}
fn relation(id: &str) -> &str {
    match id {
        "Coincident" => "Совпадение",
        "PointOnCurve" => "Точка на кривой",
        "PointAlong" => "По кривой",
        "Horizontal" | "HorizontalPoints" => "Горизонталь",
        "Vertical" | "VerticalPoints" => "Вертикаль",
        "Parallel" => "Параллельность",
        "Perpendicular" => "Перпендикулярность",
        "Collinear" => "Коллинеарность",
        "Tangent" => "Касание",
        "Equal" => "Равенство",
        "Concentric" => "Концентричность",
        "Midpoint" => "Середина",
        "Symmetric" | "SymmetricLines" => "Симметрия",
        "Fix" => "Фиксация",
        "Pierce" => "Пронзание",
        "Length" => "Длина",
        "Distance" => "Расстояние",
        "Radius" => "Радиус",
        "Diameter" => "Диаметр",
        "Angle" | "LineAngle" => "Угол",
        "Smooth" => "Плавность",
        "ArcLength" => "Длина дуги",
        "OffsetDistance" => "Смещение",
        "AlongAxis" => "Вдоль оси",
        "OnPlane" => "На плоскости",
        _ => id,
    }
}
#[cfg(test)]
mod input_tests {
    use super::*;
    fn frame(ctx: &Context, d: &mut Draft, events: Vec<Event>) -> Pos2 {
        let mut center = Pos2::ZERO;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(780., 570.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                center = ui.available_rect_before_wrap().center();
                d.canvas(ui);
                d.sync_studio();
            });
        });
        center
    }
    fn click(ctx: &Context, d: &mut Draft, pos: Pos2) {
        for pressed in [true, false] {
            frame(
                ctx,
                d,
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
    }
    #[test]
    fn canvas_midpoint_and_auto_constraint() {
        let ctx = Context::default();
        let mut d = Draft::new(Profile::default(), None);
        d.studio_start();
        let a = d.studio.as_mut().unwrap();
        a.choose("line");
        a.chain = false;
        let o = frame(&ctx, &mut d, vec![]);
        click(&ctx, &mut d, o + vec2(-140., -60.));
        click(&ctx, &mut d, o + vec2(100., -58.));
        let a = d.studio.as_ref().unwrap();
        assert_eq!(a.scene.lines.len(), 1, "{}", a.report);
        assert!(
            a.scene.rules.iter().any(|r| r.1 == "Horizontal"),
            "{:?}",
            a.scene.rules
        );
        click(&ctx, &mut d, o + vec2(-19., -56.));
        click(&ctx, &mut d, o + vec2(26., 80.));
        let a = d.studio.as_ref().unwrap();
        assert_eq!(a.scene.lines.len(), 2, "{}", a.report);
        assert!(
            a.scene.rules.iter().any(|r| r.1 == "Midpoint"),
            "{:?}",
            a.scene.rules
        );
        d.studio.as_mut().unwrap().choose("constraint.vertical");
        click(&ctx, &mut d, o + vec2(3., 10.));
        let a = d.studio.as_ref().unwrap();
        assert!(
            a.scene.rules.iter().any(|r| r.1 == "Vertical"),
            "{} {:?}",
            a.report,
            a.scene.rules
        );
        let b = d.spec.book.as_ref().unwrap();
        let mut restored = Studio2::new(Tool::Poly);
        restored.refresh(b).unwrap();
        assert_eq!(restored.scene.rules.len(), a.scene.rules.len());
        let line = &restored.scene.lines[1].path;
        assert!((line[0][0] - line[1][0]).abs() < 1e-5);
    }
    #[test]
    fn intersection_circle_and_centerline() {
        let mut b = Book::default();
        let mut a = Studio2::new(Tool::Poly);
        for pts in [[[10., -20.], [10., 20.]], [[-15., 5.], [25., 5.]]] {
            a.run(&mut b, vec![("line".into(), json!({"points":pts}))])
                .unwrap();
        }
        a.choose("circle.center");
        let interaction::Target(q, r, name) = a.snap_target([10.3, 4.7], 4.).unwrap();
        assert_eq!(name, "Пересечение");
        a.point_ref(&mut b, q, r);
        a.point(&mut b, [15., 5.]);
        assert_eq!(a.scene.lines.len(), 3, "{}", a.report);
        assert!(
            a.scene
                .rules
                .iter()
                .filter(|r| r.1 == "PointOnCurve")
                .count()
                >= 2,
            "{:?}",
            a.scene.rules
        );
        a.choose("line");
        a.palette.style = 2;
        a.guide = true;
        a.point(&mut b, [-20., 10.]);
        a.point(&mut b, [20., 10.]);
        assert_eq!(b.ops.last().unwrap().0, "centerline", "{}", a.report);
        b.validate().unwrap();
    }
    #[test]
    fn constraint_after_preselection() {
        let mut b = Book::default();
        let mut a = Studio2::new(Tool::Poly);
        a.run(
            &mut b,
            vec![
                (
                    "line".into(),
                    json!({"points":[[12.,4.],[22.,9.]],"ids":["a"]}),
                ),
                (
                    "line".into(),
                    json!({"points":[[11.,-2.],[20.,-3.]],"ids":["b"]}),
                ),
            ],
        )
        .unwrap();
        a.picks = vec!["a".into(), "b".into()];
        a.choose("constraint.parallel");
        a.check_constraint(&mut b);
        assert_eq!(b.ops.len(), 3, "{}", a.report);
        assert!(
            a.scene.rules.iter().any(|r| r.1 == "Parallel"),
            "{:?}",
            a.scene.rules
        );
        a.choose("constraint.coincident");
        a.toggle("a.start".into());
        a.check_constraint(&mut b);
        assert_eq!(b.ops.len(), 3);
        a.toggle("b.end".into());
        a.check_constraint(&mut b);
        assert_eq!(b.ops.len(), 4, "{}", a.report);
        b.validate().unwrap();
    }
    #[test]
    fn finish_spline_keeps_pending_on_error() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.create_sketch();
        let a = e.draft.as_mut().unwrap().studio.as_mut().unwrap();
        a.choose("spline.control_knots");
        a.xy = vec![[2., 2.], [20., 18.], [25., 6.]];
        e.finish_sketch();
        let a = e.draft.as_mut().unwrap().studio.as_mut().unwrap();
        assert_eq!(a.xy.len(), 3);
        a.xy.push([32., 8.]);
        e.finish_sketch();
        assert!(e.draft.is_none(), "{}", e.message);
        assert_eq!(e.doc.sketches.len(), 1);
    }
    #[test]
    fn curve_snap_persists_and_can_be_disabled() {
        let mut b = Book::default();
        let mut a = Studio2::new(Tool::Poly);
        a.run(
            &mut b,
            vec![(
                "circle.center".into(),
                json!({"center":[21.,16.],"radius":10.}),
            )],
        )
        .unwrap();
        a.choose("line");
        let interaction::Target(q, r, name) = a.snap_target([31.2, 16.], 4.).unwrap();
        assert_eq!(name, "На кривой");
        a.point_ref(&mut b, q, r);
        a.point(&mut b, [49., 19.]);
        assert!(
            a.scene.rules.iter().any(|r| r.1 == "PointOnCurve"),
            "{}",
            a.report
        );
        a.magnet = false;
        assert!(a.snap_target([31., 16.], 4.).is_none());
        a.magnet = true;
        assert_eq!(a.snap_target([0.3, 0.2], 4.).unwrap().2, "Начало координат");
        let mut restored = Studio2::new(Tool::Poly);
        restored.refresh(&b).unwrap();
        assert!(restored.scene.rules.iter().any(|r| r.1 == "PointOnCurve"));
    }
    #[test]
    fn drag_and_dimension_end_to_end() {
        let ctx = Context::default();
        let mut d = Draft::new(Profile::default(), None);
        d.studio_start();
        let o = frame(&ctx, &mut d, vec![]);
        let a = d.studio.as_mut().unwrap();
        a.choose("line");
        a.chain = false;
        // Keep the second endpoint free for the later drag onto the origin.
        // Axis snapping and its additional constraint are tested in dpi::axes.
        a.palette.axes = false;
        click(&ctx, &mut d, o + vec2(-200., -160.));
        click(&ctx, &mut d, o + vec2(200., -157.));
        click(&ctx, &mut d, o + vec2(2., -159.));
        click(&ctx, &mut d, o + vec2(0., 80.));
        d.studio.as_mut().unwrap().choose("dimension");
        click(&ctx, &mut d, o + vec2(80., -160.));
        click(&ctx, &mut d, o + vec2(30., -210.)); // Place the label clear of Y.
        click(&ctx, &mut d, o + vec2(0., -80.));
        click(&ctx, &mut d, o + vec2(90., -40.));
        let a = d.studio.as_mut().unwrap();
        assert_eq!(a.scene.rules.len(), 5, "{:?} {}", a.scene.rules, a.report);
        assert_eq!(a.scene.params.len(), 2);
        a.choose("@select");
        let drag = |d: &mut Draft, from: Pos2, to: Pos2| {
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(&ctx, d, vec![Event::PointerMoved(from), button(from, true)]);
            frame(&ctx, d, vec![Event::PointerMoved(from.lerp(to, 0.5))]);
            frame(&ctx, d, vec![Event::PointerMoved(to)]);
            frame(&ctx, d, vec![button(to, false)]);
        };
        d.track(false);
        drag(&mut d, o + vec2(0., 80.), o + vec2(2., 1.));
        d.track(false);
        let a = d.studio.as_ref().unwrap();
        assert_eq!(
            a.scene.rules.len(),
            6,
            "{:?} {} {}",
            a.scene.rules,
            a.report,
            a.scene.status
        );
        let saved = d.spec.book.clone().unwrap();
        d.rewind(false);
        d.sync_studio();
        assert_eq!(d.studio.as_ref().unwrap().scene.rules.len(), 5);
        d.rewind(true);
        d.sync_studio();
        drag(&mut d, o + vec2(200., -240.), o + vec2(236., -181.));
        let a = d.studio.as_ref().unwrap();
        assert!(dist(*a.scene.lines[1].path.last().unwrap(), [0., 0.]) < 1e-5);
        assert_eq!(
            d.spec.book.as_ref().unwrap().ops,
            saved.ops,
            "Заблокированное перемещение не должно менять журнал"
        );
        d.rewind(false);
        d.sync_studio();
        assert_eq!(d.studio.as_ref().unwrap().scene.rules.len(), 5);
        let mut a = Studio2::new(Tool::Poly);
        a.refresh(&saved).unwrap();
        assert_eq!(a.scene.rules.len(), 6);
        for (l, w) in a.scene.lines.iter().zip([100., 60.]) {
            assert!((dist(l.path[0], *l.path.last().unwrap()) - w).abs() < 1e-4)
        }
    }
    #[test]
    fn drag_to_midpoint_and_curve() {
        for (target, rule) in [([20., 10.], "Midpoint"), ([27., 10.], "PointOnCurve")] {
            let mut a = Studio2::new(Tool::Poly);
            let mut b = Book::default();
            a.run(
                &mut b,
                vec![
                    (
                        "line".into(),
                        json!({"points":[[10,10],[30,10]],"ids":["bar"]}),
                    ),
                    (
                        "line".into(),
                        json!({"points":[[20,5],[20,-10]],"ids":["stem"]}),
                    ),
                ],
            )
            .unwrap();
            a.choose("@select");
            a.drag = Some("stem.start".into());
            let interaction::Target(q, r, _) = a.snap_target(target, 4.).unwrap();
            a.drag = None;
            a.release_point(&mut b, "stem.start", q, r.as_deref());
            assert!(
                a.scene.rules.iter().any(|r| r.1 == rule),
                "{:?} {}",
                a.scene.rules,
                a.report
            );
            b.validate().unwrap();
        }
    }
    #[test]
    fn canvas_rectangle_circle_select_and_rewind() {
        let ctx = Context::default();
        let mut d = Draft::new(
            Profile {
                tool: Tool::Rect,
                ..Default::default()
            },
            None,
        );
        d.studio_start();
        let o = frame(&ctx, &mut d, vec![]);
        d.track(false);
        click(&ctx, &mut d, o + vec2(-120., 80.));
        click(&ctx, &mut d, o + vec2(120., -80.));
        d.track(false);
        assert!(d.closed);
        assert_eq!(d.studio.as_ref().unwrap().scene.areas.len(), 1);
        d.studio.as_mut().unwrap().choose("circle.center");
        click(&ctx, &mut d, o);
        click(&ctx, &mut d, o + vec2(20., 0.));
        d.track(false);
        assert_eq!(d.studio.as_ref().unwrap().scene.areas.len(), 2);
        d.studio.as_mut().unwrap().choose("@region");
        click(&ctx, &mut d, o);
        assert_eq!(d.spec.book.as_ref().unwrap().region, 1);
        d.rewind(false);
        d.sync_studio();
        assert_eq!(d.spec.book.as_ref().unwrap().region, 0);
        d.rewind(false);
        d.sync_studio();
        assert_eq!(d.studio.as_ref().unwrap().scene.areas.len(), 1);
        d.rewind(true);
        d.sync_studio();
        assert_eq!(d.studio.as_ref().unwrap().scene.areas.len(), 2);
    }
    #[test]
    fn demo_fits_and_parameter_changes() {
        let doc = File::load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/sketcher.sldrcad"
        ))
        .unwrap();
        let mut d = Draft::new(doc.parts[0].spec.clone(), Some(0));
        d.studio_start();
        let ctx = Context::default();
        let o = frame(&ctx, &mut d, vec![]);
        for l in &d.studio.as_ref().unwrap().scene.lines {
            for &p in &l.path {
                let v = d.screen(o, p);
                assert!((10.0..770.).contains(&v.x) && (10.0..560.).contains(&v.y));
            }
        }
        let a = d.studio.as_mut().unwrap();
        a.run(
            d.spec.book.as_mut().unwrap(),
            vec![
                (
                    "parameters.change".into(),
                    json!({"name":"Width","expression":"120 mm"}),
                ),
                (
                    "parameters.change".into(),
                    json!({"name":"Bore","expression":"10 mm"}),
                ),
            ],
        )
        .unwrap();
        let area = d.spec.make().unwrap().volume / 8.;
        assert!(
            (area
                - (7200. - (4. - std::f64::consts::PI) * 64. - 75. * std::f64::consts::PI - 240.))
                .abs()
                < 0.001,
            "{area}"
        );
    }
    #[test]
    fn relations() {
        for (k, v) in [
            ("constraint.parallel", json!({"a":"edgeA","b":"edgeB"})),
            ("constraint.perpendicular", json!({"a":"edgeA","b":"edgeB"})),
            ("constraint.collinear", json!({"a":"edgeA","b":"edgeB"})),
            ("constraint.equal", json!({"a":"edgeA","b":"edgeB"})),
            ("constraint.vertical", json!({"line":"edgeB"})),
            (
                "constraint.coincident",
                json!({"a":"edgeA.end","b":"edgeB.start"}),
            ),
            ("constraint.midpoint", json!({"a":"edgeA.end","b":"edgeB"})),
            ("constraint.tangent", json!({"a":"edgeA","b":"rimA"})),
            ("constraint.concentric", json!({"a":"rimA","b":"rimB"})),
            (
                "constraint.symmetry",
                json!({"a":"edgeA.end","b":"edgeB.start","line":"y"}),
            ),
            (
                "dimension",
                json!({"entities":["edgeA","edgeB"],"type":"angle","value":"60 deg"}),
            ),
            (
                "dimension",
                json!({"entities":["rimA"],"type":"diameter","value":12}),
            ),
            (
                "dimension",
                json!({"entities":["edgeA.start","edgeB.end"],"type":"distance_x","value":38}),
            ),
        ] {
            let mut b = Book::default();
            let mut a = Studio2::new(Tool::Poly);
            a.run(
                &mut b,
                vec![
                    (
                        "line".into(),
                        json!({"points":[[-20,4],[-5,5]],"ids":["edgeA"]}),
                    ),
                    (
                        "line".into(),
                        json!({"points":[[5,6],[12,16]],"ids":["edgeB"]}),
                    ),
                    (
                        "circle.center".into(),
                        json!({"center":[-12,9],"radius":4,"id":"rimA"}),
                    ),
                    (
                        "circle.center".into(),
                        json!({"center":[-11,9],"radius":7,"id":"rimB"}),
                    ),
                    (k.into(), v.clone()),
                ],
            )
            .unwrap_or_else(|e| panic!("{k} {v} {e}"));
            if k == "constraint.coincident" {
                let left = a
                    .scene
                    .lines
                    .iter()
                    .find(|l| l.id == "edgeA")
                    .unwrap()
                    .path
                    .last()
                    .unwrap();
                let right = a
                    .scene
                    .lines
                    .iter()
                    .find(|l| l.id == "edgeB")
                    .unwrap()
                    .path
                    .first()
                    .unwrap();
                assert!(dist(*left, *right) < 1e-6);
            } else {
                assert!(!a.scene.rules.is_empty(), "{k}");
            }
        }
    }
    #[test]
    fn sketch_dependency_refuses_cycle() {
        let mut a = Studio2::new(Tool::Poly);
        let mut b = Book::default();
        a.run(
            &mut b,
            vec![
                (
                    "parameters.add".into(),
                    json!({"name":"Width","expression":"60 mm"}),
                ),
                (
                    "parameters.add".into(),
                    json!({"name":"Half","expression":"Width/2"}),
                ),
            ],
        )
        .unwrap();
        assert!(
            a.run(
                &mut b,
                vec![(
                    "parameters.change".into(),
                    json!({"name":"Width","expression":"Half * 2"})
                )]
            )
            .is_err()
        );
        assert_eq!(b.ops.len(), 2);
    }
}
/// Generate the reference from the same registry used to populate the command palette.
pub(super) fn catalog(path: &str) -> Result<()> {
    solidcraft_engine::cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
    let mut file = std::io::BufWriter::new(std::fs::File::create_new(path)?);
    writeln!(
        file,
        "# Справочник команд эскиза\n\nНазвания и параметры получены из реестра solidcraft-engine. Copyright (c) 2026 SolidCraft contributors. См. licenses/SolidCraft-LICENSE-MIT.\n\nЭто справочник интерфейса движка. Доступность конкретного варианта зависит от выбранной геометрии, режима и подключённых источников. Параметры path, file, url и font в журнале не разрешены. Для обмена файлами используйте отдельную панель. Описание аргументов приведено на языке исходного API.\n"
    )?;
    let mut specs = solidcraft_engine::cmd::command_specs();
    specs.sort_by_key(|s| s.id);
    for spec in specs {
        if let Some(k) = spec.id.strip_prefix("sketch.") {
            let access = if let Some((g, _)) = GROUPS.iter().find(|g| g.1.iter().any(|a| a.0 == k))
            {
                format!("Лента · {} · {}", g, label(k))
            } else if matches!(
                k,
                "insert_svg" | "insert_dxf" | "insert_airfoil" | "export_svg" | "export_dxf"
            ) {
                "Обмен · SVG / DXF".into()
            } else if k == "draw.dimensioned" {
                "Построение · Управляющие размеры".into()
            } else if matches!(k, "drag" | "drag_end") {
                "Выбор · Перетаскивание кривой".into()
            } else if legacy_modify(k) {
                "Только воспроизведение истории".into()
            } else if allowed(k) {
                "Расширенная команда · Копии и проекции · Команды".into()
            } else if matches!(
                k,
                "create"
                    | "create3d"
                    | "finish"
                    | "edit"
                    | "cancel"
                    | "finish_auto_constrain"
                    | "redefine"
            ) {
                "Управление сеансом · используются собственные действия редактора".into()
            } else {
                "Нет прямого вызова".into()
            };
            writeln!(
                file,
                "## {} · {}\n\n{}\n\n~~~~text\n{}\n~~~~\n",
                spec.id, spec.label, access, spec.params
            )?;
        }
    }
    file.flush()?;
    Ok(())
}
#[cfg(test)]
mod registry_tests {
    use super::*;
    #[test]
    fn command_coverage() {
        solidcraft_engine::cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
        let mut count = 0;
        for spec in solidcraft_engine::cmd::command_specs() {
            if let Some(k) = spec.id.strip_prefix("sketch.") {
                count += 1;
                assert!(
                    allowed(k)
                        || matches!(
                            k,
                            "cancel"
                                | "create"
                                | "create3d"
                                | "finish"
                                | "finish_auto_constrain"
                                | "edit"
                                | "redefine"
                                | "export_svg"
                                | "export_dxf"
                        ),
                    "{}",
                    spec.id
                )
            }
        }
        assert_eq!(count, 169);
    }
    #[test]
    fn guide_lines() {
        for (k, ids) in [
            ("construction_line", vec![]),
            ("construction_line.horizontal", vec![]),
            ("construction_line.vertical", vec![]),
            ("construction_line.angle", vec![]),
            ("construction_line.parallel", vec!["side"]),
            ("construction_line.perpendicular", vec!["side"]),
            ("construction_line.bisector", vec!["side", "wall"]),
            ("construction_line.tangent_at", vec!["rim"]),
            ("construction_line.tangent_external", vec!["rim"]),
            ("construction_line.tangent_two", vec!["rim", "other"]),
            ("crosshairs", vec![]),
        ] {
            let mut a = Studio2::new(Tool::Poly);
            let mut b = Book::default();
            a.run(
                &mut b,
                vec![
                    (
                        "line".into(),
                        json!({"points":[[2,3],[32,3],[32,22]],"ids":["side","wall"]}),
                    ),
                    (
                        "circle.center".into(),
                        json!({"center":[4,12],"radius":4,"id":"rim"}),
                    ),
                    (
                        "circle.center".into(),
                        json!({"center":[22,16],"radius":6,"id":"other"}),
                    ),
                ],
            )
            .unwrap();
            a.picks = ids.into_iter().map(String::from).collect();
            a.choose(k);
            a.angle = 20.;
            a.xy = match k {
                "construction_line" => vec![[14., 6.], [20., 16.]],
                "construction_line.tangent_at" => vec![[8., 12.]],
                _ => vec![[14., 6.]],
            };
            a.apply(&mut b);
            assert_eq!(b.ops.len(), 4, "{k} {}", a.report);
            assert!(a.scene.lines.iter().any(|l| l.guide), "{k}");
        }
    }
    #[test]
    fn ink_history() {
        let mut a = Studio2::new(Tool::Poly);
        let mut b = Book::default();
        a.choose("brush_3d");
        a.xy = vec![[2., 2.], [10., 3.], [18., 12.]];
        a.apply(&mut b);
        assert!(
            a.scene.lines.iter().any(|l| l.ink.is_some()),
            "{}",
            a.report
        );
        for k in [
            "edit_ink",
            "move_ink",
            "scale_ink",
            "paste_ink",
            "erase_ink",
        ] {
            let n = b.ops.len();
            a.choose(k);
            a.picks = vec![a.scene.lines[0].id.clone()];
            a.at = [2., 4.];
            a.apply(&mut b);
            assert_eq!(b.ops.len(), n + 1, "{k} {}", a.report);
        }
        b.validate().unwrap();
    }
}
impl Trace {
    fn distance(&self, q: Pt) -> f64 {
        if self.infinite
            && let [a, b] = self.path.as_slice()
        {
            let d = dist(*a, *b);
            if d > 1e-10 {
                return ((b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])).abs() / d;
            }
        }
        nearest(&self.path, q)
    }
}
