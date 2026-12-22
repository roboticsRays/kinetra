//! A purchased device is one rigid assembly instance. Keep the original STEP once
//! per model, outside the editable feature list (a PCB can have hundreds of solids).
use super::*;
mod builtin;
pub(super) fn standard(id: &str) -> bool {
    id.starts_with(builtin::PREFIX)
}
use crate::view::Finish;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use solidarcad_firmware::Simulation;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

const MAX_STEP: u64 = 64_000_000;
const UNO: &str = "d7d2a8bf5369beece0b927fc903e27e21bed0c20840f43870bd26d15cb3423af";
// Body order and the shaft cutout below are specific to these STEP revisions.
// A file with the same name but different geometry must be configured manually.
const TT: &str = "790886e9a89bed023e0470d9fd58e96361399337d3a6df45ae4d7702a993e66b";
const N20: &str = "d79b67ad757c3b69550e56823f25788da037ff29978e71886863d18e712dc7ac";
const NEMA: &str = "b07fcaf549066cdf06dc8caa2626fc8e390938963e189d385a0df90b9e39d24a";

pub(super) fn shaft(kind: &str, digest: &str) -> Option<(usize, usize)> {
    match (kind, digest) {
        ("sg90" | "mg996" | "tt" | "n20" | "motor" | "nema17", key) if standard(key) => {
            Some((1, 2))
        }
        ("tt", TT) => Some((1, 0)),
        ("n20", N20) => Some((13, 0)),
        ("nema17", NEMA) => Some((4, 2)),
        _ => None,
    }
}

// The double-ended TT shaft and housing are a single BREP. Rotate just
// the exposed D profiles about the axis of the 5.4 mm output cylinder.
fn turn_tt(mesh: &mut Mesh, angle: f64) {
    let mut spin = assembly::Pose::default();
    spin.rotate([1., 0., 0.], angle, [0., 0., 16.5]);
    for (i, p) in mesh.positions.iter_mut().enumerate() {
        if p.x.abs() >= 10.49 && p.y.hypot(p.z - 16.5) <= 2.701 {
            *p = spin.point([p.x, p.y, p.z]).into();
            if let Some(n) = mesh.normals.get_mut(i) {
                *n = spin.dir([n.x, n.y, n.z]).into();
            }
        }
    }
}
pub(super) struct Piece {
    pub mesh: Mesh,
    pub color: [u8; 4],
    pub center: [f64; 3],
    pub name: String,
}
pub(super) struct Geometry {
    pub pieces: Vec<Piece>,
    pub size: [f64; 3],
    pub warnings: usize,
}

fn bounds(mesh: &Mesh) -> BodyBox {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in &mesh.positions {
        for (i, x) in [v.x, v.y, v.z].into_iter().enumerate() {
            lo[i] = lo[i].min(x);
            hi[i] = hi[i].max(x);
        }
    }
    (lo, hi)
}

pub(super) fn transform(mesh: &mut Mesh, pose: assembly::Pose) {
    for v in mesh
        .positions
        .iter_mut()
        .chain(mesh.edges.iter_mut().flatten())
    {
        *v = pose.point([v.x, v.y, v.z]).into();
    }
    for n in &mut mesh.normals {
        *n = pose.dir([n.x, n.y, n.z]).into();
    }
}

fn read_geometry(bytes: &[u8]) -> Result<Geometry> {
    // Reference geometry only. Do not repair, boolean-union or discard small solids.
    let text = String::from_utf8_lossy(bytes);
    let imported = solidcraft_engine::kernel::step_import_unchecked(&text)?;
    if imported.bodies.is_empty() || imported.bodies.len() > 5000 {
        return Err("Нужно от 1 до 5000 тел STEP".into());
    }
    let mut warnings = imported.warnings.len();
    let mut pieces = vec![];
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut triangles = 0;
    for b in imported.bodies {
        let mut mesh = b.body.mesh(&MeshTolerance::display_of(110.))?;
        if mesh.triangles.is_empty() {
            return Err(format!("Нет поверхности STEP · {}", b.name).into());
        }
        triangles += mesh.triangles.len();
        if triangles > 2_000_000 {
            return Err("Модель содержит более 2 млн треугольников".into());
        }
        if !b.closed {
            warnings += 1;
        }
        // Internal outlines of every electronic package obscure the assembly.
        mesh.edges.clear();
        let (a, z) = bounds(&mesh);
        if !valid_box(&(a, z)) {
            return Err("Некорректные координаты STEP".into());
        }
        for i in 0..3 {
            lo[i] = lo[i].min(a[i]);
            hi[i] = hi[i].max(z[i]);
        }
        let [r, g, blue] = b
            .color
            .unwrap_or([0.38, 0.5, 0.62])
            .map(|v| (v.clamp(0., 1.).sqrt() * 255.) as u8);
        pieces.push(Piece {
            mesh,
            color: [r, g, blue, 255],
            center: std::array::from_fn(|i| (a[i] + z[i]) * 0.5),
            name: b.name,
        });
    }
    let size = std::array::from_fn(|i| hi[i] - lo[i]);
    if size.iter().any(|d| *d > 100_000.) {
        return Err("Проверьте единицы STEP".into());
    }
    let mut center = assembly::Pose::default();
    center.t = [-lo[0] - size[0] * 0.5, -lo[1] - size[1] * 0.5, -lo[2]];
    for piece in &mut pieces {
        transform(&mut piece.mesh, center);
        piece.center = center.point(piece.center);
    }
    Ok(Geometry {
        pieces,
        size,
        warnings,
    })
}

#[cfg(test)]
#[test]
#[ignore = "uses the local STEP library"]
fn inspect_local_models() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../steps");
    let mut errors = vec![];
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if !matches!(
            path.extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "stp" | "step"
        ) {
            continue;
        }
        let start = std::time::Instant::now();
        eprintln!("Reading {}", path.display());
        match Model::import(&path) {
            Ok((_, model)) => {
                let g = model.geometry()?;
                eprintln!(
                    "{} · {:?} · {} bodies · {} triangles · {:?} mm · {} warnings · {} bytes",
                    model.file,
                    start.elapsed(),
                    g.pieces.len(),
                    g.pieces
                        .iter()
                        .map(|p| p.mesh.triangles.len())
                        .sum::<usize>(),
                    g.size,
                    g.warnings,
                    model.data.len()
                );
                if g.pieces.len() < 120 {
                    for (i, p) in g.pieces.iter().enumerate() {
                        let (a, b) = bounds(&p.mesh);
                        eprintln!("  {} {} · {:.2?} · {:.2?}", i + 1, p.name, a, b);
                    }
                }
            }
            Err(e) => {
                eprintln!("{} · {e}", path.display());
                errors.push(path);
            }
        }
    }
    assert!(errors.is_empty(), "{errors:?}");
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Model {
    pub file: String,
    data: Arc<str>,
    #[serde(skip)]
    geometry: Arc<OnceLock<std::result::Result<Geometry, String>>>,
    #[serde(skip)]
    queued: Arc<AtomicBool>,
}
impl PartialEq for Model {
    fn eq(&self, other: &Self) -> bool {
        self.file == other.file && (Arc::ptr_eq(&self.data, &other.data) || self.data == other.data)
    }
}
impl Model {
    pub(super) fn error(&self) -> Option<&str> {
        self.geometry.get()?.as_ref().err().map(String::as_str)
    }
    pub(super) fn import(path: &Path) -> Result<(String, Self)> {
        if path.is_symlink()
            || !path.is_file()
            || path.metadata()?.len() > MAX_STEP
            || !matches!(
                path.extension()
                    .and_then(|v| v.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str(),
                "step" | "stp"
            )
        {
            return Err("Выберите обычный STEP или STP до 64 МБ".into());
        }
        let bytes = std::fs::read(path)?;
        let key = format!("{:x}", Sha256::digest(&bytes));
        let geometry = read_geometry(&bytes)?;
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&bytes)?;
        let data = STANDARD.encode(encoder.finish()?);
        Ok((
            key,
            Self {
                file: path.file_name().unwrap().to_string_lossy().into(),
                data: data.into(),
                geometry: Arc::new(OnceLock::from(Ok(geometry))),
                queued: Default::default(),
            },
        ))
    }
    fn decode(&self) -> Result<Geometry> {
        if standard(&self.data) {
            return builtin::build(&self.data);
        }
        let compressed = STANDARD.decode(self.data.as_bytes())?;
        let mut bytes = vec![];
        flate2::read::ZlibDecoder::new(&compressed[..])
            .take(MAX_STEP + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_STEP {
            return Err("Превышен размер STEP".into());
        }
        read_geometry(&bytes)
    }
    pub(super) fn geometry(&self) -> Result<&Geometry> {
        self.geometry
            .get_or_init(|| {
                std::panic::catch_unwind(|| self.decode().map_err(|e| e.to_string()))
                    .unwrap_or_else(|_| Err("Ошибка чтения встроенной модели STEP".into()))
            })
            .as_ref()
            .map_err(|s| s.clone().into())
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Mount {
    pub circuit: u64,
    pub device: u64,
    pub kind: String,
    pub model: String,
    pub name: String,
    pub xyz: [f64; 3],
    pub degrees: [f64; 3],
    pub hidden: bool,
}
impl Mount {
    pub fn pose(&self) -> assembly::Pose {
        let mut pose = assembly::Pose::default();
        for (i, a) in self.degrees.iter().enumerate() {
            let mut axis = [0.; 3];
            axis[i] = 1.;
            pose.rotate(axis, a.to_radians(), [0.; 3]);
        }
        pose.t = self.xyz;
        pose
    }
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Rack {
    pub(super) models: BTreeMap<String, Model>,
    pub(super) mounts: Vec<Mount>,
}
impl Rack {
    pub(in crate::editor) fn ready(&self, ctx: &Context) -> bool {
        let mut pending = vec![];
        let mut ready = true;
        for model in self.models.values() {
            if model.geometry.get().is_none() {
                ready = false;
                if !model.queued.swap(true, Ordering::AcqRel) {
                    pending.push(model.clone());
                }
            }
        }
        if !pending.is_empty() {
            let wake = ctx.clone();
            if let Err(e) = std::thread::Builder::new()
                .stack_size(32 * 1024 * 1024)
                .spawn(move || {
                    for model in pending {
                        let _ = model.geometry();
                    }
                    wake.request_repaint();
                })
            {
                for m in self.models.values() {
                    let _ = m.geometry.set(Err(e.to_string()));
                }
                ctx.request_repaint();
            }
        }
        ready
    }
    pub(in crate::editor) fn empty(&self) -> bool {
        self.mounts.is_empty()
    }
    pub(in crate::editor) fn validate(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        if self.mounts.len() > 200
            || self.models.len() > 100
            || self.mounts.iter().any(|m| {
                !self.models.contains_key(&m.model)
                    || !ids.insert((m.circuit, m.device))
                    || m.xyz
                        .iter()
                        .chain(&m.degrees)
                        .any(|x| !x.is_finite() || x.abs() > 1e6)
            })
        {
            return Err("Проверьте привязки STEP".into());
        }
        Ok(())
    }
    pub(in crate::editor) fn extend_bounds(&self, lo: &mut [f32; 3], hi: &mut [f32; 3]) {
        for m in self.mounts.iter().filter(|m| !m.hidden) {
            let Some(Ok(g)) = self.models[&m.model].geometry.get() else {
                continue;
            };
            let pose = m.pose();
            for p in &g.pieces {
                for v in &p.mesh.positions {
                    for (i, x) in pose.point([v.x, v.y, v.z]).into_iter().enumerate() {
                        lo[i] = lo[i].min(x as f32);
                        hi[i] = hi[i].max(x as f32);
                    }
                }
            }
        }
    }
    pub(super) fn piece_owners(&self) -> Vec<usize> {
        self.mounts
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.hidden)
            .flat_map(|(i, m)| {
                std::iter::repeat_n(
                    i,
                    self.models[&m.model]
                        .geometry()
                        .map_or(0, |g| g.pieces.len()),
                )
            })
            .collect()
    }
    pub(in crate::editor) fn meshes(
        &self,
        live: Option<(&Scene, &Simulation)>,
    ) -> Vec<(Mesh, Finish, Option<[u8; 3]>)> {
        let mut out = vec![];
        for m in self.mounts.iter().filter(|m| !m.hidden) {
            let Ok(g) = self.models[&m.model].geometry() else {
                continue;
            };
            let state = live.and_then(|(scene, sim)| {
                if scene.assembly.as_ref()?.id != m.circuit {
                    return None;
                }
                let i = scene
                    .parts
                    .iter()
                    .position(|p| p.device == Some(m.device))?;
                let part = &scene.parts[i];
                (bridge::key(part.kind) == m.kind).then_some((part, i, sim))
            });
            // The Uno STEP has four unnamed yellow lenses. Use the one
            // nearest the digital header as the visual D13 indicator.
            let builtin = (m.model == UNO && m.device == 0 && m.kind == "uno")
                .then(|| {
                    g.pieces
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.color[0] > 245 && p.color[1] > 245 && p.color[2] < 100)
                        .max_by(|(_, a), (_, b)| a.center[0].total_cmp(&b.center[0]))
                        .map(|(i, _)| i)
                })
                .flatten();
            for (j, p) in g.pieces.iter().enumerate() {
                let mut pose = m.pose();
                let mut color = p.color;
                let mut light = None;
                if builtin == Some(j) || (standard(&m.model) && p.name == "D13") {
                    let level = live
                        .filter(|(s, _)| {
                            s.has_board
                                && (s.controller == solidarcad_firmware::Controller::Uno)
                                    == (m.kind == "uno")
                                && s.assembly.as_ref().is_some_and(|a| a.id == m.circuit)
                        })
                        .map_or(0, |(_, sim)| sim.board.pwm[13]);
                    color = [98, 79, 27, 255];
                    if level > 0 {
                        light = Some([level, (level as f32 * 0.76) as u8, 0]);
                    }
                }
                let mut mesh = p.mesh.clone();
                if let Some((part, i, sim)) = state {
                    use solidarcad_firmware::Kind::*;
                    if part.kind == Pot && standard(&m.model) && p.name == "Метка" {
                        let mut spin = assembly::Pose::default();
                        let a = (225. - 270. * part.value as f64 / 1023.).to_radians();
                        spin.rotate([0., 0., 1.], a, p.center);
                        pose = pose.compose(spin);
                    }
                    if part.kind == Led && (!standard(&m.model) || p.name == "Линза") {
                        let level = sim.signals.led[i];
                        color = [95 + level.min(160), 10, 16, 255];
                        if level > 0 {
                            light = Some([level, 0, 0]);
                        }
                    }
                    if part.kind == Ws2812b
                        && (!standard(&m.model) || p.name == "Линза")
                        && let Some(&[r, g, b]) = sim.pixels(i).get(j)
                    {
                        color = [r, g, b, 255];
                        if r | g | b != 0 {
                            light = Some([r, g, b]);
                        }
                    }
                    if let Some((body, axis)) = part.shaft
                        && body == j + 1
                        && axis < 3
                    {
                        let angle = if part.kind.dc() {
                            sim.motors[i].angle
                        } else {
                            sim.angles[i].to_radians()
                        };
                        if m.model == TT {
                            turn_tt(&mut mesh, angle as f64);
                        } else {
                            let mut dir = [0.; 3];
                            dir[axis] = 1.;
                            let mut spin = assembly::Pose::default();
                            spin.rotate(dir, angle as f64, p.center);
                            pose = pose.compose(spin);
                        }
                    }
                }
                transform(&mut mesh, pose);
                out.push((
                    mesh,
                    Finish {
                        base: Some(color),
                        no_edges: true,
                        ..Default::default()
                    },
                    light,
                ));
            }
        }
        out
    }
}
impl Editor {
    pub(in crate::editor) fn module_controls(&mut self, ui: &mut Ui) {
        if self.doc.views.modules.empty() {
            return;
        }
        ui.menu_button("STEP схемы", |ui| {
            let mut doc = self.doc.clone();
            let rack = &mut doc.views.modules;
            ScrollArea::vertical().max_height(380.).show(ui, |ui| {
                for m in &mut rack.mounts {
                    ui.push_id((m.circuit, m.device), |ui| {
                        ui.collapsing(&m.name, |ui| {
                            let model = &rack.models[&m.model];
                            ui.label(&model.file);
                            if let Some(Err(e)) = model.geometry.get() {
                                ui.colored_label(Color32::RED, e);
                            }
                            ui.checkbox(&mut m.hidden, "Скрыть");
                            for (label, values) in [("мм", &mut m.xyz), ("°", &mut m.degrees)] {
                                ui.horizontal(|ui| {
                                    for (axis, value) in ["X", "Y", "Z"].into_iter().zip(values) {
                                        ui.add(
                                            DragValue::new(value)
                                                .prefix(format!("{axis} "))
                                                .speed(0.5)
                                                .range(-1e6..=1e6),
                                        );
                                    }
                                    ui.label(label);
                                });
                            }
                        });
                    });
                }
            });
            if doc.views.modules != self.doc.views.modules {
                self.change(doc);
            }
        });
    }
}
