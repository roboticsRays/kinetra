//! Typed construction references. A placement is tentative until the user applies it.
use super::*;
use crate::view::Projection;
use serde_json::{Value as V, json};
mod handles;
mod panel;
mod picks;

type Q = [f64; 3];
const XYZ: [Q; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
fn add(a: Q, b: Q, t: f64) -> Q {
    std::array::from_fn(|i| a[i] + b[i] * t)
}
fn sub(a: Q, b: Q) -> Q {
    add(a, b, -1.)
}
fn dot(a: Q, b: Q) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: Q) -> f64 {
    dot(a, a).sqrt()
}
fn norm(a: Q) -> Q {
    let l = len(a).max(1e-14);
    a.map(|v| v / l)
}
fn cross3(a: Q, b: Q) -> Q {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn basis(n: Q) -> [Q; 2] {
    let x = norm(cross3(if n[2].abs() > 0.95 { XYZ[1] } else { XYZ[2] }, n));
    [x, norm(cross3(n, x))]
}
fn project(r: Rect, p: Projection, q: Q) -> Pos2 {
    let [x, y, _] = p.point(q.map(|v| v as f32));
    r.min + vec2(x, y)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Need {
    Plane,
    Face,
    Curve,
    Line,
    Vertex,
    Center,
    Direction,
    Location,
}
use Need::*;
impl Need {
    fn label(self) -> &'static str {
        match self {
            Plane => "Плоскость",
            Face => "Грань",
            Curve => "Траектория",
            Line => "Ребро",
            Vertex => "Точка",
            Center => "Окружность",
            Direction => "Направление",
            Location => "Положение",
        }
    }
}
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Anchor {
    value: V,
    at: Q,
    dir: Q,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    face: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tangent: Option<Q>,
    // Re-acquired on selection. Never write display tessellation into a project.
    #[serde(skip)]
    line: Vec<Q>,
}
impl Anchor {
    fn new(value: V, at: Q, dir: Q) -> Self {
        Self {
            value,
            at,
            dir,
            ..Default::default()
        }
    }
    fn plane_direction(&self, i: usize) -> Q {
        if let Some(u) = self.tangent {
            let v = norm(cross3(self.dir, u));
            if len(v) > 0.99 {
                return [norm(cross3(v, self.dir)), v][i];
            }
        }
        basis(self.dir)[i]
    }
    fn label(&self) -> &str {
        let v = &self.value;
        if let Some(name) = v["plane"]
            .as_str()
            .or(v["axis"].as_str())
            .or(v["construct_point"].as_str())
        {
            return name;
        }
        if v.get("samples").is_some() || v.get("end").is_some() {
            "Эскиз"
        } else if v.get("face").is_some() {
            "Грань"
        } else if v.get("edge").is_some() {
            "Ребро"
        } else if v.get("vertex").is_some() {
            "Вершина"
        } else if v.get("dir").is_some() {
            "Ось"
        } else if v.get("plane").is_some() {
            "Плоскость"
        } else {
            "Точка"
        }
    }
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Settings {
    refs: [Option<Anchor>; 3],
    mode: usize,
    direction: usize,
    chain: bool,
    value: f64,
}
impl Settings {
    // Projects created before the graphical editor stored just the command
    // arguments. Keep expression-based and custom definitions in the raw editor.
    fn legacy(kind: &str, args: &V) -> Option<Self> {
        let fields: &[&str] = match kind {
            "plane.at_angle" => &["axis"],
            "plane.offset" => &["base"],
            "plane.tangent" | "axis.through_cylinder" => &["face"],
            "plane.midplane" | "axis.two_planes" | "plane.two_edges" | "point.two_edges"
            | "axis.two_points" => &["a", "b"],
            "plane.three_points" | "point.three_planes" => &["a", "b", "c"],
            "plane.along_path" | "point.along_path" => &["path"],
            "axis.normal_to_face" => &["face", "point"],
            "axis.edge" => &["edge"],
            "point.vertex" => &["point"],
            "point.center" => &["of"],
            "point.edge_plane" => &["edge", "plane"],
            _ => return None,
        };
        let mut cfg = Self::default();
        cfg.value = match kind {
            "plane.at_angle" => args["angle"].as_str()?.strip_suffix(" deg")?.parse().ok()?,
            "plane.offset" => args["offset"].as_f64()?,
            "plane.along_path" | "point.along_path" => args["t"].as_f64()?,
            _ => 0.,
        };
        if args.as_object()?.len()
            != fields.len()
                + usize::from(matches!(
                    kind,
                    "plane.at_angle" | "plane.offset" | "plane.along_path" | "point.along_path"
                ))
        {
            return None;
        }
        for (i, key) in fields.iter().enumerate() {
            let v = args.get(key)?;
            let p = ["point", "vertex", "face", "edge"]
                .into_iter()
                .find_map(|k| v.get(k))?;
            cfg.refs[i] = Some(Anchor::new(
                v.clone(),
                serde_json::from_value(p.clone()).ok()?,
                [0.; 3],
            ));
        }
        Some(cfg)
    }
}
#[derive(Default)]
pub(super) struct Construction {
    params: Settings,
    slot: Option<usize>,
    edit: Option<usize>,
    projection: Option<Projection>,
    hover: Option<Anchor>,
    cache: Option<(Rect, Pos2, crate::view::Camera, Need, usize)>,
    path: Vec<Q>,
    length: f64,
    movement: Option<handles::Movement>,
    coords: [String; 3],
    flipped: [bool; 2],
    world: bool,
}
impl Editor {
    pub(in crate::editor) fn replaced_construction(&self) -> Option<usize> {
        let d = self.sk_ui.solid.direct.as_ref()?;
        if d.preview && d.trial.is_some() {
            d.geo.edit
        } else {
            None
        }
    }
    pub(in crate::editor) fn construction_scene(&mut self, proj: Option<Projection>) -> bool {
        if let Some(d) = self.sk_ui.solid.direct.as_mut()
            && !d.shape()
        {
            d.geo.projection = proj;
            return true;
        }
        false
    }
    pub(in crate::editor) fn edit_construction(&mut self, i: usize) -> bool {
        let Some((key, args)) = self.doc.views.datum_definition(i) else {
            return false;
        };
        let Some(kind) = key.strip_prefix("construct.") else {
            return false;
        };
        let Some(row) = cat::CONSTRUCT
            .iter()
            .find(|r| r.0.strip_prefix('%') == Some(kind))
        else {
            return false;
        };
        let Some(mut cfg) = serde_json::from_value::<Settings>(args["_controls"].clone())
            .ok()
            .or_else(|| Settings::legacy(kind, args))
        else {
            return false;
        };
        for a in cfg.refs.iter_mut().flatten() {
            picks::restore(self, a);
        }
        if cfg.direction > 1
            || cfg.mode > 2
            || !cfg.value.is_finite()
            || cfg
                .refs
                .iter()
                .flatten()
                .any(|a| !a.value.is_object() || a.at.iter().chain(&a.dir).any(|x| !x.is_finite()))
        {
            return false;
        }
        self.start_direct(&row.0[1..]);
        let d = self.sk_ui.solid.direct.as_mut().unwrap();
        d.direction = cfg.direction;
        d.chain = cfg.chain;
        d.input = cfg.value.to_string().replace('.', ",");
        d.geo.edit = Some(i);
        d.geo.params = cfg;
        d.geo.slot = d.missing();
        true
    }
}
impl Edit {
    pub(super) fn init_construction(&mut self, e: &Editor) {
        self.geo.slot = Some(0);
        if self.key == "ucs" {
            self.geo.coords = e
                .doc
                .local_frame()
                .0
                .map(|v| v.to_string().replace('.', ","));
        } else if self.key == "plane.offset"
            && let Some(h) = e.current_hit().filter(|h| !h.is_cut())
        {
            self.select_anchor(0, picks::face(e, h));
        }
    }
    pub(super) fn reset_construction(&mut self, e: &Editor, key: &'static str) {
        let index = self.geo.edit;
        *self = Self::new(key, self.rev);
        self.geo.edit = index;
        if !self.shape() {
            self.init_construction(e);
            self.geo.params.refs = Default::default();
            self.geo.slot = Some(0);
        }
    }
    fn needs(&self) -> &'static [Need] {
        match self.key {
            "ucs" => &[Location, Direction, Direction],
            "plane.offset" | "plane.perpendicular" if self.geo.params.mode == 1 => &[Plane, Vertex],
            "plane.offset" => &[Plane],
            "plane.perpendicular" => &[Plane],
            "plane.at_angle" | "axis.edge" => &[Line],
            "plane.tangent" if self.geo.params.mode == 1 => &[Face, Plane],
            "plane.tangent" | "axis.through_cylinder" => &[Face],
            "axis.normal_to_face" => &[Plane, Location],
            "point.center" => &[Center],
            "plane.along_path" | "point.along_path" if self.geo.params.mode == 2 => {
                &[Curve, Vertex]
            }
            "plane.along_path" | "point.along_path" => &[Curve],
            "plane.two_edges" | "point.two_edges" => &[Line, Line],
            "point.edge_plane" => &[Line, Plane],
            "plane.midplane" | "axis.two_planes" => &[Plane, Plane],
            "point.three_planes" => &[Plane, Plane, Plane],
            "plane.three_points" => &[Vertex, Vertex, Vertex],
            "axis.two_points" => &[Vertex, Vertex],
            _ => &[Vertex],
        }
    }
    fn missing(&self) -> Option<usize> {
        (0..self.needs().len()).find(|&i| self.geo.params.refs[i].is_none())
    }
    pub(super) fn supports_ready(&self) -> bool {
        self.key == "ucs" || self.missing().is_none()
    }
    fn select_anchor(&mut self, i: usize, a: Anchor) {
        if i == 0 {
            self.geo.path.clear();
            if self.key == "ucs" {
                self.geo.coords = a.at.map(|v| format!("{v:.5}").replace('.', ","));
            }
            if self.key == "axis.normal_to_face" {
                self.geo.params.refs[1] = None;
            }
        }
        if i == 0
            && self.key.ends_with("along_path")
            && a.value.get("edge").is_none()
            && a.value.get("end").is_none()
            && a.value.get("samples").is_none()
            && self.geo.params.mode == 0
        {
            self.geo.params.mode = 1;
            self.input = "0,00".into();
        }
        self.geo.params.refs[i] = Some(a);
        self.geo.slot = if self.key == "ucs" {
            (i < 2).then_some(i + 1)
        } else {
            self.missing()
        };
        self.geo.cache = None;
        self.dirty = true;
    }
    fn dimension_type(&self) -> Option<(&'static str, &'static str)> {
        match (self.key, self.geo.params.mode) {
            ("plane.at_angle" | "plane.tangent", _) => Some(("Угол", "°")),
            ("plane.offset" | "plane.perpendicular", 0) => Some(("Расстояние", "мм")),
            ("plane.along_path" | "point.along_path", 0) => Some(("Доля пути", "")),
            ("plane.along_path" | "point.along_path", 1) => Some(("Расстояние", "мм")),
            ("plane.along_path" | "point.along_path", 2) => Some(("Смещение", "мм")),
            _ => None,
        }
    }
    pub(super) fn construction_prompt(&self) -> &'static str {
        if let Some(i) = self.geo.slot
            && let Some(k) = self.needs().get(i)
        {
            return match k {
                Plane if self.key == "plane.perpendicular" || self.key == "axis.normal_to_face" => {
                    "Выберите грань или плоскость"
                }
                Plane => "Выберите плоскую грань или плоскость",
                Face if self.key == "axis.through_cylinder" => {
                    "Выберите поверхность цилиндра, конуса или тора"
                }
                Face if self.key == "plane.tangent" => {
                    "Выберите точку касания на криволинейной грани"
                }
                Face => "Выберите грань в точке построения",
                Curve => "Выберите ребро, линию эскиза или ось",
                Line => "Выберите прямое ребро или ось",
                Vertex => "Выберите вершину или точку",
                Center => "Выберите окружность, дугу, сферу или тор",
                Direction if i == 1 => "Задайте ось Z по ребру или нормали к грани",
                Direction => "Укажите направление оси X",
                Location if self.key == "ucs" => "Выберите начало координат или введите X, Y, Z",
                Location => "Укажите точку на выбранной поверхности",
            };
        }
        match self.dimension_type() {
            Some((_, "°")) => "Потяните круговую стрелку или введите угол",
            Some(_) => "Потяните стрелку или введите размер",
            None => "Перетащите синюю точку, чтобы заменить опору",
        }
    }
    fn ucs(&self, e: &Editor) -> Result<Document> {
        let mut doc = e.doc.clone();
        let mut o = [0.; 3];
        for (v, t) in o.iter_mut().zip(&self.geo.coords) {
            *v = t
                .trim()
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| "Проверьте координаты начала")?;
        }
        let old = if self.geo.world {
            XYZ
        } else {
            doc.local_frame().1
        };
        let z = self.geo.params.refs[1]
            .as_ref()
            .map_or(old[2], |a| norm(a.dir));
        let z = if self.geo.flipped[0] {
            z.map(|a| -a)
        } else {
            z
        };
        let x = self.geo.params.refs[2].as_ref().map_or_else(
            || {
                if dot(old[0], z).abs() > 0.99999 {
                    old[1]
                } else {
                    old[0]
                }
            },
            |a| a.dir,
        );
        let x = if self.geo.flipped[1] {
            x.map(|a| -a)
        } else {
            x
        };
        let y = norm(cross3(z, x));
        if len(y) < 0.99 {
            return Err("Оси X и Z не должны быть параллельны".into());
        }
        if self.geo.world
            && self.geo.params.refs[1..].iter().all(Option::is_none)
            && self.geo.flipped == [false; 2]
        {
            doc.set_local_frame(o, 0, 1)?;
        } else {
            doc.orient_frame(o, [cross3(y, z), y, z])?;
        }
        Ok(doc)
    }
    fn path_placement(&self, t: f64) -> Option<(Q, Q)> {
        let points = &self.geo.path;
        if points.len() < 2 {
            return None;
        }
        let f = t * (points.len() - 1) as f64;
        let i = (f as usize).min(points.len() - 2);
        let d = sub(points[i + 1], points[i]);
        Some((add(points[i], d, f - i as f64), norm(d)))
    }
    fn path_fraction(&self) -> f64 {
        match self.geo.params.mode {
            1 => self.number().unwrap_or_default() / self.geo.length.max(1e-12),
            2 => {
                self.geo.params.refs[1]
                    .as_ref()
                    .map_or(0., |a| closest_fraction(&self.geo.path, a.at))
                    + self.number().unwrap_or_default() / self.geo.length.max(1e-12)
            }
            _ => self.number().unwrap_or_default(),
        }
    }
    fn arguments(&self, value: f64) -> Result<V> {
        let cfg = &self.geo.params;
        let first = cfg.refs[0].as_ref().ok_or("Выберите опору")?;
        let [a, b, c] = cfg
            .refs
            .each_ref()
            .map(|r| r.as_ref().map_or(&V::Null, |a| &a.value));
        let mut args = match self.key {
            "plane.at_angle" => {
                json!({"axis":a.get("axis").unwrap_or(a),"angle":format!("{value} deg")})
            }
            "plane.offset" => {
                let mut base = a.get("plane").unwrap_or(a).clone();
                if let Some(face) = first.face {
                    base["index"] = json!(face);
                } else if a.get("face").is_some() {
                    base = json!({"face":first.at});
                }
                if cfg.mode == 1 {
                    json!({"base":base,"through":b})
                } else {
                    json!({"base":base,"offset":value})
                }
            }
            "plane.perpendicular" => {
                let normal = first.plane_direction(self.direction);
                let base = json!({"origin":first.at,"normal":normal});
                if cfg.mode == 1 {
                    json!({"base":base,"through":b})
                } else {
                    json!({"base":base,"offset":value})
                }
            }
            "plane.tangent" => {
                if cfg.mode == 0 && value == 0. {
                    json!({"face":a})
                } else {
                    let reference = if cfg.mode == 0 {
                        json!({"plane":{"origin":first.at,"normal":first.dir}})
                    } else {
                        b.clone()
                    };
                    json!({"face":a,"reference":reference,"angle":format!("{value} deg")})
                }
            }
            "axis.through_cylinder" => json!({"face":a}),
            "plane.midplane" | "axis.two_planes" | "plane.two_edges" | "point.two_edges"
            | "axis.two_points" => json!({"a":a,"b":b}),
            "plane.three_points" | "point.three_planes" => json!({"a":a,"b":b,"c":c}),
            "plane.along_path" | "point.along_path" => {
                let t = self.path_fraction();
                let plane = self.key.starts_with("plane.");
                if !t.is_finite() || (t * self.geo.length).abs() > 1e6 {
                    return Err("Расстояние превышает допустимый предел".into());
                }
                let args = if (0.0..=1.).contains(&t) && a.get("edge").is_some() {
                    let mut args = json!({"path":a,"t":t,"chain":self.chain});
                    if plane {
                        args["orientation"] = json!(if self.direction == 0 {
                            "across"
                        } else {
                            "along"
                        });
                    }
                    args
                } else {
                    // The native along-path command is bounded. Outside the path,
                    // continue along the end tangent; keep the original selection.
                    let (p, dir) = self.path_placement(t).ok_or("Не задана траектория")?;
                    if plane {
                        let normal = if self.direction == 0 {
                            dir
                        } else {
                            basis(dir)[1]
                        };
                        json!({"base":{"origin":p,"normal":normal},"offset":0.})
                    } else {
                        json!({"point":{"point":p}})
                    }
                };
                args
            }
            "axis.normal_to_face" => json!({"face":a,"point":b}),
            "axis.edge" if a.get("dir").is_some() => {
                json!({"a":{"point":first.at},"b":{"point":add(first.at,first.dir,1.)}})
            }
            "axis.edge" => json!({"edge":a}),
            "point.vertex" => json!({"point":a}),
            "point.center" => json!({"of":a}),
            "point.edge_plane" => json!({"edge":a,"plane":b}),
            _ => return Err("Неизвестный метод построения".into()),
        };
        args["_controls"] = serde_json::to_value(cfg)?;
        Ok(args)
    }
    fn build_construction(&mut self, e: &Editor) -> Result<Option<Document>> {
        if self.key == "ucs" {
            return self.ucs(e).map(Some);
        }
        if self.key.ends_with("along_path")
            && self.geo.path.is_empty()
            && let Some(a) = &self.geo.params.refs[0]
        {
            let path = if a.value.get("edge").is_some() {
                e.doc.construction_path(a.value.clone(), self.chain)?
            } else if let Some(samples) = a.value.get("samples") {
                by_length(&serde_json::from_value::<Vec<Q>>(samples.clone())?)?
            } else if let Some(end) = a.value.get("end") {
                vec![a.at, serde_json::from_value(end.clone())?]
            } else {
                vec![a.at, add(a.at, a.dir, 100.)]
            };
            self.geo.length = path.windows(2).map(|p| len(sub(p[1], p[0]))).sum();
            if self.geo.length < 1e-8 {
                return Err("Длина траектории равна нулю".into());
            }
            self.geo.path = path;
        }
        if !self.full() {
            return Ok(None);
        }
        let value = if self.dimension_type().is_some() {
            self.number().ok_or("Введите конечное числовое значение")?
        } else {
            0.
        };
        self.geo.params.value = value;
        self.geo.params.direction = self.direction;
        self.geo.params.chain = self.chain;
        e.datum_trial(self.key, self.arguments(value)?, self.geo.edit)
            .map(Some)
    }
    pub(super) fn update_construction(&mut self, e: &Editor) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.trial = None;
        self.error.clear();
        match self.build_construction(e) {
            Ok(doc) => self.trial = doc.map(Box::new),
            Err(err) => self.error = err.to_string(),
        }
    }
}
fn by_length(path: &[Q]) -> Result<Vec<Q>> {
    if path.len() < 2 {
        return Err("Не задана траектория".into());
    }
    let mut distances = vec![0.];
    for pair in path.windows(2) {
        distances.push(distances.last().unwrap() + len(sub(pair[1], pair[0])));
    }
    let mut i = 0;
    Ok((0..=512)
        .map(|step| {
            let target = distances.last().unwrap() * step as f64 / 512.;
            while i + 2 < path.len() && distances[i + 1] < target {
                i += 1;
            }
            add(
                path[i],
                sub(path[i + 1], path[i]),
                (target - distances[i]) / (distances[i + 1] - distances[i]).max(1e-12),
            )
        })
        .collect())
}
fn closest_fraction(path: &[Q], p: Q) -> f64 {
    let mut best = (f64::INFINITY, 0.);
    for (i, pair) in path.windows(2).enumerate() {
        let d = sub(pair[1], pair[0]);
        let f = (dot(sub(p, pair[0]), d) / dot(d, d).max(1e-20)).clamp(0., 1.);
        let dist = len(sub(p, add(pair[0], d, f)));
        if dist < best.0 {
            best = (dist, (i as f64 + f) / (path.len() - 1) as f64);
        }
    }
    best.1
}

#[cfg(test)]
mod construction_tests;
