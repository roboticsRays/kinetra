//! Native measurements and datums evaluated against the current world-space B-reps.
mod snaps;
use super::*;
use kernel::api::record::Vec3 as P;
use serde_json::{Value as V, json};

use solidcraft_engine::{Session, cmd, doc::construct::ConstructGeom as Geom, kernel};
const DATUM: &[(&str, &str)] = &[
    ("construct.plane.offset", "Смещённая плоскость"),
    ("construct.plane.at_angle", "Плоскость под углом"),
    ("construct.plane", "Плоскость по элементам"),
    ("construct.axis", "Ось по элементам"),
    ("construct.point", "Точка по элементам"),
    ("construct.axis.through_cylinder", "Ось цилиндра"),
    ("construct.axis.normal_to_face", "Нормаль к грани"),
    ("construct.axis.two_planes", "Ось пересечения плоскостей"),
    ("construct.axis.two_points", "Ось через точки"),
    ("construct.axis.edge", "Ось ребра"),
    ("construct.point.vertex", "Точка в вершине"),
    ("construct.point.two_edges", "Пересечение рёбер"),
    ("construct.point.three_planes", "Пересечение плоскостей"),
    ("construct.point.center", "Центр окружности"),
    (
        "construct.point.edge_plane",
        "Пересечение ребра с плоскостью",
    ),
    ("construct.point.along_path", "Точка на пути"),
    ("construct.point.average", "Средняя точка"),
    ("construct.plane.midplane", "Средняя плоскость"),
    ("construct.plane.two_edges", "Плоскость по рёбрам"),
    ("construct.plane.axis_point", "Через ось и точку"),
    ("construct.plane.three_points", "Через три точки"),
    ("construct.plane.tangent", "Касательная плоскость"),
    ("construct.plane.along_path", "Плоскость на пути"),
    (
        "construct.plane.perpendicular",
        "Перпендикулярная плоскость",
    ),
    ("construct.plane.square_to_line", "Нормально к прямой"),
];
const REPORT: &[(&str, &str)] = &[
    ("inspect.center_of_mass", "Центр масс"),
    ("view.pick", "Пересечения лучей с телами"),
    ("inspect.free_occurrences", "Свободные компоненты"),
    ("inspect.compare_picture", "Сравнить с изображением"),
    ("inspect.fastener_rationalize", "Унификация крепежа"),
    ("inspect.sweep_clearance", "Зазоры при перемещении"),
    ("inspect.parameter_sweep", "Перебор значений параметра"),
    ("inspect.parameter_variants", "Варианты параметров"),
    ("parameters.graph", "Граф параметров и зависимости"),
    ("parameters.complete", "Подсказки для выражения"),
    ("assembly.mass_properties", "Масса и инерция сборки"),
    ("assembly.stability", "Устойчивость на опорах"),
    ("model.body_features", "Операции тела"),
    ("model.threads", "Построенные резьбы"),
    ("inspect.measure", "Масса и геометрия"),
    ("model.faces", "Грани"),
    ("model.edges", "Рёбра"),
    ("model.mesh", "Сетка"),
    ("model.control_net", "Контрольная сетка"),
    ("inspect.face_kernel_info", "Поверхность грани"),
    ("inspect.classify_points", "Принадлежность точек"),
    ("inspect.minimum_radius", "Минимальный радиус"),
    ("inspect.continuity", "Непрерывность"),
    ("inspect.control_net_check", "Проверка контрольной сетки"),
    ("inspect.holes", "Отверстия"),
    ("inspect.hole_stacks", "Группы отверстий"),
    ("inspect.machinability", "Обрабатываемость"),
    ("inspect.overhang.report", "Нависающие поверхности"),
    ("inspect.interference", "Пересечения"),
    ("inspect.clearance", "Зазоры"),
    ("inspect.compare", "Сравнить тела"),
    ("inspect.silhouette", "Силуэт"),
    ("inspect.tolerance_stack", "Размерная цепь"),
    ("inspect.socket_reach", "Доступ торцевого ключа"),
];
// The seam and a circular edge can share their endpoint. Supply a point
// strictly inside the desired edge to the native datum resolver.
fn snap_edge(part: &Part, q: [f64; 3], face: Option<u32>, key: &str) -> Option<[f64; 3]> {
    use kernel::api::body_values::EdgeCurveKind;
    let circle = matches!(key, "construct.point.center" | "inspect.socket_reach");
    let vertex = key == "construct.point.vertex";
    let any = matches!(
        key,
        "construct.plane.along_path" | "construct.point.along_path"
    );
    if !circle
        && !vertex
        && !any
        && !matches!(
            key,
            "construct.axis.edge"
                | "construct.point.two_edges"
                | "construct.point.edge_plane"
                | "construct.plane.two_edges"
                | "construct.plane.axis_point"
                | "construct.plane.perpendicular"
                | "construct.plane.square_to_line"
        )
    {
        return None;
    }
    let b = kernel::Body::from_record(part.body().ok()?.to_record().ok()?.0).ok()?;
    let dist = |v: &P| (v.x - q[0]).hypot(v.y - q[1]).hypot(v.z - q[2]);
    let mut best = None;
    let mut min = f64::INFINITY;
    for (j, (faces, pts)) in b.edge_faces_and_points().into_iter().enumerate() {
        if pts.len() < 2 || face.is_some_and(|id| !faces.contains(&id)) {
            continue;
        }
        let kind = b.edge_curve_kind(j);
        if circle && !matches!(kind, EdgeCurveKind::Circle { .. }) {
            continue;
        }
        let line = matches!(kind, EdgeCurveKind::Line);
        if !circle && !vertex && !any && !line {
            continue;
        }
        let a = pts[0];
        let z = *pts.last()?;
        let (p, d) = if vertex {
            let p = if dist(&a) < dist(&z) { a } else { z };
            (p, dist(&p))
        } else if line {
            let dir = z - a;
            let v = P::from(q) - a;
            let t = ((v.x * dir.x + v.y * dir.y + v.z * dir.z)
                / (dir.x * dir.x + dir.y * dir.y + dir.z * dir.z))
                .clamp(0.01, 0.99);
            let p = a + dir * t;
            (p, dist(&p))
        } else {
            if pts.len() < 3 {
                continue;
            }
            let p = pts[1..pts.len() - 1]
                .iter()
                .min_by(|a, b| dist(a).total_cmp(&dist(b)))?;
            (*p, dist(p))
        };
        if d < min {
            min = d;
            best = Some([p.x, p.y, p.z]);
        }
    }
    best
}
fn example(id: &str, b: &str, q: [f64; 3], index: u32) -> V {
    let a = json!({"point":[0,0,0]});
    let z = json!({"point":[0,0,10]});
    let p = json!({"point":[10,0,0]});
    let face = json!({"body":b,"face":q});
    let line = json!({"body":b,"edge":q});
    match id {
        "inspect.fastener_rationalize" => {
            json!({"max_orphan_count":2,"max_extension_mm":5,"placements":[{"family":"socket_head_cap_screw","size":"M6","length":20,"at":q}]})
        }
        "inspect.compare_picture" => json!({"view":"front","fit":"both","bodies":[b]}),
        "parameters.complete" => json!({"prefix":""}),
        "inspect.parameter_sweep" => json!({"parameter":"P1","from":5,"to":15,"steps":2}),
        "inspect.parameter_variants" => {
            json!({"variants":[{"name":"А","set":{"P1":12}},{"name":"Б","set":{"P1":16}}]})
        }
        "construct.plane.offset" => json!({"base":"XY","offset":10}),
        "construct.plane.at_angle" => json!({"base":"XY","axis":"X","angle":45}),
        "construct.axis.through_cylinder" | "construct.plane.tangent" => json!({"face":face}),
        "construct.axis.normal_to_face" => json!({"face":"XY","point":a}),
        "construct.axis.two_planes" | "construct.plane.midplane" => json!({"a":"XY","b":"YZ"}),
        "construct.axis.two_points" => json!({"a":a,"b":z}),
        "construct.axis.edge" => json!({"edge":line}),
        "construct.point.vertex" => json!({"point":{"body":b,"vertex":q}}),
        "construct.point.two_edges" | "construct.plane.two_edges" => {
            json!({"a":line,"b":{"body":b,"edge":[0,10,0]}})
        }
        "construct.point.three_planes" => json!({"a":"XY","b":"YZ","c":"XZ"}),
        "construct.point.center" => json!({"of":line}),
        "construct.point.edge_plane" => json!({"edge":line,"plane":"XY"}),
        "construct.point.along_path" | "construct.plane.along_path" => json!({"path":line,"t":0.5}),
        "construct.point.average" => json!({"points":[a,z,p]}),
        "construct.plane.axis_point" => json!({"axis":line,"point":z}),
        "construct.plane.three_points" => json!({"a":a,"b":p,"c":z}),
        "construct.plane.perpendicular" => json!({"line":line,"plane":"XY"}),
        "construct.plane.square_to_line" => json!({"line":line,"point":z}),
        "construct.axis" => json!({"refs":[a,z]}),
        "construct.point" => json!({"refs":["XY","YZ","XZ"]}),
        "construct.plane" => json!({"refs":[a,p,z]}),
        "assembly.stability" => {
            json!({"contacts":[{"point":[0,0,0]},{"point":[40,0,0]},{"point":[40,20,0]},{"point":[0,20,0]}]})
        }
        "model.body_features" | "model.faces" | "model.edges" | "model.mesh" => json!({"body":b}),
        "inspect.control_net_check" | "model.control_net" => json!({"body":b,"face":q}),
        "inspect.face_kernel_info" => json!({"body":b,"face":index}),
        "inspect.sweep_clearance" => {
            json!({"occurrence":b,"direction":[1,0,0],"from":0,"to":20,"step":1,"contact_tolerance":0.001})
        }
        "inspect.classify_points" => json!({"body":b,"points":[q]}),
        "inspect.socket_reach" => json!({"edge":q}),
        "inspect.tolerance_stack" => {
            json!({"contributors":[{"nominal":10,"tolerance":0.05},{"nominal":20,"tolerance":0.1}]})
        }
        _ => json!({}),
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Node {
    // Allocated only for construction axes used by associative arrays.
    #[serde(default, skip_serializing_if="Option::is_none")]
    axis_id: Option<u64>,
    key: String,
    args: V,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    extent: Option<[f64; 4]>,
    #[serde(skip)]
    geom: Option<Geom>,
}
fn check_extent(e: [f64; 4]) -> Result<()> {
    if !e.iter().all(|v| v.is_finite() && v.abs() <= 10_000_000.)
        || e[2] - e[0] < 0.001
        || e[3] - e[1] < 0.001
    {
        return Err("Пределы координат ±10 км, ширина и высота от 0,001 мм".into());
    }
    Ok(())
}
impl Node {
    // The kernel may place the plane origin far from its generating edge.
    // Recenter only the drawn patch, keeping the sketch coordinate frame intact.
    fn display_center(&self, p:kernel::api::record::Plane)->P{
        if self.extent.is_some(){return p.origin;}
        let anchor=match self.key.as_str(){
            "construct.plane.at_angle"=>self.args.pointer("/axis/edge"),
            "construct.plane.offset"=>self.args.pointer("/base/face"),
            "construct.plane.tangent"=>self.args.pointer("/face/face"),
            "construct.plane.perpendicular"=>self.args.pointer("/line/edge"),
            "construct.plane.two_edges"=>self.args.pointer("/a/edge"),
            "construct.plane.midplane"=>self.args.pointer("/a/face"),
            "construct.plane.three_points"=>self.args.pointer("/a/vertex"),
            _=>None,
        };
        let Some(q)=anchor.and_then(|v|serde_json::from_value::<[f64;3]>(v.clone()).ok()) else{return p.origin;};
        let d=P::from(q)-p.origin;
        let dot=|v:P|d.x*v.x+d.y*v.y+d.z*v.z;
        p.origin+p.x*dot(p.x)+p.y*dot(p.y)
    }
    fn bounds(&self, scale: f32) -> [f64; 4] {
        let r = (90. / scale.max(1e-5)) as f64;
        self.extent.unwrap_or([-r, -r, r, r])
    }
}
fn datum_frame(p: kernel::api::record::Plane) -> extrusion::Frame {
    [
        p.x,
        p.y,
        {
            let (a, b) = (p.x, p.y);
            P::new(
                a.y * b.z - a.z * b.y,
                a.z * b.x - a.x * b.z,
                a.x * b.y - a.y * b.x,
            )
        },
        p.origin,
    ]
    .map(|v| [v.x, v.y, v.z])
}
impl Document {
    pub(in crate::editor) fn sync_plane_sketches(&mut self) -> Result<bool> {
        fn uses(v: &V, name: &str) -> bool {
            match v {
                V::Object(o) => o.values().any(|x| uses(x, name)),
                V::Array(a) => a.iter().any(|x| uses(x, name)),
                V::String(s) => s == name,
                _ => false,
            }
        }
        let mut moved = false;
        for (&id, name) in &self.views.supports {
            if self.deferred_sketches.iter().any(|s| s.model_id == id) {
                continue;
            }
            let n = self
                .views
                .nodes
                .iter()
                .find(|n| &n.name == name)
                .ok_or_else(|| {
                    format!("Эскиз #{id} использует плоскость «{name}». Сначала отсоедините эскиз")
                })?;
            let Some(Geom::Plane(g)) = n.geom else {
                return Err(format!("Для эскиза #{id} нужна плоскость «{name}»").into());
            };
            for b in &self.parts {
                if b.spec.uses_sketch(id) && uses(&n.args, &format!("B{}", b.spec.model_id)) {
                    return Err(
                        format!("Эскиз #{id} зависит от собственного тела через «{name}»").into(),
                    );
                }
            }
            let sketch = self
                .sketches
                .iter_mut()
                .find(|s| s.model_id == id)
                .ok_or("Не найден эскиз опорной плоскости")?;
            let frame = datum_frame(g);
            if sketch.mount.is_none_or(|old| {
                old.iter()
                    .flatten()
                    .zip(frame.iter().flatten())
                    .any(|(a, b)| (a - b).abs() > 1e-9)
            }) {
                sketch.mount = Some(frame);
                moved = true;
            }
        }
        Ok(moved)
    }
    pub(in crate::editor) fn datum_axes(&self) -> impl Iterator<Item = (&str, [f64; 3], [f64; 3])> {
        self.views.nodes.iter().take(self.views.active_datums()).filter_map(|n| match n.geom {
            Some(Geom::Axis { origin, dir }) => Some((
                n.name.as_str(), [origin.x,origin.y,origin.z], [dir.x,dir.y,dir.z]
            )),
            _ => None,
        })
    }
    pub(in crate::editor) fn datum_planes(&self) -> impl Iterator<Item = (&str, extrusion::Frame)> {
        self.views.nodes.iter().filter_map(|n| match n.geom {
            Some(Geom::Plane(p)) => Some((n.name.as_str(), datum_frame(p))),
            _ => None,
        })
    }
}
pub(super) fn session(d: &Document) -> Result<Box<Session>> {
    session_with_placement(d, false, false)
}
pub(super) fn finished_session(d: &Document) -> Result<Box<Session>> {
    session_with_placement(d, false, true)
}
fn session_with_placement(
    d: &Document,
    as_components: bool,
    finished: bool,
) -> Result<Box<Session>> {
    cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
    let mut design = solidcraft_engine::doc::Document::new("Модель");
    atelier::parameters::install(&d.variables, &mut design)?;
    let replaced = if finished {
        d.replaced_stock()
    } else {
        Default::default()
    };
    for (row, part) in d.parts.iter().enumerate() {
        if replaced.contains(&part.spec.model_id) {
            continue;
        }
        let name = format!("B{}", part.spec.model_id);
        let b = kernel::Body::from_record(part.body()?.to_record()?.0)?;
        let item = kernel::NativeRecordBody {
            name: name.clone(),
            body: &b,
            issues: Vec::new(),
        };
        let sf = solidcraft_engine::io::native_records_import_feature(&name, &[item], &name)?;
        let owner = if as_components {
            let component =
                design.add_component(Some(&format!("Part_{}", part.spec.model_id)), 0)?;
            let placed = design
                .occurrences
                .iter_mut()
                .find(|o| o.component == component)
                .ok_or("Нет экземпляра компонента")?;
            placed.name = name.clone();
            placed.grounded = d.grounded(row);
            component
        } else {
            0
        };
        let f = design.add_feature_in(sf.kind, Some(&name), owner)?;
        design
            .feature_mut(f)
            .ok_or("Нет исходного тела")?
            .body_names = vec![name];
    }
    Ok(Box::new(Session::new(design)))
}
fn valid(key: &str, args: &V, list: &[(&str, &str)]) -> bool {
    if !list.iter().any(|e| e.0 == key)
        || !args.is_object()
        || args.to_string().len() > (if key == "view.pick" { 262144 } else { 16384 })
    {
        return false;
    }
    let mut check = args.clone();
    if matches!(
        key,
        "construct.point.along_path" | "construct.plane.along_path"
    ) {
        if let Some(path) = check.as_object_mut().unwrap().remove("path")
            && (!path.is_object() || atelier::unsafe_input(&path))
        {
            return false;
        }
    }
    !atelier::unsafe_input(&check)
}
impl Editor {
    fn pick_rays(&self, args: V) -> Result<V> {
        if !valid("view.pick", &args, REPORT)
            || args.as_object().unwrap().keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "rays"
                        | "all"
                        | "bodies"
                        | "pixels"
                        | "frame"
                        | "width"
                        | "height"
                        | "include_ghosted"
                        | "edges"
                        | "edge_px"
                )
            })
            || ["all", "include_ghosted", "edges"]
                .into_iter()
                .any(|k| args.get(k).is_some_and(|v| !v.is_boolean()))
        {
            return Err("Проверьте параметры лучей и пикселей".into());
        }
        let radius = match args.get("edge_px") {
            None => 6.,
            Some(v) => v
                .as_f64()
                .filter(|x| *x > 0. && *x <= 1e7)
                .ok_or("Радиус edge_px должен быть положительным числом до 10⁷")?
                as f32,
        };
        let array = |key: &str| -> Result<&[V]> {
            match args.get(key) {
                Some(v) => Ok(v
                    .as_array()
                    .ok_or("Нужен массив лучей или пикселей")?
                    .as_slice()),
                None => Ok(&[]),
            }
        };
        let pixels = array("pixels")?;
        let rays = array("rays")?;
        if !(1..=1024).contains(&(pixels.len() + rays.len())) {
            return Err("Укажите в сумме 1–1024 луча rays или точки pixels".into());
        }
        let frame = match args.get("frame") {
            Some(v) => match v.as_str() {
                Some("window") => "window",
                Some("model") => "model",
                _ => return Err("Укажите frame window или model".into()),
            },
            None if pixels.is_empty() => "rays",
            None => "window",
        };
        let (r, scale) = match frame {
            "window" => self
                .nav
                .scene_frame
                .ok_or("Сначала откройте область 3D-вида")?,
            "model" => {
                let dim = |key: &str, d: f64| -> Result<f32> {
                    let v = match args.get(key) {
                        None => d,
                        Some(x) => x.as_f64().ok_or("Размер кадра должен быть числом")?,
                    };
                    Ok(v.clamp(16., 8192.) as f32)
                };
                (
                    Rect::from_min_size(
                        Pos2::ZERO,
                        vec2(dim("width", 960.)?, dim("height", 600.)?),
                    ),
                    1.,
                )
            }
            _ => (Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.)), 1.),
        };
        let proj = self.scene_projection(r);
        let mut inputs = Vec::with_capacity(pixels.len() + rays.len());
        let mut positions = Vec::with_capacity(pixels.len());
        for pixel in pixels {
            let pair = pixel
                .as_array()
                .filter(|v| v.len() == 2)
                .ok_or("Пиксель задаётся парой [x, y]")?;
            let coordinate = |v: &V| -> Result<f32> {
                Ok(v.as_f64()
                    .filter(|x| x.abs() <= 1e7)
                    .ok_or("Недопустимая координата пикселя")? as f32
                    / scale)
            };
            let pos = pos2(coordinate(&pair[0])?, coordinate(&pair[1])?);
            let projected = proj.ok_or("Для выбора в кадре нужно видимое тело")?;
            positions.push(pos - r.min);
            let (origin, dir) = projected.ray((pos - r.min).into());
            inputs.push(json!({"origin":origin,"dir":dir}));
        }
        inputs.extend_from_slice(rays);
        let mut allowed = std::collections::BTreeSet::new();
        let names = self
            .doc
            .parts
            .iter()
            .enumerate()
            .map(|(i, b)| (format!("B{}", b.spec.model_id), i))
            .collect::<std::collections::BTreeMap<_, _>>();
        match &args["bodies"] {
            V::Null => allowed.extend(names.keys().cloned()),
            V::String(b) => {
                allowed.insert(b.clone());
            }
            V::Array(v) => {
                for b in v {
                    allowed.insert(b.as_str().ok_or("Укажите имена тел")?.to_owned());
                }
            }
            _ => return Err("Укажите имя или список имён тел".into()),
        }
        for b in &allowed {
            if !names.contains_key(b) {
                return Err(format!("Нет тела {b}").into());
            }
        }
        let include_others = args["include_ghosted"]
            .as_bool()
            .unwrap_or(self.nav.pick_others);
        allowed.retain(|b| {
            let i = names[b];
            self.in_scene(i) && (!self.solo || include_others || self.doc.selected == Some(i))
        });
        let mut engine = session_with_placement(&self.doc, true, false)?;
        if let Some((axis, t, rev)) = proj.and_then(|p| p.clip) {
            let mut origin = [0.; 3];
            let mut normal = [0.; 3];
            origin[axis] = t;
            normal[axis] = if rev { -1. } else { 1. };
            engine.execute(
                "inspect.section",
                &json!({"plane":{"origin":origin,"normal":normal}}),
            )?;
        }
        let mut query = json!({"bodies":allowed,"rays":inputs});
        if let Some(all) = args.get("all") {
            query["all"] = all.clone();
        }
        let mut report = engine.execute("view.pick", &query)?;
        report["frame"] = json!(frame);
        if !pixels.is_empty() {
            let rows = report["hits"]
                .as_array_mut()
                .filter(|rows| rows.len() == pixels.len() + rays.len())
                .ok_or("Нет результатов")?;
            // Keep world rays in native order. For single hits only ask for
            // the selected part at pixels that hit another body. Enumerating
            // all occluded parts can be expensive in large assemblies.
            if let Some(selected) = self
                .doc
                .selected
                .and_then(|i| self.doc.parts.get(i))
                .map(|b| format!("B{}", b.spec.model_id))
                .filter(|b| allowed.len() > 1 && allowed.contains(b))
            {
                if args["all"] == true {
                    for row in &mut rows[..pixels.len()] {
                        let group = row.as_array_mut().ok_or("Нет списка попаданий")?;
                        picking::prefer_coincident(
                            group,
                            |h| h["depth"].as_f64().unwrap_or(f64::INFINITY),
                            |h| h["body"] == selected,
                        );
                    }
                } else {
                    let indices = (0..pixels.len())
                        .filter(|&i| rows[i]["body"].is_string() && rows[i]["body"] != selected)
                        .collect::<Vec<_>>();
                    if !indices.is_empty() {
                        let rays = indices.iter().map(|&i| &inputs[i]).collect::<Vec<_>>();
                        let mut check = engine
                            .execute("view.pick", &json!({"bodies":[selected],"rays":rays}))?;
                        let choices = check["hits"]
                            .as_array_mut()
                            .filter(|h| h.len() == indices.len())
                            .ok_or("Нет результатов для выбранного тела")?;
                        for (i, candidate) in indices.into_iter().zip(choices) {
                            if let (Some(a), Some(b)) =
                                (rows[i]["depth"].as_f64(), candidate["depth"].as_f64())
                                && (a - b).abs() <= picking::TIE_MM
                            {
                                rows[i] = candidate.take();
                            }
                        }
                    }
                }
            }
            for (row, pixel) in rows.iter_mut().zip(pixels) {
                let hits = match row {
                    V::Array(a) => a.as_mut_slice(),
                    _ => std::slice::from_mut(row),
                };
                for v in hits {
                    if let Some(hit) = v.as_object_mut() {
                        hit.insert("pixel".into(), pixel.clone());
                        // A world ray uses record indices. Pixel picks use projected edges.
                        hit.remove("edge");
                        hit.remove("vertex");
                    }
                }
            }
            if args["all"] != true
                && args["edges"] != false
                && let Some(proj) = proj
            {
                snaps::annotate(
                    self, proj, scale, &allowed, &positions, radius, rows, pixels,
                );
            }
        }
        Ok(report)
    }
    fn size_plane(&mut self, i: usize, extent: Option<[f64; 4]>) -> Result<()> {
        let n = self.doc.views.nodes.get(i).ok_or("Нет построения")?;
        if !matches!(n.geom, Some(Geom::Plane(_))) {
            return Err("Выберите плоскость".into());
        }
        if let Some(v) = extent {
            check_extent(v)?;
        }
        if n.extent == extent {
            return Err("Этот размер уже установлен".into());
        }
        let mut d = self.doc.clone();
        d.views.nodes[i].extent = extent;
        self.change(d);
        Ok(())
    }
}
impl Views {
    pub(in crate::editor) fn related_datums(
        &self,
        ids: &std::collections::BTreeSet<u64>,
        selected: Option<usize>,
    ) -> std::collections::BTreeSet<&str> {
        fn reads<'a>(
            v: &V,
            ids: &std::collections::BTreeSet<u64>,
            names: &std::collections::BTreeSet<&'a str>,
        ) -> bool {
            match v {
                V::Object(o) => o.iter().any(|(key, value)| {
                    if key == "body" {
                        value
                            .as_str()
                            .and_then(|b| b.strip_prefix('B'))
                            .and_then(|i| i.parse::<u64>().ok())
                            .is_some_and(|id| ids.contains(&id))
                    } else {
                        reads(value, ids, names)
                    }
                }),
                V::Array(values) => values.iter().any(|value| reads(value, ids, names)),
                V::String(name) => names.contains(name.as_str()),
                _ => false,
            }
        }
        let mut names = std::collections::BTreeSet::new();
        for (i, node) in self.nodes.iter().enumerate() {
            if selected == Some(i) || reads(&node.args, ids, &names) {
                names.insert(node.name.as_str());
            }
        }
        names
    }
    pub(in crate::editor) fn pin_pattern_axis(&mut self, name: &str) -> Result<u64> {
        let next = self.nodes.iter().chain(&self.parked_nodes).filter_map(|n| n.axis_id)
            .max().unwrap_or(0).checked_add(1).ok_or("Недопустимый номер оси")?;
        let node = self.nodes.iter_mut().find(|n| n.name == name && matches!(n.geom,Some(Geom::Axis{..})))
            .ok_or("Не найдена вспомогательная ось массива")?;
        Ok(*node.axis_id.get_or_insert(next))
    }
    pub(in crate::editor) fn pattern_axis(&self, id: u64) -> Option<(&str,[f64;3],[f64;3])> {
        let node = self.nodes.iter().find(|n| n.axis_id == Some(id))?;
        let Geom::Axis { origin, dir } = node.geom.as_ref()? else {return None};
        Some((&node.name, [origin.x,origin.y,origin.z], [dir.x,dir.y,dir.z]))
    }
    pub(in crate::editor) fn remove_support(&mut self, i: usize) -> Result<()> {
        let n = self.nodes.get(i).ok_or("Построение не найдено")?;
        if self.supports.values().any(|name| name == &n.name) {
            return Err("Плоскость используется эскизом. Сначала отсоедините его.".into());
        }
        self.nodes.remove(i);
        Ok(())
    }
    pub(in crate::editor) fn active_datums(&self) -> usize {
        self.nodes.len()
    }
    pub(in crate::editor) fn datum_definition(&self, i: usize) -> Option<(&str, &V)> {
        let n = self.nodes.iter().chain(&self.parked_nodes).nth(i)?;
        Some((&n.key, &n.args))
    }
    pub(in crate::editor) fn datum_names(&self) -> impl Iterator<Item = &str> {
        self.nodes
            .iter()
            .chain(&self.parked_nodes)
            .map(|n| n.name.as_str())
    }
    pub(in crate::editor) fn show_datums(&mut self, active: usize) -> Result<()> {
        if active > self.nodes.len() + self.parked_nodes.len() {
            return Err("Потеряно построение".into());
        }
        self.nodes.append(&mut self.parked_nodes);
        self.parked_nodes = self.nodes.split_off(active);
        for n in &mut self.parked_nodes {
            n.geom = None;
        }
        Ok(())
    }
    pub(super) fn validate_node_list(&self) -> Result<()> {
        if self.nodes.len() + self.parked_nodes.len() > 64 {
            return Err("Не более 64 построений".into());
        }
        let mut names = std::collections::BTreeSet::new();
        let mut axis_ids = std::collections::BTreeSet::new();
        for n in self.nodes.iter().chain(&self.parked_nodes) {
            if n.axis_id.is_some_and(|id| id==0 || !axis_ids.insert(id)) {
                return Err("Повторяющийся или пустой номер оси".into());
            }
            if !valid(&n.key, &n.args, DATUM)
                || n.name.trim().is_empty()
                || n.name.len() > 160
                || !names.insert(&n.name)
            {
                return Err("Проверьте параметры и уникальность имён построений".into());
            }
            if let Some(extent) = n.extent {
                check_extent(extent)?;
            }
        }
        Ok(())
    }
}
impl Document {
    pub(in crate::editor) fn rebuild_datums(&mut self) -> Result<()> {
        self.views.validate_node_list()?;
        if self.views.nodes.is_empty() {
            return Ok(());
        }
        let mut s = session(self)?;
        for n in &mut self.views.nodes {
            let mut args = n.args.clone();
            // UI-only settings do not belong to the geometry command schema.
            let ui = args.as_object_mut().and_then(|o|o.remove("_controls"));
            let command=match n.key.as_str(){
                "construct.axis.edge" if ui.is_some() && args.get("a").is_some() => "construct.axis.two_points",
                "construct.plane.perpendicular" if ui.is_some() => "construct.plane.offset",
                "construct.plane.along_path" if ui.is_some() && args.get("base").is_some() => "construct.plane.offset",
                "construct.point.along_path" if ui.is_some() && args.get("point").is_some() => "construct.point.vertex",
                _=>&n.key,
            };
            if ui.is_some() && matches!(command,"construct.plane.two_edges"|"construct.point.two_edges"|"construct.point.edge_plane"){
                // A local straight line is not a world X/Y/Z reference. Give it
                // a native axis in this transient solve, not a document node.
                for field in ["a","b","edge"]{
                    let v=&args[field];
                    if let (Ok(o),Ok(d))=(serde_json::from_value::<[f64;3]>(v["origin"].clone()),serde_json::from_value::<[f64;3]>(v["dir"].clone())){
                        let end:[f64;3]=std::array::from_fn(|i|o[i]+d[i]);
                        let result=s.execute("construct.axis.two_points",&json!({"a":{"point":o},"b":{"point":end}}))?;
                        args[field]=json!({"axis":result["feature"].to_string()});
                    }
                }
            }
            args["name"] = json!(n.name);
            let result = s
                .execute(command, &args)
                .map_err(|e| format!("{} · {e}", n.name))?;
            let id = result["feature"].as_u64().ok_or("Нет номера построения")?;
            n.geom = Some(
                s.model
                    .state()
                    .construct
                    .iter()
                    .find(|g| g.feature == id)
                    .ok_or_else(|| format!("{} · построение невозможно", n.name))?
                    .geom
                    .clone(),
            );
            if let Some(v) = n.extent {
                if !matches!(n.geom, Some(Geom::Plane(_))) {
                    return Err("Границы применимы только к плоскости".into());
                }
                check_extent(v)?;
            }
        }
        Ok(())
    }
    pub(in crate::editor) fn select_edges(
        &self,
        i: usize,
        key: &str,
        edge: Option<usize>,
        face: Option<u32>,
        angle: u32,
        holes: bool,
    ) -> Result<Vec<usize>> {
        let part = self.parts.get(i).ok_or("Выберите тело")?;
        let name = format!("B{}", part.spec.model_id);
        let mut args = json!({"body":name});
        match key {
            "select.boundary" => {
                let f = face.ok_or("Выберите грань до начала обработки")?;
                args["faces"] = json!([f]);
                args["holes"] = json!(holes);
            }
            "select.sharp_edges" => args["angle_deg"] = json!(angle),
            "select.edge_loop" | "select.parallel_edges" => {
                let k = edge.ok_or("Щёлкните по исходному ребру")?;
                detail::EdgeKey::from(part.local(), k)?;
                args["edge"] = json!(k);
                if key == "select.edge_loop"
                    && let Some(f) = face
                {
                    args["face"] = json!(f);
                }
            }
            _ => return Err("Нет такой команды выбора".into()),
        }
        // Only the active body's topology is needed. The B-rep face/edge
        // indices are preserved by its rigid transform and native records.
        let mut s = session(&Document {
            parts: vec![part.clone()],
            ..Default::default()
        })?;
        s.execute(key, &args)?;
        let mut ids = Vec::new();
        for item in s.selected_items()? {
            if let solidcraft_engine::Sel::Edge { body, index, .. } = item
                && body == name
            {
                detail::EdgeKey::from(part.local(), index)?;
                if !ids.contains(&index) {
                    ids.push(index);
                }
            }
        }
        if ids.is_empty() {
            return Err("Подходящие рёбра не найдены".into());
        }
        Ok(ids)
    }
    fn report(&self, key: &str, args: &V) -> Result<V> {
        if !valid(key, args, REPORT) {
            return Err("Проверьте параметры анализа".into());
        }
        if key == "inspect.fastener_rationalize" {
            return fasteners(self, args);
        }
        if key == "inspect.compare_picture" {
            if args.as_object().unwrap().keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "view"
                        | "camera"
                        | "bodies"
                        | "fit"
                        | "rows"
                        | "reference"
                        | "crop_px"
                        | "crop_fraction"
                        | "part_fills_crop"
                )
            }) {
                return Err("Для сравнения выберите изображение без записи файлов".into());
            }
            let path =
                std::path::Path::new(args["reference"].as_str().ok_or("Укажите PNG или JPEG")?);
            let ext = path
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") || !path.is_file() {
                return Err("Укажите существующий файл PNG или JPEG".into());
            }
        }
        if key.starts_with("parameters.") || key.starts_with("inspect.parameter_") {
            return self.parameter_report(key, args);
        }
        if matches!(key, "model.body_features" | "model.threads") {
            return self.operation_report(key, args);
        }
        if matches!(key, "inspect.free_occurrences" | "inspect.sweep_clearance") {
            if self.parts.is_empty() {
                return Err("Нет деталей для расчёта".into());
            }
            if self.finished_parts().any(|(_, p)| {
                p.spec.component.mates.iter().any(|m| !m.disabled)
                    || p.spec
                        .component
                        .source
                        .as_ref()
                        .is_some_and(|link| link.members.len() > 1)
            }) {
                return Err("Для этого расчёта нужны отдельные тела без сопряжений и многотельных внешних компонентов".into());
            }
            if key == "inspect.sweep_clearance" {
                let name = args["occurrence"]
                    .as_str()
                    .ok_or("Укажите имя B и номер тела")?;
                let (row, _) = self
                    .finished_parts()
                    .find(|(_, p)| format!("B{}", p.spec.model_id) == name)
                    .ok_or("Нет выбранного компонента")?;
                if self.grounded(row) {
                    return Err("Нельзя перемещать зафиксированный компонент".into());
                }
                if args.get("joint").is_some() || self.finished_parts().count() < 2 {
                    return Err("Выберите направление перемещения и вторую деталь".into());
                }
            }
            let mut s = session_with_placement(self, true, true)?;
            return Ok(s.execute(key, args)?);
        }
        let aggregate = matches!(
            key,
            "assembly.mass_properties"
                | "assembly.stability"
                | "inspect.interference"
                | "inspect.clearance"
                | "inspect.hole_stacks"
                | "inspect.center_of_mass"
                | "inspect.measure"
                | "inspect.compare_picture"
        ) && args.get("body").is_none()
            && args.get("bodies").is_none();
        let mut s = if aggregate || key.starts_with("assembly.") {
            finished_session(self)?
        } else {
            session(self)?
        };
        Ok(s.execute(key, args)?)
    }
}
fn ray_summary(report: &V) -> Vec<String> {
    let Some(rows) = report["hits"].as_array() else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let slice = row
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(row));
        let n = i + 1;
        if slice.is_empty() || row.is_null() {
            lines.push(format!("Луч {n} · нет пересечений"));
        } else {
            for hit in slice {
                if lines.len() == 5 {
                    break;
                }
                let body = hit["body"]
                    .as_str()
                    .or_else(|| hit["edge"]["body"].as_str())
                    .or_else(|| hit["vertex"]["body"].as_str())
                    .unwrap_or("?");
                let mut detail = String::new();
                if let Some(id) = hit["edge"]["index"].as_u64() {
                    detail += &format!(" · ребро {}", id + 1);
                }
                if hit["vertex"].is_object() {
                    detail += " · вершина";
                }
                if hit["point"].is_null() && !detail.is_empty() {
                    lines.push(format!("Луч {n} · {body}{detail} · вне грани"));
                    continue;
                }
                let cap = if hit["section_cap"] == true {
                    " · сечение"
                } else {
                    ""
                };
                if let (Some(d), Some(x), Some(y), Some(z)) = (
                    hit["depth"].as_f64(),
                    hit["point"][0].as_f64(),
                    hit["point"][1].as_f64(),
                    hit["point"][2].as_f64(),
                ) {
                    lines.push(format!(
                        "Луч {n} · {body}{cap}{detail} · {d:.3} мм · ({x:.3}, {y:.3}, {z:.3})"
                    ));
                }
            }
        }
        if lines.len() >= 5 {
            break;
        }
    }
    if lines.len() > 4 {
        lines.truncate(4);
        lines.push("Остальные результаты ниже".into());
    }
    lines
}

// Prefer the lower right of the projected origin. Keep nearby names on
// separate rows and switch sides at a viewport boundary.
fn datum_label(origin: Pos2, size: Vec2, clip: Rect, used: &[Rect]) -> Option<Rect> {
    if !clip.contains(origin) {
        return None;
    }
    for row in 0..=12 {
        let offset = Vec2::new(6., 5. + row as f32 * (size.y + 3.));
        for y in [origin.y + offset.y, origin.y - offset.y - size.y] {
            for x in [origin.x + offset.x, origin.x - offset.x - size.x] {
                let r = Rect::from_min_size(pos2(x, y), size);
                if clip.contains_rect(r) && !used.iter().any(|v| v.expand(2.).intersects(r)) {
                    return Some(r);
                }
            }
        }
    }
    None
}

#[derive(Default)]
pub(super) struct Work {
    picture: String,
    plane_edit: Option<(usize, [f64; 4])>,
    movable: bool,
    pub open: bool,
    pub hidden: bool,
    pub hide_planes: bool,
    key: String,
    raw: String,
    name: String,
    result: String,
    summary: Vec<String>,
    reset_report: bool,
    error: String,
    edit: Option<usize>,
    revision: u64,
}
impl Work {
    pub(super) fn inspect_pixel(&mut self, e: &mut Editor, pos: Pos2) {
        let Some((_, scale)) = e.nav.scene_frame else {
            return;
        };
        let [x, y]: [f32; 2] = (pos.to_vec2() * scale).into();
        self.open = true;
        self.choose(e, "view.pick");
        self.revision = e.doc.revision;
        self.raw = json!({"frame":"window","pixels":[[x,y]],"edges":true,"edge_px":6}).to_string();
        if let Err(err) = self.submit(e) {
            self.error = err.to_string();
        }
    }
    pub(super) fn choose(&mut self, e: &Editor, key: &str) {
        self.revision=e.doc.revision;
        self.key = key.into();
        self.result.clear();
        self.error.clear();
        self.edit = None;
        let h = e.current_hit();
        let body = e
            .doc
            .selected
            .map(|i| format!("B{}", e.doc.parts[i].spec.model_id))
            .unwrap_or_default();
        let args = example(
            key,
            &body,
            h.map_or([0.; 3], |h| {
                snap_edge(&e.doc.parts[h.body], h.point, Some(h.id), key).unwrap_or(h.point)
            }),
            h.map_or(0, |h| h.id),
        );
        let mut args = args;
        if key == "view.pick" {
            let (origin, dir) = if let Some(h) = h
                && let Some(n) = h.normal
            {
                (
                    std::array::from_fn::<_, 3, _>(|i| h.point[i] + n[i]),
                    n.map(|v| -v),
                )
            } else if let Some((lo, hi)) = e.doc.selected.and_then(|i| e.doc.parts[i].world_box()) {
                (
                    [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, hi[2] + 10.],
                    [0., 0., -1.],
                )
            } else {
                ([0., 0., 100.], [0., 0., -1.])
            };
            args = json!({"rays":[{"origin":origin,"dir":dir}],"all":true});
        }
        if let Some(p) = e.doc.variables.first() {
            if key == "inspect.parameter_sweep" {
                args["parameter"] = json!(p.name);
            }
            if key == "inspect.parameter_variants"
                && let Some(v) = args["variants"].as_array_mut()
            {
                for row in v {
                    row["set"] = json!({(p.name.clone()):row["set"]["P1"]});
                }
            }
        }
        self.raw = serde_json::to_string(&args).unwrap();
        let mut k = e.doc.views.nodes.len() + 1;
        loop {
            self.name = format!("Опора {k}");
            if !e.doc.views.datum_names().any(|n| n == self.name) {
                break;
            }
            k += 1;
        }
    }
    pub(super) fn submit(&mut self, e: &mut Editor) -> Result<()> {
        let args: V = serde_json::from_str(&self.raw)?;
        if self.key.starts_with("construct.") {
            let mut d = e.doc.clone();
            let mut n = Node {
                axis_id: None,
                key: self.key.clone(),
                args,
                name: self.name.trim().into(),
                extent: None,
                geom: None,
            };
            if let Some(i) = self.edit {
                let old = d.views.nodes.get_mut(i).ok_or("Нет построения")?;
                for name in d.views.supports.values_mut().filter(|v| **v == old.name) {
                    *name = n.name.clone();
                }
                n.axis_id = old.axis_id;
                n.extent = old.extent;
                *old = n;
            } else {
                d.views.nodes.push(n);
            }
            d.solve()?;
            e.change(d);
            self.choose(e, &self.key.clone());
        } else {
            let mut args = args;
            if self.key == "inspect.compare_picture" {
                args.as_object_mut()
                    .ok_or("Проверьте параметры сравнения")?
                    .insert(
                        "reference".into(),
                        json!(self.picture.trim().trim_matches('"')),
                    );
            }
            let report = if self.key == "view.pick" {
                e.pick_rays(args)?
            } else {
                e.doc.report(&self.key, &args)?
            };
            self.summary = if self.key == "view.pick" {
                ray_summary(&report)
            } else {
                Vec::new()
            };
            self.result = serde_json::to_string_pretty(&report)?;
            self.reset_report = true;
        }
        self.revision = e.doc.revision;
        Ok(())
    }
    pub(super) fn show(&mut self, ctx: &Context, e: &mut Editor) {
        if !self.open {
            return;
        }
        if self.key.is_empty() || self.revision != e.doc.revision {
            self.plane_edit = None;
            self.choose(e, "inspect.center_of_mass");
            self.revision = e.doc.revision;
        }
        let mut open = true;
        Window::new("Построения и анализ")
            .movable(self.movable)
            .open(&mut open)
            .default_width(430.)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (title, list) in [("Построить", DATUM), ("Измерить", REPORT)]
                    {
                        ui.menu_button(title, |ui| {
                            ScrollArea::vertical().max_height(340.).show(ui, |ui| {
                                for &(key, name) in list {
                                    if ui.button(name).clicked() {
                                        self.choose(e, key);
                                        ui.close_menu();
                                    }
                                }
                            });
                        });
                    }
                    if ui.button("Подставить выбор").clicked() {
                        self.choose(e, &self.key.clone());
                    }
                    ui.checkbox(&mut self.movable,"Перемещать окно");
                });
                ui.strong(
                    DATUM
                        .iter()
                        .chain(REPORT)
                        .find(|x| x.0 == self.key)
                        .map_or("", |x| x.1),
                );
                if let Some(i) = e.doc.selected {
                    ui.label(format!(
                        "B{} · {}",
                        e.doc.parts[i].spec.model_id,
                        e.doc.name(i)
                    ));
                }
                if self.key!="view.pick" {
                    ui.small("Координаты модели в мм. Для расчёта сборки берутся готовые детали, включая скрытые.");
                }
                if matches!(self.key.as_str(),"inspect.free_occurrences" | "inspect.sweep_clearance"){
                    ui.label("Каждое тело рассматривается как отдельный компонент в текущем положении. Учитывается фиксация. Сопряжения и поиск типового крепежа не поддерживаются.");
                    if self.key=="inspect.sweep_clearance"{
                        ui.label("Направление — direction. Начало, конец и шаг в мм — from, to и step. Между отсчётами возможен пропуск столкновения.");
                    }
                }
                if self.key.starts_with("assembly.") {
                    ui.small("Заготовки после соединения не учитываются повторно. Плотности по умолчанию из ядра. Пересекающиеся объёмы суммируются.");
                    if self.key=="assembly.stability" {
                        ui.small("Замените пример прямоугольника на свои точки опоры в мировых координатах. Измерение для текущего положения.");
                    }
                }
                if self.key=="model.threads" { ui.small("Параметры активных операций в локальных координатах деталей."); }
                if self.key=="inspect.fastener_rationalize"{
                    ui.label("Проверка на копии сборки. В placements задайте винты, at — точки на ободах отверстий, мм. Вставка в модель не выполняется.");
                    ui.small("Учитывайте только варианты, для которых safe_verified равно true.");
                }
                if self.key=="inspect.compare_picture" {
                    ui.label("Путь к PNG или JPEG. Сравнение силуэта без внутренних отверстий.");
                    if ui.add(TextEdit::singleline(&mut self.picture).desired_width(f32::INFINITY)).changed(){
                        self.error.clear();self.result.clear();
                    }
                    ui.small("Вид front, top или right. Положительное отклонение означает выступ модели, мм.");
                }
                if self.key=="view.pick" {
                    ui.label("До 1024 точек pixels и лучей rays. Первыми идут точки. Луч задают origin в мм и направление dir.");
                    ui.label("Для поиска ребра и вершины выключите all. Радиус edge_px по умолчанию 6 пикселей. Параметр edges со значением false отключает привязку.");
                    ui.label("Учитываются видимость, изоляция и разрез. Фильтр bodies принимает B1, B2 и т. д. Для всех попаданий включите all.");
                    ui.horizontal_wrapped(|ui|{
                        if ui.button("Центр кадра").on_hover_text("Кадр модели 960 × 600 пикселей").clicked(){
                            self.raw=json!({"frame":"model","pixels":[[480,300]],"all":true}).to_string();
                            self.error.clear(); self.result.clear();
                        }
                        if let Some((r,ppp))=e.nav.scene_frame {
                            let [x,y]:[f32;2]=(r.center().to_vec2()*ppp).into();
                            if ui.button("Центр окна 3D").on_hover_text(format!("От верхнего левого угла окна в физических пикселях ({x:.1}, {y:.1})")).clicked(){
                                self.raw=json!({"frame":"window","pixels":[[x,y]],"all":true}).to_string();
                                self.error.clear(); self.result.clear();
                            }
                        }
                    });
                }
                let make = self.key.starts_with("construct.");
                if make {
                    ui.text_edit_singleline(&mut self.name);
                }
                let edit_id=ui.make_persistent_id("analysis_args");
                let run_shortcut=!make && ui.memory(|m|m.has_focus(edit_id)) && ui.input_mut(|i|i.consume_key(Modifiers::COMMAND,Key::Enter));
                if ui
                    .add(
                        TextEdit::multiline(&mut self.raw).id(edit_id)
                            .code_editor()
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    self.result.clear();
                    self.error.clear();
                }
                if ui
                    .button(if make {
                        if self.edit.is_some() {
                            "Обновить"
                        } else {
                            "Построить элемент"
                        }
                    } else {
                        "Рассчитать"
                    })
                    .on_hover_text(if make {"Применить построение"} else {"Ctrl+Enter в поле параметров"})
                    .clicked() || run_shortcut
                {
                    self.error.clear();
                    self.result.clear();
                    if let Err(err) = self.submit(e) {
                        self.error = err.to_string();
                    }
                }
                if !self.error.is_empty() {
                    ui.colored_label(Color32::DARK_RED, &self.error);
                }
                if !self.result.is_empty() {
                    if self.key=="inspect.compare_picture" && let Ok(v)=serde_json::from_str::<V>(&self.result)
                        && let Some(score)=v["overlap"].as_f64(){
                        ui.strong(format!("Совпадение силуэта {:.2} %",100.*score));
                    }
                    if self.key=="inspect.fastener_rationalize" && let Ok(v)=serde_json::from_str::<V>(&self.result){
                        let verified=v["consolidation_candidates"].as_array().into_iter().flatten().filter(|r|r["safe_verified"]==true).count();
                        ui.strong(format!("Крепёж {} шт. · типоразмеров {} · проверено замен {}",v["total_fasteners"],v["unique_skus"],verified));
                    }
                    if ui.button("Копировать результат").clicked() {
                        ctx.copy_text(self.result.clone());
                    }
                    let mut area=ScrollArea::both().max_height(220.).id_salt("report");
                    if std::mem::take(&mut self.reset_report) {
                        area=area.scroll_offset(Vec2::ZERO);
                    }
                    area.show(ui, |ui| {
                            for line in &self.summary { ui.strong(line); }
                            ui.monospace(self.result.chars().take(12000).collect::<String>());
                            if self.result.chars().count() > 12000 {
                                ui.small("Полный результат доступен при копировании");
                            }
                        });
                }
                ui.collapsing("Справка по параметрам", |ui| {
                    cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
                    if let Some(spec) = cmd::find_command(&self.key) {
                        ui.small(spec.params);
                    }
                });
                ui.checkbox(&mut self.hidden, "Скрыть вспомогательную геометрию");
                let mut remove = None;
                for (i, n) in e.doc.views.nodes.clone().into_iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        if ui.selectable_label(self.edit == Some(i), &n.name).clicked() {
                            self.key = n.key;
                            self.edit = Some(i);
                            self.name = n.name.clone();
                            self.raw = n.args.to_string();
                            self.result.clear();
                            self.error.clear();
                        }
                        if let Some(Geom::Plane(p)) = n.geom {
                            if ui.button("Взгляд на").clicked(){
                                let f=datum_frame(p);
                                e.focus_normal(f[3].map(|v|v as f32),f[2].map(|v|v as f32));
                            }
                            if ui.button("Размер…").on_hover_text("Границы плоскости в её локальных координатах").clicked(){
                                self.plane_edit=Some((i,n.extent.unwrap_or([-25.,-25.,25.,25.])));
                                self.error.clear();
                            }
                            if ui
                                .button("Эскиз на плоскости")
                                .on_hover_text("Эскиз будет следовать изменениям плоскости")
                                .clicked()
                            {
                                e.start_plane_sketch(&n.name);
                                self.open = false;
                            }
                        }
                        if e.doc.views.supports.values().any(|a|a==&n.name) {
                            ui.menu_button("Связанные эскизы",|ui|{
                                for (&id,_) in e.doc.views.supports.clone().iter().filter(|(_,name)|*name==&n.name) {
                                    if ui.button(format!("Отсоединить эскиз #{id}")).on_hover_text("Сохранить положение эскиза без связи с плоскостью").clicked() {
                                        let mut d=e.doc.clone();
                                        d.views.supports.remove(&id);
                                        e.change(d);
                                        ui.close_menu();
                                    }
                                }
                            });
                        }
                        if ui.small_button("Удалить").clicked() {
                            remove = Some(i);
                        }
                    });
                    if let Some((j,mut ext))=self.plane_edit && j==i {
                        ui.group(|ui|{
                            ui.label("Границы на плоскости, мм");
                            for (label,k) in [("От",0),("До",2)]{
                                ui.horizontal(|ui|{
                                    ui.label(label);
                                    ui.add(DragValue::new(&mut ext[k]).prefix("X ").speed(0.1));
                                    ui.add(DragValue::new(&mut ext[k+1]).prefix("Y ").speed(0.1));
                                });
                            }
                            self.plane_edit=Some((i,ext));
                            ui.horizontal_wrapped(|ui|{
                                let set=ui.button("Задать размер").clicked();
                                let reset=ui.add_enabled(n.extent.is_some(),Button::new("Авто по масштабу")).clicked();
                                if ui.button("Отмена").clicked(){self.plane_edit=None;}
                                if set || reset {
                                    match e.size_plane(i,set.then_some(ext)) {
                                        Ok(())=>{self.plane_edit=None;self.error.clear();self.revision=e.doc.revision;}
                                        Err(err)=>self.error=err.to_string(),
                                    }
                                }
                            });
                        });
                    }
                }
                if let Some(i) = remove {
                    let mut d = e.doc.clone();
                    match d.views.remove_support(i).and_then(|_|d.solve()) {
                        Ok(()) => e.change(d),
                        Err(err) => self.error = err.to_string(),
                    }
                }
            });
        self.open &= open;
    }
}
impl Editor {
    pub(in crate::editor) fn paint_datums(
        &self,
        paint: &Painter,
        r: Rect,
        sketch: Option<Projection>,
    ) -> Vec<PlanePatch> {
        let mut patches = Vec::new();
        if !self.nav.work.hidden && !self.nav.work.hide_planes {
            self.paint_tree_planes(paint,r,sketch.as_ref());
        }
        if self.nav.work.hidden || self.doc.views.nodes.is_empty() {
            return patches;
        }
        let proj = sketch
            .or_else(|| self.scene_projection(r))
            .unwrap_or_else(|| Projection::new(self.camera, r.size().into(), [-40.; 3], [40.; 3]));
        self.doc.draw_datums(
            paint, r, &proj, self.nav.work.hide_planes, self.replaced_construction(),
            self.picking_plane.then_some(&mut patches),
        );
        patches
    }
}
impl Document {
    pub(in crate::editor) fn paint_datum_preview(
        &self,
        paint: &Painter,
        r: Rect,
        camera: Camera,
        hide_planes: bool,
        sketch: Option<Projection>,
    ) {
        let proj = sketch
            .or_else(|| self.body_projection(r, camera, None))
            .unwrap_or_else(|| Projection::new(camera, r.size().into(), [-40.; 3], [40.; 3]));
        self.draw_datums(paint, r, &proj, hide_planes, None, None);
    }
    fn draw_datums(&self, paint: &Painter, r: Rect, proj: &Projection, hide_planes: bool,
        replaced: Option<usize>, mut patches: Option<&mut Vec<PlanePatch>>) {
        let xy = |p: P| {
            let [x, y, _] = proj.point([p.x as f32, p.y as f32, p.z as f32]);
            r.min + vec2(x, y)
        };
        let c = Color32::from_rgb(203, 109, 15);
        let mut labels = Vec::new();
        for (index,n) in self.views.nodes.iter().enumerate() {
            if replaced==Some(index){continue;}
            if !self.views.tree.visible(&format!("datum-{}",n.name),true){continue;}
            let Some(g) = &n.geom else { continue };
            if hide_planes && matches!(g, Geom::Plane(_)) {
                continue;
            }
            let mut patch = None;
            let at = match g {
                Geom::Point(q) => *q,
                Geom::Axis { origin, dir } => {
                    paint.line_segment(
                        [xy(*origin - *dir * 30.), xy(*origin + *dir * 30.)],
                        Stroke::new(1.7, c),
                    );
                    *origin
                }
                Geom::Plane(p) => {
                    let [x0, y0, x1, y1] = n.bounds(proj.scale);
                    let center=n.display_center(*p);
                    let vertices = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                        .map(|(x, y)| xy(center + p.x * x + p.y * y));
                    if let Some(list) = patches.as_deref_mut() {
                        patch = Some(list.len());
                        list.push(PlanePatch { name: n.name.clone(), corners: vertices, label: None });
                    }
                    paint.add(Shape::convex_polygon(
                        vertices.to_vec(),
                        Color32::from_rgba_unmultiplied(242, 164, 50, 24),
                        Stroke::new(1., c),
                    ));
                    center
                }
            };
            labels.push((xy(at), &n.name, patch));
        }
        let mut used = Vec::new();
        let ink = Color32::from_rgb(125, 57, 3);
        for (pt, name, patch) in labels {
            paint.circle_filled(pt, 3.5, c);
            let text = paint.layout_no_wrap(name.clone(), FontId::proportional(12.), ink);
            let Some(rect) = datum_label(
                pt,
                text.size() + vec2(6., 2.),
                r.intersect(paint.clip_rect()),
                &used,
            ) else {
                continue;
            };
            if let (Some(list), Some(i)) = (patches.as_deref_mut(), patch) {
                list[i].label = Some(rect);
            }
            paint.line_segment([pt, rect.clamp(pt)], Stroke::new(1., c));
            paint.rect_filled(
                rect,
                2.,
                Color32::from_rgba_unmultiplied(255, 244, 215, 235),
            );
            paint.galley(rect.min + vec2(3., 1.), text, ink);
            used.push(rect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn doc() -> Document {
        let mut d = Document::default();
        d.parts.push(Rc::new(
            Profile {
                model_id: 1,
                tool: Tool::Rect,
                points: vec![[0., 0.], [40., 20.]],
                depth: 10.,
                ..Default::default()
            }
            .make()
            .unwrap(),
        ));
        d.selected = Some(0);
        d
    }
    #[test]
    fn picture_comparison_is_read_only() -> Result<()> {
        let d = doc();
        let dir = std::env::temp_dir().join(format!("solidarcad-picture-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let img = image::RgbImage::from_fn(200, 100, |x, y| {
            if (20..180).contains(&x) && (30..70).contains(&y) {
                image::Rgb([0, 0, 0])
            } else {
                image::Rgb([255, 255, 255])
            }
        });
        let path = dir.join("reference.png");
        img.save(&path)?;
        let command = "inspect.compare_picture";
        let mut args = example(command, "B1", [0.; 3], 0);
        args["reference"] = json!(path);
        let before = d.bytes()?;
        let report = d.report(command, &args)?;
        assert!(report["overlap"].as_f64().unwrap() > 0.97, "{report}");
        args["overlay"] = json!(path);
        assert!(d.report(command, &args).is_err());
        assert_eq!(before, d.bytes()?);
        std::fs::remove_file(path)?;
        std::fs::remove_dir(dir)?;
        Ok(())
    }
    fn node(key: &str, args: V) -> Node {
        Node {
            axis_id: None,
            key: key.into(),
            args,
            name: "Опора".into(),
            extent: None,
            geom: None,
        }
    }
    #[test]
    fn plane_limits_survive_rebuild_undo_and_save_but_do_not_change_bodies() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = doc();
        e.doc.views.nodes.push(node(
            "construct.plane.offset",
            json!({"base":"XY","offset":12}),
        ));
        e.doc.solve()?;
        let initial = e.doc.bytes()?;
        for bad in [
            [0., 0., 0., 5.],
            [0., 0., 2., -3.],
            [0., 0., 1., 0.0009],
            [-10000001., 0., 2., 3.],
            [f64::NAN, 0., 1., 1.],
        ] {
            assert!(e.size_plane(0, Some(bad)).is_err());
        }
        assert!(e.undo.is_empty());
        assert_eq!(initial, e.doc.bytes()?);
        let b = [-32., -9., 55., 27.];
        e.size_plane(0, Some(b))?;
        assert!(e.size_plane(0, Some(b)).is_err());
        let mut copy = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert_eq!(copy.views.nodes[0].bounds(9.), b);
        copy.views.nodes[0].extent = Some([0.; 4]);
        assert!(copy.solve().is_err());
        e.travel(false);
        assert!(e.doc.views.nodes[0].extent.is_none());
        e.travel(true);
        assert_eq!(e.doc.views.nodes[0].extent, Some(b));
        e.size_plane(0, None)?;
        assert_eq!(e.doc.views.nodes[0].bounds(3.), [-30., -30., 30., 30.]);
        assert_eq!(e.doc.views.nodes[0].bounds(9.), [-10., -10., 10., 10.]);
        assert_eq!(e.doc.parts[0].volume, 8000.);
        Ok(())
    }
    #[test]
    fn focus_translated_and_tilted_plane_preserves_zoom_and_flips() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = doc();
        e.doc.views.nodes.push(node(
            "construct.plane.three_points",
            json!({"a":{"point":[13,12,8]},"b":{"point":[18,12,8]},"c":{"point":[13,17,13]}}),
        ));
        e.doc.solve()?;
        let (_, f) = e.doc.datum_planes().next().unwrap();
        let q = f[3].map(|v| v as f32);
        let n = f[2].map(|v| v as f32);
        assert!(q[0] > 1. && n[1].abs() > 0.5 && n[2].abs() > 0.5);
        let r = Rect::from_min_size(Pos2::ZERO, vec2(512., 360.));
        for empty in [false, true] {
            if empty {
                e.doc.parts.clear();
                e.doc.selected = None;
            }
            for lens in [Lens::Parallel, Lens::Perspective, Lens::Hybrid] {
                e.camera = Camera {
                    zoom: 1.75,
                    lens,
                    ..Default::default()
                };
                for sign in [1., -1., 1.] {
                    e.focus_normal(q, n);
                    let proj = e.scene_projection(r).unwrap_or_else(|| {
                        Projection::new(e.camera, r.size().into(), [-40.; 3], [40.; 3])
                    });
                    let [x, y, _] = proj.point(q);
                    assert!((x - 256.).abs() < 0.001 && (y - 180.).abs() < 0.001);
                    assert!(e.camera.project(n)[2] * sign > 0.99999);
                    assert_eq!(e.camera.zoom, 1.75);
                    assert_eq!(e.camera.lens, lens);
                }
            }
        }
        Ok(())
    }
    #[test]
    fn projected_datum_labels_separate_at_same_origin_and_at_edges() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-rays.sldrcad"))?;
        let clip = Rect::from_min_size(pos2(40., 40.), vec2(600., 440.));
        for scale in [1., 1.5, 2.] {
            let ctx = Context::default();
            ctx.set_pixels_per_point(scale);
            for normal in [[0., 0., 1.], [0., -1., 1.]] {
                e.focus_normal([0., 0., 30.], normal);
                let out = ctx.run(RawInput::default(), |ctx| {
                    let paint = ctx
                        .layer_painter(LayerId::background())
                        .with_clip_rect(clip);
                    e.paint_datums(&paint, clip, None);
                });
                let labels: Vec<_> = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Text(t) => Some(Rect::from_min_size(t.pos, t.galley.size())),
                        _ => None,
                    })
                    .collect();
                assert_eq!(labels.len(), 2, "{scale}: {labels:?}");
                assert!(!labels[0].intersects(labels[1]));
                assert!(labels.iter().all(|r| clip.contains_rect(*r)));
            }
        }
        assert!(datum_label(clip.max, vec2(85., 16.), clip, &[]).is_some());
        assert!(datum_label(clip.center(), vec2(605., 16.), clip, &[]).is_none());
        Ok(())
    }
    #[test]
    fn roller_tangent_and_near_misses_agree_with_native_assembly() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-rays.sldrcad"))?;
        let initial = e.doc.bytes()?;
        let tangent = [24.999, 25., 25.001].map(|x| json!({"origin":[x,-10,45],"dir":[0,1,0]}));
        let result = e.pick_rays(json!({"rays":tangent,"all":true}))?;
        let hits = result["hits"].as_array().unwrap();
        assert_eq!(
            hits.iter()
                .map(|h| h.as_array().unwrap().len())
                .collect::<Vec<_>>(),
            [1, 1, 0]
        );
        for (i, d) in [20. - (25. - 4.999_f64.powi(2)).sqrt(), 20.]
            .into_iter()
            .enumerate()
        {
            assert_eq!(hits[i][0]["body"], "B3");
            assert!((hits[i][0]["depth"].as_f64().unwrap() - d).abs() < 1e-7);
        }
        let r = Rect::from_min_size(Pos2::ZERO, vec2(780., 520.));
        for lens in [Lens::Parallel, Lens::Perspective] {
            e.camera = Camera {
                lens,
                ..Default::default()
            };
            e.camera.look([0., -1., 0.]);
            let p = e.scene_projection(r).unwrap();
            let [x, y, _] = p.point([20., 5., 45.]);
            let h = e.hits_at(r, pos2(x, y))?[0];
            assert_eq!(h.body, 2);
            assert!((h.point[1] - 5.).abs() < 1e-5);
            assert!((h.normal.unwrap()[1] + 1.).abs() < 1e-5);
            // Tangency in perspective occurs beyond the orthographic
            // silhouette. Bracket each camera's true contour independently.
            let (origin, dir) = p.ray([x, y]);
            let z = origin[1] - 10.;
            let mut u = x;
            if lens == Lens::Perspective {
                let x_edge = 5. * (1. - 25. / (z * z)).sqrt();
                let y_edge = 10. + 25. / z;
                u = p.point([(20. + x_edge) as f32, y_edge as f32, 45.])[0];
            } else {
                u += 5. * p.scale;
            }
            assert!(dir[1] > 0.);
            assert_eq!(e.hits_at(r, pos2(u - 0.1, y))?[0].body, 2);
            assert!(e.hits_at(r, pos2(u + 0.1, y))?.is_empty());
        }
        assert_eq!(initial, e.doc.bytes()?);
        Ok(())
    }
    #[test]
    fn pixel_and_mouse_agree_on_ties_without_reordering_world_rays() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = doc();
        let mut upper = e.doc.parts[0].spec.clone();
        upper.model_id = 2;
        e.doc.parts.push(Rc::new(upper.make()?));
        e.doc.selected = Some(1);
        let r = Rect::from_min_size(pos2(227., 196.), vec2(740., 490.));
        let ray = json!({"origin":[10,10,50],"dir":[0,0,-1]});
        let native = e.pick_rays(json!({"rays":[ray]}))?["hits"][0].clone();
        assert_eq!(native["body"], "B1");
        for lens in [Lens::Parallel, Lens::Perspective] {
            e.camera = Camera {
                lens,
                ..Default::default()
            }
            .turned(0., 0.);
            let proj = e.scene_projection(r).unwrap();
            let [x, y, _] = proj.point([0., 20., 10.]);
            for scale in [1., 1.5, 2.] {
                e.nav.scene_frame = Some((r, scale));
                let at = |delta: f32| {
                    [
                        (r.left() + x) * scale + delta,
                        (r.top() + y) * scale + delta,
                    ]
                };
                let p = at(2.);
                let mouse = e.hits_at(r, pos2(p[0] / scale, p[1] / scale))?;
                assert_eq!(mouse[0].body, 1);
                let mut args = json!({"pixels":[p,at(-2.),at(-15.)],"rays":[ray]});
                let hits = &e.pick_rays(args.clone())?["hits"];
                assert_eq!(hits[0]["body"], "B2", "{hits}");
                assert_eq!(hits[0]["edge"]["body"], "B2");
                assert!(hits[1]["face"].is_null());
                assert_eq!(hits[1]["vertex"]["body"], "B2");
                assert!(hits[2].is_null());
                assert_eq!(hits[3], native);
                args["all"] = json!(true);
                let hits = &e.pick_rays(args.clone())?["hits"];
                assert_eq!(hits[0][0]["body"], "B2");
                assert_eq!(hits[0][1]["body"], "B1");
                assert_eq!(hits[3][0], native);
                args["bodies"] = json!(["B1"]);
                assert_eq!(e.pick_rays(args)?["hits"][0][0]["body"], "B1");
            }
        }
        // A genuine gap must win even if it is smaller than one pixel.
        upper.offset = 0.001;
        e.doc.parts[1] = Rc::new(upper.make()?);
        e.doc.selected = Some(0);
        let mid = r.center();
        assert_eq!(e.hits_at(r, mid)?[0].body, 1);
        let args = json!({"pixels":[[mid.x*2., mid.y*2.]]});
        assert_eq!(e.pick_rays(args)?["hits"][0]["body"], "B2");
        Ok(())
    }

    #[test]
    fn pixel_proximity_finds_visible_edges_and_vertices_at_three_scales() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = doc();
        let initial = e.doc.bytes()?;
        let r = Rect::from_min_size(pos2(227., 196.), vec2(740., 490.));
        for lens in [Lens::Parallel, Lens::Perspective] {
            e.camera = Camera {
                lens,
                ..Default::default()
            }
            .turned(0., 0.);
            let proj = e.scene_projection(r).unwrap();
            let [x, y, _] = proj.point([0., 20., 10.]);
            let [_, mid, _] = proj.point([0., 10., 10.]);
            for scale in [1., 1.5, 2.] {
                e.nav.scene_frame = Some((r, scale));
                let at =
                    |y: f32, offset: f32| [(r.left() + x) * scale + offset, (r.top() + y) * scale];
                let corner = at(y, -3.);
                let on_face = at(mid, 3.);
                let outside = at(mid, -4.);
                let far = at(mid, -10.);
                let result =
                    e.pick_rays(json!({"pixels":[far,corner,on_face,outside],"edges":true}))?;
                let list = &result["hits"];
                assert!(list[0].is_null(), "{list}");
                assert!(
                    list[1]["face"].is_null() && list[1]["vertex"]["point"].is_array(),
                    "{list}"
                );
                assert!(
                    list[1]["vertex"]["point"][2].as_f64().unwrap() > 9.999,
                    "{list}"
                );
                assert!(
                    list[2]["face"].is_u64() && list[2]["edge"]["index"].is_u64(),
                    "{list}"
                );
                assert!(list[2]["vertex"].is_null(), "{list}");
                assert!(
                    list[3]["body"].is_null() && list[3]["edge"]["body"] == "B1",
                    "{list}"
                );
                assert!((list[3]["edge"]["distance_px"].as_f64().unwrap() - 4.).abs() < 0.01);
                assert!(ray_summary(&result)[1].contains("вершина"));
                for key in [
                    json!({"edge_px":2}),
                    json!({"edges":false}),
                    json!({"bodies":[]}),
                ] {
                    let mut args = key;
                    args["pixels"] = json!([outside]);
                    assert!(e.pick_rays(args)?["hits"][0].is_null());
                }
                let mut tool = Work::default();
                tool.inspect_pixel(&mut e, pos2(on_face[0] / scale, on_face[1] / scale));
                assert!(
                    tool.open && tool.error.is_empty() && tool.summary[0].contains("ребро"),
                    "{} {:?}",
                    tool.error,
                    tool.summary
                );
                let mut all = json!({"pixels":[outside],"all":true});
                assert_eq!(e.pick_rays(all.clone())?["hits"][0], json!([]));
                all["edge_px"] = json!(-1);
                assert!(e.pick_rays(all).is_err());
            }
        }
        assert_eq!(initial, e.doc.bytes()?);
        assert!(e.undo.is_empty());
        Ok(())
    }

    #[test]
    fn pixel_proximity_excludes_removed_and_occluded_edges() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = doc();
        let mut upper = e.doc.parts[0].spec.clone();
        upper.model_id = 2;
        upper.offset = 20.;
        upper.points = vec![[-10., -10.], [50., 30.]];
        e.doc.parts.push(Rc::new(upper.make()?));
        let r = Rect::from_min_size(Pos2::ZERO, vec2(960., 600.));
        e.camera = Camera::default().turned(0., 0.);
        let [x, y, _] = e.scene_projection(r).unwrap().point([0., 10., 10.]);
        let args = json!({"frame":"model","pixels":[[x+1.,y]]});
        let v = e.pick_rays(args.clone())?;
        assert_eq!(v["hits"][0]["body"], "B2");
        assert!(v["hits"][0]["edge"].is_null());
        e.camera.section = Some((2, 0.5, false));
        let v = e.pick_rays(args.clone())?;
        assert_eq!(v["hits"][0]["edge"]["body"], "B1", "{v}");
        assert_eq!(v["hits"][0]["edge"]["point"][2], 10.);
        e.camera.section = Some((2, 0.2, false));
        let v = e.pick_rays(args)?;
        assert_eq!(v["hits"][0]["section_cap"], true, "{v}");
        assert!(v["hits"][0]["edge"].is_null());
        Ok(())
    }

    #[test]
    fn perspective_segment_snap_projects_back_to_cursor() -> Result<()> {
        let cam = Camera {
            lens: Lens::Perspective,
            ..Default::default()
        };
        let p = Projection::new(cam, [960., 600.], [-20.; 3], [20.; 3]);
        let a = [-12., 1., -18.];
        let b = [14., 1., 18.];
        let screen = |q: [f64; 3]| {
            let [x, y, _] = p.point(q.map(|v| v as f32));
            vec2(x, y)
        };
        for f in [0., 0.25, 0.5, 0.75, 1.] {
            let frac = p.world_fraction(a, b, f);
            let world = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * frac);
            let target = screen(a) + (screen(b) - screen(a)) * f as f32;
            assert!((screen(world) - target).length() < 0.001);
        }
        Ok(())
    }
    #[test]
    fn screen_rays_at_absolute_dpi_and_model_pixels_use_current_lens_and_cut() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = doc();
        let initial = e.doc.bytes()?;
        let r = Rect::from_min_size(pos2(227., 196.), vec2(740., 490.));
        let ray = json!({"origin":[10,10,50],"dir":[0,0,-1]});
        assert!(e.pick_rays(json!({"pixels":[[0,0]]})).is_err());
        for lens in [crate::view::Lens::Perspective, crate::view::Lens::Parallel] {
            e.camera = Camera {
                lens,
                ..Default::default()
            };
            e.focus_normal([20., 10., 5.], [0., 0., 1.]);
            for scale in [1., 1.5, 2.] {
                e.nav.scene_frame = Some((r, scale));
                let [x, y, _] = e.scene_projection(r).unwrap().point([10., 10., 10.]);
                let px: [f32; 2] = ((r.min.to_vec2() + vec2(x, y)) * scale).into();
                let result = e.pick_rays(json!({"pixels":[px],"rays":[ray],"edges":false}))?;
                assert_eq!(result["frame"], "window");
                assert_eq!(result["hits"][0]["pixel"], json!(px));
                for j in 0..2 {
                    let p = &result["hits"][j]["point"];
                    assert!(
                        (0..3).all(|i| (p[i].as_f64().unwrap() - 10.).abs() < 1e-4),
                        "{p}"
                    );
                }
            }
            e.camera.section = Some((2, 0.5, false));
            let hit = e.pick_rays(
                json!({"frame":"model","pixels":[[480,300],[0,0]],"rays":[ray],"all":true}),
            )?;
            assert_eq!(hit["frame"], "model");
            let cap = &hit["hits"][0][0];
            assert_eq!(cap["section_cap"], true, "{hit}");
            assert!(cap["face"].is_null());
            assert_eq!(cap["pixel"], json!([480, 300]));
            assert!(ray_summary(&hit)[0].contains("сечение"));
            assert_eq!(hit["hits"][1], json!([]));
            assert!((hit["hits"][2][0]["depth"].as_f64().unwrap() - 45.).abs() < 1e-6);
            e.camera.section = Some((2, 0.5, true));
            let result=e.pick_rays(json!({"frame":"model","width":800,"height":450,"pixels":[[400,225]],"rays":[{"origin":[5,5,-30],"dir":[0,0,1]}]}))?;
            assert!(result["hits"][0]["face"].is_u64(), "{result}");
            assert_eq!(result["hits"][1]["section_cap"], true);
            assert!((result["hits"][1]["depth"].as_f64().unwrap() - 35.).abs() < 1e-6);
        }
        for bad in [
            json!({"pixels":[[1]]}),
            json!({"pixels":[[0,"0"]]}),
            json!({"pixels":[[0,0]],"frame":"test"}),
            json!({"pixels":vec![[1,2];1024],"rays":[ray]}),
        ] {
            assert!(e.pick_rays(bad).is_err());
        }
        assert_eq!(initial, e.doc.bytes()?);
        assert!(e.undo.is_empty());
        Ok(())
    }
    #[test]
    fn batch_rays_filter_visible_occurrences_and_enforce_bounds() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = doc();
        let mut upper = e.doc.parts[0].spec.clone();
        upper.model_id = 2;
        upper.offset = 20.;
        e.doc.parts.push(Rc::new(upper.make()?));
        let ray = json!({"origin":[10,10,50],"dir":[0,0,-2]});
        let mut args = json!({"rays":[ray,{"origin":[41,10,50],"dir":[0,0,-1]}]});
        let v = e.pick_rays(args.clone())?;
        assert_eq!(v["hits"][0]["body"], "B2", "{v}");
        assert!(v["hits"][1].is_null());
        let lines = ray_summary(&v);
        assert!(lines[0].contains("B2 · 20.000 мм"));
        assert_eq!(lines[1], "Луч 2 · нет пересечений");
        args["all"] = json!(true);
        let v = e.pick_rays(args.clone())?;
        let lines = ray_summary(&v);
        assert!(lines[1].contains("B1 · 40.000 мм"));
        assert_eq!(lines[2], "Луч 2 · нет пересечений");
        let hits = v["hits"][0].as_array().unwrap();
        assert_eq!(hits.len(), 2);
        for (i, (body, z)) in [("B2", 30.), ("B1", 10.)].into_iter().enumerate() {
            assert_eq!(hits[i]["body"], body);
            assert!((hits[i]["point"][2].as_f64().unwrap() - z).abs() < 1e-6);
            assert!(hits[i].get("component").is_some(), "{v}");
        }
        e.solo = true;
        e.nav.surround = 1;
        assert_eq!(e.pick_rays(args.clone())?["hits"][0][0]["body"], "B1");
        e.nav.pick_others = true;
        assert_eq!(e.pick_rays(args.clone())?["hits"][0][0]["body"], "B2");
        e.doc.hidden.push(1);
        assert_eq!(e.pick_rays(args.clone())?["hits"][0][0]["body"], "B1");
        for filter in [json!([]), json!(["B2"]), json!("B2")] {
            args["bodies"] = filter;
            assert_eq!(e.pick_rays(args.clone())?["hits"][0], json!([]));
        }
        args["bodies"] = json!(["B3"]);
        assert!(e.pick_rays(args).is_err());
        assert!(e.pick_rays(json!({"rays":[]})).is_err());
        assert!(
            e.pick_rays(json!({"rays":[{"origin":[1,2,3],"dir":[0,0,0]}]}))
                .is_err()
        );
        assert!(e.pick_rays(json!({"rays":vec![ray.clone();1025]})).is_err());
        assert_eq!(
            e.pick_rays(json!({"rays":vec![ray;1024]}))?["hits"]
                .as_array()
                .unwrap()
                .len(),
            1024
        );
        let mut tool = Work::default();
        tool.choose(&e, "view.pick");
        tool.submit(&mut e)?;
        assert_eq!(
            serde_json::from_str::<V>(&tool.result)?["hits"][0][0]["body"],
            "B1"
        );
        assert!(e.undo.is_empty());
        Ok(())
    }
    #[test]
    fn datum_marker_separates_plane_sketch_extrusion_and_checks_legacy() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-support.sldrcad"))?;
        assert_eq!(d.build_range(), (Some(4), 4));
        for k in 0..=4 {
            let held = d.build_at(k)?;
            assert_eq!(held.views.active_datums(), usize::from(k > 0));
            assert_eq!(held.sketches.len(), k.saturating_sub(1).min(2));
            assert_eq!(held.parts.len(), usize::from(k == 4));
            if k < 4 {
                assert_eq!(held.file_format(), "solidarcad.sketch/29");
            }
            let restored = File::restore(serde_json::from_slice(&held.bytes()?)?)?;
            let end = restored.build_at(4)?;
            assert_eq!(end.sketches[0].sketch_frame(), d.sketches[0].sketch_frame());
            assert!(end.views.nodes == d.views.nodes);
            assert!((end.parts[0].volume - d.parts[0].volume).abs() < 0.0001);
        }
        let mut bad = d.build_at(0)?;
        bad.views.parked_nodes[0].key = "file.open".into();
        assert!(File::restore(serde_json::from_slice(&bad.bytes()?)?).is_err());
        Ok(())
    }
    #[test]
    fn datum_marker_rolls_back_body_edge_and_inserts_before_suspended_axis() -> Result<()> {
        let mut d = doc();
        d.views.nodes.push(node(
            "construct.axis.edge",
            example("construct.axis.edge", "B1", [10., 0., 0.], 0),
        ));
        d.solve()?;
        let owners = std::collections::BTreeSet::from([1]);
        assert_eq!(d.views.related_datums(&owners, None).len(), 1);
        assert!(d.views.related_datums(&Default::default(), None).is_empty());
        let zero = d.build_at(0)?;
        assert!(zero.parts.is_empty() && zero.views.nodes.is_empty());
        let mut x = zero.clone();
        let mut plane = node("construct.plane.offset", json!({"base":"XY","offset":4}));
        assert_eq!(x.views.parked_nodes.len(), 1);
        x.views.nodes.push(plane.clone());
        assert!(x.solve().is_err());
        plane.name = "Новая".into();
        x.views.nodes[0] = plane;
        x.solve()?;
        x.sync_build(&zero);
        assert_eq!(x.build_range(), (Some(1), 3));
        let full = File::restore(serde_json::from_slice(&x.bytes()?)?)?.build_at(3)?;
        assert!(matches!(full.views.nodes[1].geom, Some(Geom::Axis { .. })));
        let mut removed = full.clone();
        removed.views.nodes.remove(0);
        removed.solve()?;
        removed.sync_build(&full);
        assert!(removed.build_at(1)?.views.nodes.is_empty());
        assert_eq!(removed.build_at(2)?.views.nodes[0].name, "Опора");
        Ok(())
    }
    #[test]
    fn offset_plane_rebuilds_saved_sketch_and_its_extrusion() -> Result<()> {
        let mut d = File::load(&home::sample_path("extrusion.sldrcad"))?;
        d.views.nodes.push(node(
            "construct.plane.offset",
            json!({"base":"XY","offset":12}),
        ));
        d.views.supports.insert(1, "Опора".into());
        d.solve()?;
        assert_eq!(d.file_format(), "solidarcad.sketch/21");
        let check = |doc: &Document, z: f64| {
            assert_eq!(doc.sketches[0].sketch_frame()[3][2], z);
            assert_eq!(doc.parts[0].spec.sketch_frame()[3][2], z);
            assert!((doc.parts[0].world_box().unwrap().0[2] - z + 4.).abs() < 1e-4);
            assert!((doc.parts[0].volume - 25600.).abs() < 1e-4);
        };
        check(&d, 12.);
        assert_eq!(d.plane_name(&d.parts[0].spec), "Опора");
        assert_eq!(d.plane_name(&d.sketches[0]), "Опора");
        let mut copy = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
        copy.views.nodes[0].args["offset"] = json!(-7);
        copy.solve()?;
        check(&copy, -7.);
        copy.views.nodes.clear();
        assert!(copy.solve().is_err());
        check(&copy, -7.);
        copy.views.supports.clear();
        copy.solve()?;
        assert_eq!(copy.plane_name(&copy.parts[0].spec), "Грань");
        check(&copy, -7.);
        Ok(())
    }
    #[test]
    fn native_construct_rebuild_and_reopen() {
        let mut d = doc();
        d.views.nodes.push(node(
            "construct.plane.offset",
            json!({"base":"XY","offset":12}),
        ));
        d.views.cuts.insert("Поперечное".into(), (1, 0.2, true));
        d.solve().unwrap();
        assert_eq!(d.file_format(), "solidarcad.sketch/13");
        let mut copy = File::restore(serde_json::from_slice(&d.bytes().unwrap()).unwrap()).unwrap();
        assert_eq!(copy.views.cuts, d.views.cuts);
        assert!(
            matches!(copy.views.nodes[0].geom,Some(Geom::Plane(p)) if (p.origin.z-12.).abs()<1e-8)
        );
        copy.views.nodes[0].key = "file.open".into();
        assert!(copy.solve().is_err());
        assert!(copy.report("file.open", &json!({})).is_err());
        assert!(
            copy.report("inspect.measure", &json!({"file":"x"}))
                .is_err()
        );
    }
    #[test]
    fn native_datum_examples() {
        let mut failed = vec![];
        for &(k, _) in DATUM {
            let mut d = doc();
            let at = match k {
                "construct.point.vertex" => [0., 0., 0.],
                "construct.axis.through_cylinder"
                | "construct.point.center"
                | "construct.plane.tangent" => {
                    d.parts[0] = Rc::new(
                        Profile {
                            model_id: 1,
                            tool: Tool::Circle,
                            points: vec![[0., 0.], [10., 0.]],
                            depth: 10.,
                            ..Default::default()
                        }
                        .make()
                        .unwrap(),
                    );
                    if k == "construct.point.center" {
                        [10., 0., 0.]
                    } else {
                        [10., 0., 5.]
                    }
                }
                "construct.point.edge_plane" => [0., 0., 5.],
                _ => [10., 0., 0.],
            };
            let point = snap_edge(&d.parts[0], at, None, k).unwrap_or(at);
            d.views.nodes.push(node(k, example(k, "B1", point, 0)));
            if let Err(e) = d.solve() {
                failed.push(format!("{k} {e}"))
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }
    #[test]
    fn edge_groups_from_topology_are_editable_and_reject_bad_seeds() {
        let d = doc();
        let top = d.parts[0]
            .pick_geometry()
            .unwrap()
            .face_at_point([20., 10., 10.].into())
            .unwrap()
            .unwrap() as u32;
        let get = |key, edge, face, angle| d.select_edges(0, key, edge, face, angle, false);
        let rim = get("select.boundary", None, Some(top), 30).unwrap();
        assert_eq!(rim.len(), 4);
        let mut chain = get("select.edge_loop", Some(rim[0]), Some(top), 30).unwrap();
        chain.sort();
        let mut rim = rim;
        rim.sort();
        assert_eq!(chain, rim);
        let parallel = get("select.parallel_edges", Some(rim[0]), None, 30).unwrap();
        assert_eq!(parallel.len(), 4);
        assert!(parallel.iter().all(|id| {
            let p = &d.parts[0].mesh.edges[*id];
            let q = &d.parts[0].mesh.edges[rim[0]];
            (p[0].x == p.last().unwrap().x) == (q[0].x == q.last().unwrap().x)
                && (p[0].y == p.last().unwrap().y) == (q[0].y == q.last().unwrap().y)
        }));
        assert_eq!(get("select.sharp_edges", None, None, 30).unwrap().len(), 12);
        assert!(get("select.sharp_edges", None, None, 91).is_err());
        assert!(get("select.edge_loop", Some(500), None, 30).is_err());
        assert!(get("select.boundary", None, None, 30).is_err());
        assert!(get("file.open", None, None, 30).is_err());
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.doc = d;
        e.controls.current = Some(Kind::Finish {
            options: Default::default(),
            round: false,
            size: 1.,
            edges: vec![],
        });
        e.controls.picked = rim;
        e.apply_detail(0).unwrap();
        assert!(e.doc.parts[0].volume < 8000.);
        e.travel(false);
        assert!((e.doc.parts[0].volume - 8000.).abs() < 1e-5);
    }
    #[test]
    fn joint_mass_matches_two_plates_even_when_stock_is_visible() -> Result<()> {
        let mut d = File::load(&home::sample_path("view3d-fingers-result.sldrcad"))?;
        let mut reference = d.clone();
        reference.parts.drain(..2);
        reference.hidden.clear();
        let key = "assembly.mass_properties";
        let expected = reference.report(key, &json!({}))?;
        assert_eq!(d.report(key, &json!({}))?, expected);
        d.hidden = vec![2, 3];
        assert_eq!(d.report(key, &json!({}))?, expected);
        // An explicitly measured construction body remains available.
        assert!(d.report("model.faces", &json!({"body":"B1"})).is_ok());
        Ok(())
    }
    #[test]
    fn native_reports() {
        let d = doc();
        for key in [
            "inspect.center_of_mass",
            "model.body_features",
            "model.threads",
            "assembly.mass_properties",
            "assembly.stability",
            "inspect.measure",
            "inspect.classify_points",
            "inspect.holes",
            "inspect.hole_stacks",
            "model.faces",
            "model.edges",
            "model.mesh",
            "inspect.face_kernel_info",
            "inspect.tolerance_stack",
            "inspect.continuity",
            "inspect.overhang.report",
            "inspect.machinability",
            "inspect.silhouette",
        ] {
            let out = d
                .report(key, &example(key, "B1", [20., 10., 10.], 0))
                .unwrap_or_else(|e| panic!("{key} {e}"));
            assert!(!out.is_null(), "{key}");
        }
    }

    #[test]
    fn component_motion_and_neighbours() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-motion.sldrcad"))?;
        let before = d.bytes()?;
        let report = d.report("inspect.free_occurrences", &json!({}))?;
        assert_eq!(report["summary"]["free"], 1, "{report}");
        assert_eq!(report["occurrences"][0]["name"], "B1");
        assert_eq!(
            report["occurrences"][0]["nearest_neighbor"]["distance_mm"],
            10.
        );
        let key = "inspect.sweep_clearance";
        let mut params = example(key, "B1", [0.; 3], 0);
        let r = d.report(key, &params)?;
        assert_eq!(r["steps"], 21, "{r}");
        let at = r["pairs"][0]["first_contact"].as_f64().unwrap();
        assert!(at > 10. && at <= 10.001, "{r}");
        assert_eq!(r["pairs"][0]["overlap_intervals"], json!([[11., 20.]]));
        assert_eq!(report["occurrences"][0]["dof"], 6);
        assert_eq!(r["pairs"][0]["unchecked_steps"], 0);
        params["step"] = json!(0);
        assert!(d.report(key, &params).is_err());
        params["step"] = json!(1);
        params["occurrence"] = json!("B2");
        assert!(d.report(key, &params).is_err());
        assert_eq!(before, d.bytes()?);
        Ok(())
    }
    #[test]
    fn native_two_body_reports() {
        let mut d = doc();
        d.parts.push(Rc::new(
            Profile {
                model_id: 2,
                tool: Tool::Rect,
                points: vec![[20., 0.], [60., 20.]],
                depth: 10.,
                ..Default::default()
            }
            .make()
            .unwrap(),
        ));
        for key in [
            "inspect.compare",
            "inspect.interference",
            "inspect.clearance",
        ] {
            let out = d
                .report(key, &json!({}))
                .unwrap_or_else(|e| panic!("{key} {e}"));
            assert!(!out.is_null());
        }
    }
}
/// Rationalise a trial set of catalogue fasteners against the actual assembly.
/// Never infer standard parts from a file name or from cylindrical geometry.
fn fasteners(d: &Document, args: &V) -> Result<V> {
    let mut settings = args.clone();
    let rows = settings
        .as_object_mut()
        .and_then(|o| o.remove("placements"))
        .ok_or("Задайте список крепежа в placements")?;
    let rows = rows
        .as_array()
        .filter(|rows| (1..=100).contains(&rows.len()))
        .ok_or("Укажите от 1 до 100 позиций крепежа")?;
    let mut s = finished_session(d)?;
    let mut total = 0;
    for (i, p) in rows.iter().enumerate() {
        if !p.as_object().is_some_and(|o| {
            o.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "family" | "size" | "length" | "at" | "point" | "direction" | "flip"
                )
            })
        }) {
            return Err("Для крепежа нужны тип, размер, длина и координаты".into());
        }
        let count = p["at"]
            .as_array()
            .filter(|v| v.first().is_some_and(V::is_array))
            .map_or(1, Vec::len);
        total += count;
        if total > 100 {
            return Err("Не более 100 крепёжных элементов за расчёт".into());
        }
        s.execute("parts.fastener", p)
            .map_err(|why| format!("Крепёж {}. {why}", i + 1))?;
    }
    let report = s.execute("inspect.fastener_rationalize", &settings)?;
    if report["total_fasteners"] != json!(total) {
        return Err("Проверьте число установленных крепёжных элементов".into());
    }
    Ok(report)
}

#[cfg(test)]
mod fastener_tests {
    use super::*;
    #[test]
    fn rationalise_four_screws_on_a_plate_without_modifying_it() -> Result<()> {
        cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
        let mut s = Box::new(Session::default());
        s.execute(
            "solid.box",
            &json!({"length":80,"width":30,"height":10,"body_name":"Slab"}),
        )?;
        for x in [10, 30, 50, 70] {
            s.execute(
                "solid.hole",
                &json!({"position":[x,15,10],"diameter":6.4,"depth":10}),
            )?;
        }
        let state = s.model.state();
        let data = state.body("Slab").unwrap().body.try_record()?;
        let mut d = Document::default();
        d.parts.push(Rc::new(model3::record_part(
            serde_json::to_string(&data)?,
            1,
        )?));
        let before = d.bytes()?;
        let mut args = json!({"placements":[{"family":"socket_head_cap_screw","size":"M6","length":20,"at":[[13.2,15,10],[33.2,15,10],[53.2,15,10]]},{"family":"socket_head_cap_screw","size":"M6","length":16,"at":[73.2,15,10]}]});
        let reply = d.report("inspect.fastener_rationalize", &args)?;
        assert_eq!(reply["unique_skus"], 2);
        let one = &reply["consolidation_candidates"][0];
        assert_eq!(one["delta_length_mm"], 4.0, "{reply}");
        assert_eq!(one["safe_verified"], true, "{reply}");
        args["max_extension_mm"] = json!(3);
        assert!(
            d.report("inspect.fastener_rationalize", &args)?["consolidation_candidates"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(before, d.bytes()?);
        Ok(())
    }
}

impl Editor{
    pub(in crate::editor) fn datum_trial(&self,kind:&str,args:V,edit:Option<usize>)->Result<Document>{
        let mut d=self.doc.clone();
        let key=format!("construct.{kind}");
        if let Some(i)=edit {
            let n=d.views.nodes.get_mut(i).ok_or("Построение недоступно")?;
            if n.key!=key { n.extent=None; }
            n.key=key;
            n.args=args;
            d.rebuild_datums()?;
            return Ok(d);
        }
        let mut k=d.views.nodes.len()+1;
        let label=DATUM.iter().find(|r|r.0==key).map_or("Опора",|r|r.1);
        while d.views.datum_names().any(|n|n==format!("{label} {k}")){k+=1;}
        d.views.nodes.push(Node{key,args,axis_id:None,extent:None,name:format!("{label} {k}"),geom:None});
        d.rebuild_datums()?;
        Ok(d)
    }
}

impl Document {
    // Use the same centre and extents for hit testing and for the rendered patch.
    pub(in crate::editor) fn construction_geometry(&self,i:usize,scale:f32)->Option<(u8,extrusion::Frame,[f64;4],bool)> {
        let n=self.views.nodes.get(i)?;
        let visible=self.views.tree.visible(&format!("datum-{}",n.name),true);
        let xyz=|v:P|[v.x,v.y,v.z];
        let (kind,frame)=match n.geom.as_ref()?{
            Geom::Point(q)=>(b'v',[[0.;3],[0.;3],[0.;3],xyz(*q)]),
            Geom::Axis{origin,dir}=>(b'e',[xyz(*dir),[0.;3],[0.;3],xyz(*origin)]),
            Geom::Plane(p)=>{
                let mut f=datum_frame(*p);
                f[3]=xyz(n.display_center(*p));
                (b'p',f)
            }
        };
        Some((kind,frame,n.bounds(scale),visible))
    }
    pub(in crate::editor) fn construction_path(&self,path:V,chain:bool)->Result<Vec<[f64;3]>>{
        use solidcraft_engine::doc::{FeatureKind,construct::{PointDef,along_path_points}};
        let mut s=session(self)?;
        let result=s.execute("construct.point.along_path",&json!({"path":path,"chain":chain,"t":0.5}))?;
        let feature=s.doc.feature(result["feature"].as_u64().ok_or("Не найдена траектория")?).ok_or("Нет опоры")?;
        let FeatureKind::ConstructionPoint{def:PointDef::AlongPath{path,..}}=&feature.kind else{return Err("Не удалось прочитать траекторию".into())};
        let samples=(0..=512).map(|i|i as f64/512.).collect::<Vec<_>>();
        let points=along_path_points(&s.doc,&s.model.state(),path,chain,&samples)?;
        if points.len()!=samples.len(){return Err("Не удалось измерить траекторию".into());}
        Ok(points.into_iter().map(|(_,q)|[q.x,q.y,q.z]).collect())
    }
}

#[cfg(test)]
impl Document{
    pub(in crate::editor) fn last_plane_patch(&self)->Option<extrusion::Frame>{
        let node=self.views.nodes.last()?;
        let Geom::Plane(p)=node.geom.as_ref()? else{return None;};
        let center=node.display_center(*p);
        let mut frame=datum_frame(*p);
        frame[3]=[center.x,center.y,center.z];Some(frame)
    }
}

impl Views {
    pub(in crate::editor) fn tree_datum_name(&mut self,i:usize,name:&str)->Result<()> {
        if self.datum_names().enumerate().any(|(j,n)|i!=j&&name==n){return Err("Имя построения уже используется".into())}
        let old=self.nodes.get(i).ok_or("Построение не найдено")?.name.clone();
        for s in self.supports.values_mut().filter(|s|**s==old){*s=name.to_owned();}
        fn replace(v:&mut V,old:&str,new:&str){
            match v {
                V::Object(m)=>for child in m.values_mut(){replace(child,old,new)},
                V::Array(a)=>for child in a{replace(child,old,new)},
                V::String(s) if s==old=>*s=new.into(),
                _=>{}
            }
        }
        for n in self.nodes.iter_mut().chain(&mut self.parked_nodes).skip(i+1){replace(&mut n.args,&old,name);}
        self.nodes[i].name=name.to_owned();
        if let Some(v)=self.tree.shown.remove(&format!("datum-{old}")){self.tree.shown.insert(format!("datum-{name}"),v);}
        Ok(())
    }
}
impl Editor{
    pub(in crate::editor) fn reveal_tree_planes(&mut self){ self.nav.work.hidden=false;self.nav.work.hide_planes=false; }
}

impl Editor {
    pub(in crate::editor) fn edit_tree_datum(&mut self, i:usize) {
        if self.edit_construction(i){return;}
        self.viewport_action("datums");
        let Some(n)=self.doc.views.nodes.get(i) else{return};
        let w=&mut self.nav.work;
        w.key=n.key.clone();
        w.edit=Some(i);
        w.name=n.name.clone();
        w.raw=n.args.to_string();
        w.result.clear();
        w.error.clear();
    }
}
