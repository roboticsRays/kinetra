//! Neutral formats. STL remains a reference mesh until the user requests a solid.
mod dialog;
#[cfg(test)]
mod tests;
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
pub(super) use dialog::Dialog;
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use serde_json::json;
use solidcraft_engine::{
    Session,
    doc::{Document as Design, progress},
    io,
};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

const MAX_BYTES: u64 = 64_000_000;
const MAX_TRIANGLES: usize = 1_000_000;
const UNITS: [(&str, f64); 4] = [("мм", 1.), ("см", 10.), ("м", 1000.), ("дюймы", 25.4)];

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
pub(super) fn supported(path: &Path) -> bool {
    matches!(extension(path).as_str(), "step" | "stp" | "stl")
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Stl {
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub lattice:Option<lattice::Recipe>,
    pub id: u64,
    pub name: String,
    source: Arc<Source>,
}

// Undo and autosave share a single source. Never reopen an external path on restore.
#[derive(Serialize, Deserialize)]
struct Source {
    data: String,
    unit: f64,
    #[serde(skip)]
    render: OnceLock<Render>,
}
struct Render {
    mesh: Mesh,
    bounds: BodyBox,
}
impl PartialEq for Stl {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.lattice==other.lattice
            && self.name == other.name
            && (Arc::ptr_eq(&self.source, &other.source)
                || self.source.unit == other.source.unit && self.source.data == other.source.data)
    }
}

fn read_limited(reader: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Размер геометрии превышает 64 МБ".into());
    }
    Ok(bytes)
}
impl Source {
    fn bytes(&self) -> Result<Vec<u8>> {
        let data = STANDARD.decode(&self.data)?;
        read_limited(ZlibDecoder::new(&data[..]))
    }
    fn build(bytes: &[u8], unit: f64) -> Result<Render> {
        if !UNITS.iter().any(|(_, v)| *v == unit) {
            return Err("Неверные единицы STL".into());
        }
        let triangles = io::read_stl(bytes).map_err(|e| format!("Ошибка чтения STL. {e}"))?;
        if triangles.is_empty() || triangles.len() > MAX_TRIANGLES {
            return Err("В сетке STL должно быть от 1 до 1 000 000 треугольников".into());
        }
        let mut mesh = Mesh::default();
        mesh.positions.reserve(3 * triangles.len());
        mesh.triangles.reserve(triangles.len());
        mesh.tri_face.reserve(triangles.len());
        let mut bounds = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for tri in triangles {
            let start = mesh.positions.len() as u32;
            for p in tri {
                let xyz = p.map(|x| f64::from(x) * unit);
                for (k, v) in xyz.into_iter().enumerate() {
                    if !v.is_finite() || v.abs() > 1e9 {
                        return Err("Недопустимые координаты в STL".into());
                    }
                    bounds.0[k] = bounds.0[k].min(v);
                    bounds.1[k] = bounds.1[k].max(v);
                }
                mesh.positions.push(xyz.into());
            }
            mesh.triangles.push([start, start + 1, start + 2]);
            mesh.tri_face.push(start / 3);
        }
        if bounds.0 == bounds.1 {
            return Err("Сетка STL не имеет размера".into());
        }
        Ok(Render { mesh, bounds })
    }
    fn load(path: &Path, unit: f64) -> Result<Arc<Self>> {
        let bytes = read_limited(std::fs::File::open(path)?)?;
        Self::from_bytes(&bytes,unit)
    }
    fn from_bytes(bytes:&[u8],unit:f64)->Result<Arc<Self>>{
        let render = Self::build(bytes, unit)?;
        let mut zip = ZlibEncoder::new(Vec::new(), Compression::fast());
        zip.write_all(&bytes)?;
        let data = STANDARD.encode(zip.finish()?);
        Ok(Arc::new(Self {
            data,
            unit,
            render: OnceLock::from(render),
        }))
    }
    fn session(&self) -> Result<Box<Session>> {
        let mf = io::mesh_import_feature_in(&self.bytes()?, "model.stl", self.unit)?;
        let mut design = Design::default();
        design.add_feature(mf.kind, None)?;
        Ok(Box::new(Session::new(design)))
    }
}
impl Stl {
    pub(super) fn generated(id:u64,name:String,data:&[u8],recipe:lattice::Recipe)->Result<Self>{
        Ok(Self{id,name,source:Source::from_bytes(data,1.)?,lattice:Some(recipe)})
    }
    pub fn key(&self) -> String {
        format!("stl-{}", self.id)
    }
    pub fn display(&self) -> impl Iterator<Item = &Mesh> {
        self.source.render.get().map(|r| &r.mesh).into_iter()
    }
    pub fn extend_bounds(&self, lo: &mut [f32; 3], hi: &mut [f32; 3]) {
        if let Some(r) = self.source.render.get() {
            for k in 0..3 {
                lo[k] = lo[k].min(r.bounds.0[k] as f32);
                hi[k] = hi[k].max(r.bounds.1[k] as f32);
            }
        }
    }
}

pub(super) fn validate(meshes: &[Stl]) -> Result<()> {
    let mut ids = std::collections::BTreeSet::new();
    let mut total = 0;
    for m in meshes {
        if m.id == 0
            || !ids.insert(m.id)
            || m.name.trim().is_empty()
            || m.name.chars().count() > 100
        {
            return Err("Некорректная запись сетки STL".into());
        }
        if m.source.render.get().is_none() {
            let r = Source::build(&m.source.bytes()?, m.source.unit)?;
            let _ = m.source.render.set(r);
        }
        total += m.display().map(|m| m.triangles.len()).sum::<usize>();
        if total > MAX_TRIANGLES {
            return Err("Суммарно в сетках STL допустимо до 1 000 000 треугольников".into());
        }
    }
    Ok(())
}
impl Document {
    pub(super) fn visible_stls(&self) -> impl Iterator<Item = &Stl> {
        self.views
            .meshes
            .iter()
            .filter(|m| self.views.tree.visible(&m.key(), true))
    }
    pub(super) fn no_extra_geometry(&self) -> bool {
        self.views.modules.empty() && self.visible_stls().next().is_none()
    }
    fn mesh_title(&self, m: &Stl) -> String {
        self.views.tree.title(&m.key(), &m.name)
    }
}

enum Job {
    File {
        path: PathBuf,
        unit: f64,
        convert: bool,
        repair: bool,
    },
    Convert {
        mesh: Stl,
        repair: bool,
        keep: bool,
    },
}
enum Prepared {
    Mesh(String, Arc<Source>),
    Bodies(Vec<Solid>, Option<(u64, bool)>),
}
impl Job {
    fn prepare(self) -> Result<Prepared> {
        solidcraft_engine::cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
        match self {
            Self::Convert { mesh, repair, keep } => {
                convert(&mesh.source, &mesh.name, repair, Some((mesh.id, keep)))
            }
            Self::File {
                path,
                unit,
                convert: solid,
                repair,
            } => {
                if !path.is_file() {
                    return Err("Выберите существующий файл".into());
                }
                let name: String = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .trim()
                    .chars()
                    .take(80)
                    .collect();
                let name = if name.is_empty() {
                    "Модель".to_owned()
                } else {
                    name
                };
                match extension(&path).as_str() {
                    "stl" => {
                        let source = Source::load(&path, unit)?;
                        if solid {
                            convert(&source, &name, repair, None)
                        } else {
                            Ok(Prepared::Mesh(name, source))
                        }
                    }
                    "step" | "stp" if !solid => {
                        let mut s = Box::new(Session::default());
                        s.execute(
                            "file.insert_step",
                            &json!({"path":std::path::absolute(path)?, "link":false, "flatten":true}),
                        )
                        .map_err(|e| format!("Не удалось прочитать STEP. {e}"))?;
                        bodies(&mut s, &name, None, false)
                    }
                    _ => Err("Проверьте формат выбранного файла".into()),
                }
            }
        }
    }
}
fn convert(
    source: &Source,
    name: &str,
    repair: bool,
    original: Option<(u64, bool)>,
) -> Result<Prepared> {
    let mut s = source.session()?;
    let names: Vec<_> = s
        .model
        .state()
        .bodies
        .iter()
        .map(|b| b.name.to_string())
        .collect();
    if names.is_empty() {
        return Err("Не удалось построить сетку для преобразования".into());
    }
    for body in names {
        s.execute("mesh.convert", &json!({"body":body,"repair":repair}))
            .map_err(|e| {
                let hint = if repair {
                    "Проверьте отверстия и самопересечения в исходной сетке."
                } else {
                    "Проверьте замкнутость сетки или включите исправление."
                };
                format!("Не удалось получить твёрдое тело. {hint} {e}")
            })?;
    }
    bodies(&mut s, name, original, true)
}
// Store large imported B-reps compactly. The same snapshot operation replays
// both old, uncompressed files and embedded geometry, with a bounded inflate.
pub(super) fn snapshot_json(record: &str) -> Result<std::borrow::Cow<'_, [u8]>> {
    if let Some(data) = record.strip_prefix("zlib:") {
        let compressed = STANDARD.decode(data)?;
        Ok(read_limited(ZlibDecoder::new(&compressed[..]))?.into())
    } else if record.len() <= 8_000_000 {
        Ok(record.as_bytes().into())
    } else {
        Err("Слишком большой объём геометрии".into())
    }
}

// Rc fields stay on the UI thread. The worker does the full snapshot validation,
// tessellation and volume calculation before sending the owned geometry.
struct Solid {
    title: String,
    record: String,
    body: solidarcad_step::Body,
    volume: f64,
    mesh: Mesh,
    local_box: Option<BodyBox>,
    warning: bool,
    pieces: usize,
}
pub(super) fn pack_solid(raw: Vec<u8>) -> Result<String> {
    if raw.len() as u64 > MAX_BYTES {
        return Err("Геометрия одного тела превышает 64 МБ".into());
    }
    Ok(if raw.len() > 64_000 {
        let mut zip = ZlibEncoder::new(Vec::new(), Compression::fast());
        zip.write_all(&raw)?;
        format!("zlib:{}", STANDARD.encode(zip.finish()?))
    } else {
        String::from_utf8(raw)?
    })
}
impl Solid {
    fn build(
        title: String,
        body: &solidcraft_engine::kernel::Body,
        warning: bool,
        pieces: usize,
    ) -> Result<Self> {
        let raw = serde_json::to_vec(&body.try_record()?)?;
        let record = pack_solid(raw)?;
        let p = model3::record_part(record.clone(), 1).map_err(|e| format!("«{title}». {e}"))?;
        Ok(Self {
            title,
            record,
            body: Rc::try_unwrap(p.local_body).map_err(|_| "Не удалось передать тело")?,
            volume: p.volume,
            mesh: p.mesh,
            local_box: p.local_box,
            warning,
            pieces,
        })
    }
    fn into_part(self, id: u64) -> Part {
        let mut spec = model3::record_profile(self.record, id);
        spec.component.name = self.title;
        Part {
            local_box: self.local_box,
            local_shape: Default::default(),
            mesh_box: Default::default(),
            finish_cache: Default::default(),
            world_box: Default::default(),
            pick_body: Default::default(),
            local: None,
            local_body: Rc::new(self.body),
            array_record: Default::default(),
            world_body: Default::default(),
            spec,
            mesh: self.mesh,
            step: Default::default(),
            volume: self.volume,
        }
    }
}
fn bodies(
    s: &mut Session,
    name: &str,
    original: Option<(u64, bool)>,
    from_mesh: bool,
) -> Result<Prepared> {
    use solidcraft_engine::kernel;
    s.model.settle_import_checks();
    let state = s.model.state();
    let count = state.bodies.len();
    if count == 0 {
        return Err("В файле нет твёрдых тел".into());
    }
    if count > 10_000 {
        return Err("В файле больше 10 000 деталей".into());
    }
    // A project has 100 body slots. For large STEP assemblies only, pack
    // disjoint pieces together. Never boolean-fuse touching or overlapping parts.
    let buckets = if count <= 100 { count } else { 32 };
    let mut groups = Vec::new();
    for i in 0..buckets {
        groups.push((i..count).step_by(buckets).collect::<Vec<_>>());
    }
    groups.reverse();
    let mut items = Vec::new();
    let mut total = 0;
    while let Some(ids) = groups.pop() {
        if progress::cancelled() {
            return Err("Импорт отменён".into());
        }
        progress::item(Some((
            name,
            items.iter().map(|s: &Solid| s.pieces).sum::<usize>() + 1,
            count,
        )));
        if items.len() + groups.len() >= 100 {
            return Err("Не удалось разместить все детали STEP в пределах 100 тел".into());
        }
        let first = &state.bodies[ids[0]];
        let joined;
        let body = if ids.len() == 1 {
            &first.body
        } else {
            let parts = ids
                .iter()
                .map(|&i| state.bodies[i].body.clone())
                .collect::<Vec<_>>();
            if let Some(out) = kernel::union_apart(&parts)? {
                joined = out;
                &joined
            } else {
                let (a, b) = ids.split_at(ids.len() / 2);
                groups.push(b.to_vec());
                groups.push(a.to_vec());
                continue;
            }
        };
        let warning = !body.validity().is_empty();
        if body.is_mesh() || (from_mesh && warning) {
            return Err(format!(
                "Объект «{}» не образует корректное замкнутое тело",
                first.name
            )
            .into());
        }
        let title = if count == 1 {
            name.to_string()
        } else if ids.len() > 1 {
            format!("{name} · группа {}", items.len() + 1)
        } else {
            format!("{name} · {}", first.name)
        };
        let title = title.replace(['\n', '\r'], " ").chars().take(96).collect();
        let solid = Solid::build(title, body, warning, ids.len())?;
        total += solid.record.len();
        if total > 32_000_000 {
            return Err("Геометрия превышает 32 МБ после сжатия".into());
        }
        items.push(solid);
    }
    Ok(Prepared::Bodies(items, original))
}

impl Editor {
    fn accept_exchange(&mut self, prepared: Prepared) -> Result<()> {
        let mut doc = self.doc.clone();
        let message = match prepared {
            Prepared::Mesh(name, source) => {
                let id = doc
                    .views
                    .meshes
                    .iter()
                    .map(|m| m.id)
                    .max()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or("Недопустимый номер сетки")?;
                let count = source.render.get().map_or(0, |r| r.mesh.triangles.len());
                doc.views.meshes.push(Stl { id, name, source, lattice:None });
                validate(&doc.views.meshes)?;
                format!("Сетка STL добавлена · треугольников {count}")
            }
            Prepared::Bodies(items, original) => {
                if doc.parts.len() + items.len() > 100 {
                    return Err("Превышен предел 100 тел".into());
                }
                let count = items.len();
                let warned = items.iter().any(|item| item.warning);
                let grouped = items.iter().any(|item| item.pieces > 1);
                for item in items {
                    doc.parts.push(Rc::new(item.into_part(doc.next_id())));
                    doc.selected = Some(doc.parts.len() - 1);
                }
                if let Some((id, keep)) = original {
                    let i = doc
                        .views
                        .meshes
                        .iter()
                        .position(|m| m.id == id)
                        .ok_or("Сетка уже удалена")?;
                    let key = doc.views.meshes[i].key();
                    if keep {
                        doc.views.tree.shown.insert(key, false);
                    } else {
                        doc.views.meshes.remove(i);
                        doc.views.tree.forget(&key);
                    }
                }
                doc.solve()?;
                if warned {
                    format!("Добавлено тел · {count}. В STEP есть дефекты, проверьте геометрию.")
                } else if grouped {
                    format!("STEP добавлен · {count} тел. Раздельные детали сгруппированы.")
                } else {
                    format!("Добавлено твёрдых тел · {count}")
                }
            }
        };
        doc.bytes()?;
        self.change(doc);
        self.navigate(WorkspaceMode::Model);
        self.shell.hide_left = false;
        self.shell.tree_filter.clear();
        self.solo = false;
        self.camera = Camera::default();
        self.texture = None;
        self.message = message;
        Ok(())
    }
}
