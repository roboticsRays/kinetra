//! Selection workflow for solid modification features. Picks stay in world
//! coordinates while aiming. Saved feature arguments use the source's frame.
use super::*;
use crate::view::Projection;
use modify::{Point, add, cross, dot, edge_at, screen, segment, unit};
use viewport::Hit;

#[derive(Clone, Default)]
pub(super) struct Tools {
    pub(super) handle: modify::Handle,
    pub(super) axis_pick: bool,
    neutral_pick: bool,
    level_pick: bool,
    line_pick: u8,
    last_node: Option<Point>,
    patches: bool,
    second: modify::Handle,
    level: modify::Handle,
    pub(super) add_face: bool,
    faces: Vec<Hit>,
    along: Option<String>,
    silhouette: bool,
    turn: Option<(Point, Point)>,
    angle: f64,
    align_planes: bool,
    source_ready: bool,
    plane_pick: bool,
    shift: f64,
}
fn point(v: &V) -> Option<Point> {
    serde_json::from_value(v.clone()).ok()
}
fn plane(v: &V) -> Option<(Point, Point)> {
    if let Some(name) = v.as_str() {
        let n = match name {
            "XY" => [0., 0., 1.],
            "XZ" => [0., 1., 0.],
            "YZ" => [1., 0., 0.],
            _ => return None,
        };
        return Some(([0.; 3], n));
    }
    Some((point(&v["origin"])?, unit(point(&v["normal"])?)?))
}
fn coords(frame: Frame) -> V {
    json!({"origin":frame[3],"normal":frame[2]})
}
fn center(part: &Part) -> Point {
    part.local_box
        .map(|(a, b)| add(a, add(b, a, -1.), 0.5))
        .unwrap_or_default()
}
fn project(q: Point, o: Point, n: Point) -> Point {
    add(q, n, dot(add(o, q, -1.), n))
}
fn rotate(u: Point, z: Point, a: f64) -> Point {
    let (s, c) = a.to_radians().sin_cos();
    add(u.map(|x| x * c), cross(z, u), s)
}
fn datum(
    e: &Editor,
    proj: Projection,
    r: Rect,
    q: Pos2,
    axis: bool,
    inside: bool,
) -> Option<(String, Frame)> {
    if !e.construction_visible(!axis) {
        return None;
    }
    let xy = |x| screen(x, proj, r);
    for (i, name) in e.doc.views.datum_names().enumerate() {
        let Some((kind, frame, ext, true)) = e.doc.construction_geometry(i, proj.scale) else {
            continue;
        };
        let [x, y, n, o] = frame;
        if axis && kind == b'e' && segment(q, xy(add(o, x, -30.)), xy(add(o, x, 30.))) < 8. {
            return Some((name.into(), frame));
        }
        if !axis && kind == b'p' {
            let [a, b, c, d] = ext;
            let vs =
                [(a, b), (a, d), (c, d), (c, b), (a, b)].map(|(s, t)| xy(add(add(o, x, s), y, t)));
            let (origin, dir) = proj.ray((q - r.min).into());
            let k = dot(dir, n);
            let u = add(add(origin, dir, dot(add(o, origin, -1.), n) / k), o, -1.);
            if vs.windows(2).any(|s| segment(q, s[0], s[1]) < 6.)
                || inside
                    && k.abs() > 1e-8
                    && (a..=c).contains(&dot(u, x))
                    && (b..=d).contains(&dot(u, y))
            {
                return Some((name.into(), frame));
            }
        }
    }
    None
}
fn snap(part: &Part, h: Hit, q: Pos2, proj: Projection, r: Rect) -> Point {
    let m = &part.mesh;
    let mut at = h.point;
    let mut best = 11.;
    let mut test = |p: Point| {
        let d = screen(p, proj, r).distance(q);
        if d < best {
            at = p;
            best = d;
        }
    };
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for (j, faces) in m.edge_faces.iter().enumerate() {
        if !faces.contains(&h.id) {
            continue;
        }
        if let Ok(k) = detail::EdgeKey::from(m, j) {
            for p in k.ends.into_iter().chain([k.mid]) {
                test(p);
            }
        }
        for v in &m.edges[j] {
            let p = [v.x, v.y, v.z];
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
    }
    if lo[0].is_finite() && Support::pick(m, h.id).is_ok() {
        test(add(lo, add(hi, lo, -1.), 0.5))
    }
    at
}

impl Editor {
    pub(in crate::editor) fn begin_silhouette(&mut self) {
        self.stop_direct();
        let Some(i) = self
            .current_hit()
            .map(|h| h.body)
            .or_else(|| (0..self.doc.parts.len()).find(|&j| self.in_scene(j)))
        else {
            self.message = "Нет видимых тел для разделения".into();
            return;
        };
        self.start_model("split_face", Target::Append(i));
        if let Some(mut p) = self.model_tool.take() {
            p.start_silhouette(self);
            self.model_tool = Some(p);
        }
        self.last_action = Some("silhouette");
    }
}
impl Panel {
    pub(in crate::editor::model3) fn guided(&self) -> bool {
        matches!(
            self.key(),
            "draft" | "replace_face" | "split_face" | "align"
        )
    }
    pub(in crate::editor::model3) fn is_silhouette(&self) -> bool {
        self.live.tools.silhouette
    }
    pub(in crate::editor::model3) fn modify_title(&self) -> String {
        if self.is_silhouette() {
            "Разделить по силуэту".into()
        } else {
            if self.key() == "move" {
                "Переместить / копия".into()
            } else {
                self.op.title()
            }
        }
    }
    pub(super) fn start_modify(&mut self, e: &Editor, edit: bool) {
        if edit {
            return;
        }
        if self.key() == "draft" {
            self.live.tools.neutral_pick = true;
            self.live.need_face = true;
            self.op.args["faces"] = json!([]);
            self.op.anchor = None;
        } else if matches!(self.key(), "split_face" | "replace_face" | "align")
            && self.live.reference == Reference::Destination
        {
            self.live.tools.source_ready = true;
            if let Some(h) = e.current_hit() {
                if self.key() == "replace_face" && e.face.is_none() {
                    self.op.args["_trim"] = json!(true);
                }
                self.live.tools.faces.push(h);
            }
        }
    }
    pub(in crate::editor::model3) fn start_silhouette(&mut self, e: &Editor) {
        self.live.tools = Tools {
            silhouette: true,
            ..Default::default()
        };
        self.live.reference = Reference::Source;
        if let Some(h) = e.current_hit() {
            let _ = self.silhouette_pick(e, h);
        }
    }
    fn silhouette_pick(&mut self, e: &Editor, h: Hit) -> Result<()> {
        let part = &e.doc.parts[h.body];
        let body = part.pick_geometry()?;
        let record = body.try_record()?;
        use kernel::api::record::brep::Surface;
        let view = e.camera.project_axes().map(|v| v[2] as f64);
        let (origin, z, n) = match record.faces.get(h.id as usize).map(|f| &f.surface) {
            Some(Surface::Cylinder { frame, .. }) => {
                let z = unit(cross(frame.x_axis, frame.y_axis)).ok_or("Не найдена ось цилиндра")?;
                let n = unit(add(view, z, -dot(z, view)))
                    .ok_or("Поверните вид поперёк оси цилиндра")?;
                (frame.origin, z, n)
            }
            Some(Surface::Cone {
                frame,
                radius_at_origin,
                half_angle,
            }) => {
                let z = unit(cross(frame.x_axis, frame.y_axis)).ok_or("Не найдена ось конуса")?;
                let slope = half_angle.tan();
                let axial = dot(z, view);
                let lateral = add(view, z, -axial);
                if dot(lateral, lateral) <= (axial * slope).powi(2) || slope.abs() < 1e-10 {
                    return Err("Поверните вид поперёк оси конуса".into());
                }
                let n = unit(add(lateral, z, -slope * slope * axial))
                    .ok_or("Не найден силуэт конуса")?;
                (add(frame.origin, z, -radius_at_origin / slope), z, n)
            }
            Some(Surface::Sphere { frame, .. }) => {
                let up = e.camera.project_axes().map(|v| v[1] as f64);
                (frame.origin, up, view)
            }
            _ => return Err("Выберите цилиндрическую, коническую или сферическую грань".into()),
        };
        let inv = Pose::default().relative(part.spec.component.pose);
        let (o, z, n) = (inv.point(origin), inv.dir(z), inv.dir(n));
        self.target = Target::Append(h.body);
        self.active = Some(h.body);
        self.op.anchor = None;
        self.op.args = json!({"faces":[inv.point(h.point)],"plane":{"origin":o,"normal":n}});
        self.live.reference = Reference::None;
        self.live.tools.faces = vec![h];
        self.live.tools.turn = Some((z, n));
        self.live.tools.angle = 0.;
        Ok(())
    }
    pub(super) fn split_solid(&mut self) -> Result<()> {
        let (o, n) = plane(&self.op.args["plane"]).ok_or("Не задана плоскость силуэта")?;
        self.op = Op::new("split_body", None);
        self.op.args = json!({"plane":"custom","normal":n,"offset":dot(n,o)});
        Ok(())
    }
    fn silhouette_angle(&mut self, a: f64) {
        if let Some((z, n)) = self.live.tools.turn {
            self.live.tools.angle = a;
            self.op.args["plane"]["normal"] = json!(rotate(n, z, a));
        }
    }
    pub(super) fn modify_hint(&self) -> Option<&'static str> {
        let t = &self.live.tools;
        if t.silhouette && self.live.reference == Reference::Source {
            return Some("Выберите цилиндрическую, коническую или сферическую грань");
        }
        if t.patches {
            return Some("Выберите смежные грани на том же теле и нажмите «Готово»");
        }
        if t.line_pick != 0 {
            return Some("Задайте линию разъёма и нажмите «Готово»");
        }
        if self.key() == "draft"
            && self.op.args["_parting"]
                .as_array()
                .is_some_and(|p| p.is_empty())
        {
            return Some("Укажите участки линии разъёма");
        }
        if t.level_pick {
            return Some("Укажите ребро, параллельное плоскости разъёма");
        }
        if t.neutral_pick {
            return Some("Укажите неподвижную плоскость или плоскую грань");
        }
        if t.axis_pick {
            return Some("Выберите прямое ребро или вспомогательную ось");
        }
        if t.plane_pick {
            return Some("Выберите секущую плоскость или грань");
        }
        if t.align_planes {
            match self.live.reference {
                Reference::Source => return Some("Выберите исходную плоскую грань"),
                Reference::Destination => return Some("Выберите целевую плоскость или грань"),
                _ => {}
            }
        }
        if self.key() == "split_face" && self.live.reference == Reference::Source {
            return Some("Выберите разделяемую грань");
        }
        if self.key() == "draft"
            && !self.live.need_face
            && self.op.args["angle"].as_f64() == Some(0.)
            && !(self.op.args["_sides"] == 3
                && self.op.args["_angle2"].as_f64().is_some_and(|x| x != 0.))
            && !(self.op.args["_sides"] == 0 && self.op.args["_absolute"] == true)
        {
            return Some("Задайте ненулевой угол уклона");
        }
        if self.key() == "bounding_solid"
            && self
                .op
                .derived
                .as_ref()
                .is_some_and(|s| s.inputs.is_empty())
        {
            return Some("Выберите тела для построения габарита");
        }
        None
    }
    fn wants_plane(&self) -> bool {
        self.live.tools.neutral_pick
            || self.live.tools.plane_pick
            || self.live.reference == Reference::Destination
                && (matches!(self.key(), "split_face" | "replace_face")
                    || self.live.tools.align_planes)
    }
    fn assign_plane(&mut self, e: &Editor, frame: Frame, label: String) {
        let Some(i) = self.active else {
            return;
        };
        let local = Pose::from_frame(frame)
            .relative(e.doc.parts[i].spec.component.pose)
            .frame();
        match self.key() {
            "draft" => {
                self.op.args["neutral"] = coords(local);
                self.op.args.as_object_mut().unwrap().remove("pull");
                self.live.tools.neutral_pick = false;
            }
            "align" => {
                self.op.args["to_plane"] = coords(local);
                self.live.reference = Reference::None;
            }
            "split_body" => {
                self.op.tool = None;
                self.op.chain = None;
                self.op.args =
                    json!({"plane":"custom","normal":local[2],"offset":dot(local[2],local[3])});
                self.live.tools.plane_pick = false;
            }
            _ => {
                if self.op.tool.take().is_some() {
                    let old = std::mem::take(&mut self.op.args);
                    self.op.args = json!({"faces":old["faces"],"_trim":old["_trim"]});
                }
                self.set_reference_plane(e, frame);
                if self.key() == "replace_face" && self.op.args["_trim"] != true {
                    self.op.args["_fit_plane"] = json!(true);
                }
            }
        }
        self.live.tools.along = Some(label);
        self.live.tools.shift = 0.;
        self.error.clear();
    }

    fn source_face(&mut self, e: &mut Editor, h: Hit) -> Result<()> {
        let i = h.body;
        if self.active != Some(i) {
            if let Some(old) = self.active {
                let pose = e.doc.parts[old]
                    .spec
                    .component
                    .pose
                    .relative(e.doc.parts[i].spec.component.pose);
                for key in ["neutral", "target", "plane"] {
                    if let Some((o, n)) = plane(&self.op.args[key]) {
                        self.op.args[key] = json!({"origin":pose.point(o),"normal":pose.dir(n)});
                    }
                }
                if let Some(pull) = point(&self.op.args["pull"]) {
                    self.op.args["pull"] = json!(pose.dir(pull));
                }
            }
            self.live.tools.faces.clear();
        }
        e.select_hit(h);
        self.active = Some(i);
        self.target = Target::Append(i);
        let faces = &mut self.live.tools.faces;
        if let Some(idx) = faces.iter().position(|v| v.id == h.id) {
            faces.remove(idx);
        } else {
            faces.push(h);
        }
        if faces.len() == 1 {
            e.select_hit(faces[0]);
            self.op.attach(e, i);
        } else {
            self.op.anchor = None;
            let inv = Pose::default().relative(e.doc.parts[i].spec.component.pose);
            self.op.args["faces"] =
                json!(faces.iter().map(|h| inv.point(h.point)).collect::<Vec<_>>());
        }
        if self.op.key == "replace_face" {
            self.op.args["_trim"] = json!(
                faces
                    .iter()
                    .any(|f| Support::pick(e.doc.parts[i].local(), f.id).is_err())
            );
        }
        let ready = !faces.is_empty();
        self.live.tools.source_ready = ready;
        if self.key() == "draft" {
            self.live.need_face = !ready;
        } else if ready && self.live.reference == Reference::Source {
            self.live.reference = Reference::Destination;
        } else if !ready {
            self.live.reference = Reference::Source;
        }
        Ok(())
    }
    fn axis(&mut self, e: &Editor, origin: Point, direction: Point) -> Result<()> {
        let i = self.active.ok_or("Выберите тело")?;
        let inv = Pose::default().relative(e.doc.parts[i].spec.component.pose);
        self.op.args["axis"] = json!(inv.dir(direction));
        self.op.args["origin"] = json!(inv.point(origin));
        self.live.tools.axis_pick = false;
        Ok(())
    }
    pub(super) fn modify_click(&mut self, e: &mut Editor, r: Rect, q: Pos2) -> Result<bool> {
        if !self.guided()
            && !matches!(
                self.key(),
                "split_body" | "move" | "transform_face" | "scale"
            )
        {
            return Ok(false);
        }
        let Some(proj) = e.scene_projection(r) else {
            return Ok(false);
        };
        let edit = matches!(self.target, Target::Edit(..));
        let axis = self.live.tools.axis_pick;
        let pivot = self.live.transform.pivot || self.live.transform.between;
        let waiting = self.wants_plane();
        let split = self.key() == "split_body" && !self.live.need_body && !edit;
        if !waiting && !axis && !pivot && !self.guided() && !split {
            return Ok(false);
        }
        let h = e.hits_at(r, q)?.into_iter().find(|h| !h.is_cut());
        if (waiting || split || axis)
            && let Some((name, f)) = datum(e, proj, r, q, axis, h.is_none())
        {
            if axis {
                self.axis(e, f[3], f[0])?;
            } else {
                self.assign_plane(e, f, name);
            }
            return Ok(true);
        }
        let Some(h) = h else {
            return Ok(false);
        };
        let i = h.body;
        let part = &e.doc.parts[i];
        if self.live.tools.patches {
            self.op.patch_at(part, h.id as usize, Some(h.point))?;
            return Ok(true);
        }
        if self.live.tools.line_pick != 0 {
            let src = self.active.ok_or("Выберите стенку")?;
            let inv = Pose::default().relative(e.doc.parts[src].spec.component.pose);
            let path = self.op.args["_parting"]
                .as_array_mut()
                .ok_or("Задайте линию разъёма")?;
            if self.live.tools.line_pick == 2 {
                let v = inv.point(snap(part, h, q, proj, r));
                if let Some(last) = self.live.tools.last_node {
                    if path.len() >= 64 {
                        return Err("Допускается до 64 участков".into());
                    }
                    if unit(add(last, v, -1.)).is_none() {
                        return Err("Укажите другую точку".into());
                    }
                    path.push(json!([last, v]));
                }
                self.live.tools.last_node = Some(v);
            } else {
                let j = edge_at(&part.mesh, h.id, q, r, proj).ok_or("Укажите ребро разъёма")?;
                let key = detail::EdgeKey::from(&part.mesh, j)?;
                let [a, b] = key.ends.map(|v| inv.point(v));
                let d =
                    unit(add(b, a, -1.)).ok_or("Для замкнутого ребра задайте линию по точкам")?;
                let mut pts = vec![a];
                for v in &part.mesh.edges[j] {
                    let p = inv.point([v.x, v.y, v.z]);
                    let off = cross(add(p, a, -1.), d);
                    if dot(off, off) > 1e-10 {
                        pts.push(p);
                    }
                }
                pts.push(b);
                let pieces = pts.windows(2).map(|p| json!(p)).collect::<Vec<_>>();
                if let Some(i) = path.windows(pieces.len()).position(|v| v == pieces) {
                    path.drain(i..i + pieces.len());
                } else {
                    if path.len() + pieces.len() > 64 {
                        return Err("Слишком много участков. Задайте линию по точкам".into());
                    }
                    path.extend(pieces);
                }
            }
            return Ok(true);
        }
        if self.live.tools.level_pick {
            let (o, n) = plane(&self.op.args["neutral"]).ok_or("Укажите исходную плоскость")?;
            let src = self.active.ok_or("Выберите тело")?;
            let inv = Pose::default().relative(e.doc.parts[src].spec.component.pose);
            let j = edge_at(&part.mesh, h.id, q, r, proj).ok_or("Укажите ребро разъёма")?;
            let key = detail::EdgeKey::from(&part.mesh, j)?;
            let d = dot(add(inv.point(key.mid), o, -1.), n);
            if part.mesh.edges[j]
                .iter()
                .any(|q| (dot(add(inv.point([q.x, q.y, q.z]), o, -1.), n) - d).abs() > 1e-5)
            {
                return Err(
                    "Ребро должно лежать на одном уровне относительно плоскости разъёма".into(),
                );
            }
            self.op.args["_level"] = json!(d);
            self.live.tools.level_pick = false;
            return Ok(true);
        }
        if pivot {
            self.pick_pivot(e, snap(part, h, q, proj, r))?;
            return Ok(true);
        }
        if axis {
            let j = edge_at(&part.mesh, h.id, q, r, proj).ok_or("Укажите прямое ребро")?;
            let k = detail::EdgeKey::from(&part.mesh, j)?;
            let [a, b] = k.ends;
            let d = unit(add(b, a, -1.)).ok_or("Нужно прямое ребро")?;
            if part.mesh.edges[j].iter().any(|pt| {
                let v = cross(d, add([pt.x, pt.y, pt.z], a, -1.));
                dot(v, v) > 1e-10
            }) {
                return Err("Нужно прямое ребро или ось".into());
            }
            self.axis(e, a, d)?;
            return Ok(true);
        }
        if self.is_silhouette() {
            self.silhouette_pick(e, h)?;
            e.select_hit(h);
            return Ok(true);
        }
        if !edit
            && (self.key() == "draft" && !waiting
                || matches!(self.key(), "split_face" | "replace_face")
                    && (self.live.reference == Reference::Source
                        || self
                            .live
                            .tools
                            .faces
                            .iter()
                            .any(|a| a.body == i && a.id == h.id)
                        || self.live.tools.add_face))
        {
            self.source_face(e, h)?;
            self.live.tools.add_face = false;
            return Ok(true);
        }
        if waiting || split && Some(i) == self.active {
            if matches!(self.key(), "split_face" | "replace_face")
                && (Support::pick(&part.mesh, h.id).is_err()
                    || self.key() == "replace_face" && self.op.args["bounded"] == true)
            {
                let src = self.active.ok_or("Выберите исходную грань")?;
                if src == i {
                    return Err("Выберите поверхность другого тела".into());
                }
                let pose = e.doc.parts[src].spec.component.pose;
                let inv = Pose::default().relative(pose);
                let normal = part
                    .pick_geometry()?
                    .face_normal_at(h.id as usize, h.point.into())?
                    .ok_or("Не определена нормаль поверхности")?;
                let old = self.op.args.clone();
                self.op.set_surface_cutter(
                    part,
                    pose,
                    h.id as usize,
                    h.point,
                    [normal.x, normal.y, normal.z],
                )?;
                self.op.args["faces"] = old["faces"].clone();
                self.op.args["_trim"] = old["_trim"].clone();
                self.op.args["_dir"] = json!(inv.dir([normal.x, normal.y, normal.z]));
                self.op.args["_at"] = json!(inv.point(h.point));
                self.op.args["_shift"] = json!(0.);
                self.op.args["_extend"] = json!(0.);
                if self.key() == "replace_face" {
                    self.op.args["bounded"] = json!(old["bounded"] == true);
                    self.op.args["_auto_extend"] = json!(true);
                }
                self.live.reference = Reference::None;
                self.live.tools.along = Some(format!("Поверхность {}", h.id + 1));
                self.error.clear();
                return Ok(true);
            }
            let mut frame = Support::pick(&part.mesh, h.id)
                .map_err(|_| "Выберите плоскую грань или рабочую плоскость")?
                .frame;
            if self.key() == "align" {
                frame[3] = snap(part, h, q, proj, r);
            }
            self.assign_plane(e, frame, format!("Грань {}", h.id + 1));
            return Ok(true);
        }
        if self.key() == "align" && self.live.reference != Reference::None {
            let at = snap(part, h, q, proj, r);
            if self.live.reference == Reference::Source {
                let inv = Pose::default().relative(part.spec.component.pose);
                if self.live.tools.align_planes {
                    let mut f = Support::pick(part.local(), h.id)
                        .map_err(|_| "Нужна плоская грань")?
                        .frame;
                    f[3] = inv.point(at);
                    self.op.args =
                        json!({"bodies":["Base"],"from_plane":coords(f),"angle":0.,"flip":false});
                } else {
                    self.op.args =
                        json!({"bodies":["Base"],"from":inv.point(at),"to":inv.point(at)});
                }
                self.active = Some(i);
                self.target = Target::Append(i);
                e.select_hit(h);
                self.live.reference = Reference::Destination;
                self.live.tools.faces = vec![h];
                self.live.tools.source_ready = true;
            } else {
                self.pick_destination(e, i, h.id, at)?;
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn modify_fields(&mut self, ui: &mut Ui, e: &Editor) {
        let key = self.op.key.clone();
        let k = key.as_str();
        let edit = matches!(self.target, Target::Edit(..));
        if k == "move" && self.op.args.get("angle").is_some() {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.live.tools.axis_pick, "Ось по ребру")
                    .clicked()
                {
                    self.live.tools.axis_pick ^= true;
                    self.live.transform.pivot = false;
                }
                for (j, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                    let mut a = [0.; 3];
                    a[j] = 1.;
                    if ui
                        .selectable_label(point(&self.op.args["axis"]) == Some(a), name)
                        .clicked()
                    {
                        self.op.args["axis"] = json!(a);
                        self.live.tools.axis_pick = false;
                    }
                }
            });
        }
        if k == "split_body" && !self.live.need_body && !edit {
            if ui
                .selectable_label(self.live.tools.plane_pick, "Указать плоскость на модели")
                .clicked()
            {
                self.live.tools.plane_pick ^= true;
            }
        }
        if self.is_silhouette() {
            settings::field(ui, "Операция", |ui| {
                settings::combo(
                    ui,
                    "silhouette-mode",
                    &mut self.live.options.divide,
                    &[
                        (false, "Разделить грани", true),
                        (true, "Разделить тело", true),
                    ],
                );
            });
            ui.label("Направление проекции");
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.live.reference == Reference::Source, "Целевая грань")
                    .clicked()
                {
                    self.live.reference = Reference::Source;
                }
                if let Some(&h) = self.live.tools.faces.first()
                    && ui.button("По виду").clicked()
                    && let Err(err) = self.silhouette_pick(e, h)
                {
                    self.error = err.to_string();
                }
            });
            return;
        }
        if k == "draft" {
            settings::field(ui, "Направление", |ui| {
                if ui
                    .selectable_label(
                        self.live.tools.neutral_pick,
                        self.live.tools.along.as_deref().unwrap_or(
                            if self.live.tools.neutral_pick {
                                "Выбрать"
                            } else {
                                "Плоскость"
                            },
                        ),
                    )
                    .clicked()
                {
                    self.live.tools.level_pick = false;
                    self.live.tools.line_pick = 0;
                    self.live.tools.last_node = None;
                    self.live.tools.neutral_pick = true;
                }
            });
            if !self.live.tools.neutral_pick
                && let Some((_, n)) = plane(&self.op.args["neutral"])
            {
                let mut flip = point(&self.op.args["pull"]).is_some_and(|p| dot(p, n) < 0.);
                if ui
                    .checkbox(&mut flip, "Обратить направление вытяжки")
                    .changed()
                {
                    if flip {
                        self.op.args["pull"] = json!(n.map(|v| -v));
                    } else {
                        self.op.args.as_object_mut().unwrap().remove("pull");
                    }
                }
            }
        }
        if self.guided() && !edit {
            let align = k == "align";
            if align {
                ui.horizontal(|ui| {
                    let t = &mut self.live.tools;
                    if ui
                        .selectable_value(&mut t.align_planes, false, "По точкам")
                        .changed()
                        || ui
                            .selectable_value(&mut t.align_planes, true, "По граням")
                            .changed()
                    {
                        self.live.reference = Reference::Source;
                        t.source_ready = false;
                        t.faces.clear();
                        t.along = None;
                        self.op.args = json!({"bodies":["Base"]});
                    }
                });
            }
            let n = self.live.tools.faces.len();
            let ready = self.live.tools.source_ready;
            let text = if align {
                "Откуда"
            } else if k == "draft" {
                "Грани уклона"
            } else {
                "Исходные грани"
            };
            settings::field(ui, text, |ui| {
                let active = if k == "draft" {
                    !self.live.tools.neutral_pick
                } else {
                    self.live.reference == Reference::Source || self.live.tools.add_face
                };
                if ui
                    .selectable_label(
                        active,
                        if n > 0 {
                            format!("Выбрано · {n}")
                        } else {
                            "Выбрать".into()
                        },
                    )
                    .clicked()
                {
                    if k == "draft" && self.live.tools.neutral_pick {
                        self.assign_plane(e, Profile::default().sketch_frame(), "XY".into());
                    } else if !align && k != "draft" && ready {
                        self.live.tools.add_face = true;
                    } else if k != "draft" {
                        self.live.reference = Reference::Source;
                    }
                }
                if n > 0 && ui.small_button("×").on_hover_text("Снять выбор").clicked() {
                    self.live.tools.faces.clear();
                    self.live.tools.patches = false;
                    self.live.tools.line_pick = 0;
                    self.live.tools.last_node = None;
                    self.live.tools.level_pick = false;
                    self.op.args.as_object_mut().unwrap().remove("_parting");
                    self.live.tools.source_ready = false;
                    self.live.tools.along = None;
                    self.live.tools.add_face = false;
                    if k == "draft" {
                        self.live.need_face = true;
                    } else {
                        self.live.reference = Reference::Source;
                    }
                    self.op.anchor = None;
                }
            });
            if k != "draft" && ready {
                settings::field(
                    ui,
                    if align {
                        "Куда"
                    } else if k == "replace_face" {
                        "Целевая грань"
                    } else {
                        "Инструмент"
                    },
                    |ui| {
                        if ui
                            .selectable_label(
                                self.live.reference == Reference::Destination
                                    && !self.live.tools.add_face,
                                self.live.tools.along.as_deref().unwrap_or(
                                    if self.live.reference == Reference::None {
                                        "Выбрано"
                                    } else {
                                        "Выбрать"
                                    },
                                ),
                            )
                            .clicked()
                        {
                            self.live.reference = Reference::Destination;
                            self.live.tools.patches = false;
                            self.live.tools.add_face = false;
                        }
                    },
                );
                if !align {
                    ui.small(
                        "Для добавления грани нажмите на счётчик выбора или удерживайте Ctrl.",
                    );
                }
            }
        }
        if k == "replace_face"
            && (self.live.reference == Reference::Destination || self.op.tool.is_some())
        {
            let mut bounded = self.op.args["bounded"] == true;
            if ui.checkbox(&mut bounded, "Составная поверхность").changed() {
                self.op.args["bounded"] = json!(bounded);
                if !bounded {
                    self.live.tools.patches = false;
                    self.op.args.as_object_mut().unwrap().remove("patches");
                }
            }
            if bounded && self.op.tool.is_some() && self.live.reference == Reference::None {
                let n = 1 + self.op.args["patches"].as_array().map_or(0, Vec::len);
                ui.horizontal(|ui| {
                    let name = if self.live.tools.patches {
                        "Готово"
                    } else {
                        "Добавить грани"
                    };
                    if ui.selectable_label(self.live.tools.patches, name).clicked() {
                        self.live.tools.patches ^= true;
                    }
                    ui.label(format!("Выбрано · {n}"));
                    if n > 1 && ui.small_button("Сбросить").clicked() {
                        self.op.args.as_object_mut().unwrap().remove("patches");
                    }
                });
                ui.small("Укажите смежные грани одного тела. Используются их фактические границы.");
            }
        }
        if self.wants_plane() && k != "mirror" {
            ui.horizontal_wrapped(|ui| {
                for (j, name) in PLANES.iter().enumerate() {
                    if ui.button(*name).clicked() {
                        self.assign_plane(
                            e,
                            Profile {
                                plane: j,
                                ..Default::default()
                            }
                            .sketch_frame(),
                            name.to_string(),
                        );
                    }
                }
                if e.doc.datum_planes().next().is_some() {
                    ui.menu_button("Плоскости", |ui| {
                        for (name, f) in e.doc.datum_planes() {
                            if ui.button(name).clicked() {
                                self.assign_plane(e, f, name.into());
                                ui.close_menu();
                            }
                        }
                    });
                }
                if self.live.reference == Reference::Destination
                    && !matches!(k, "align" | "mirror")
                    && ui.button("Через центр").clicked()
                    && let Some(i) = self.active
                {
                    let part = &e.doc.parts[i];
                    let face_n = self
                        .live
                        .tools
                        .faces
                        .first()
                        .and_then(|h| h.normal)
                        .map(|d| Pose::default().relative(part.spec.component.pose).dir(d))
                        .unwrap_or([0., 0., 1.]);
                    let n = if k != "split_face" {
                        face_n
                    } else if face_n[0].abs() < 0.8 {
                        [1., 0., 0.]
                    } else {
                        [0., 1., 0.]
                    };
                    self.op.args[if k == "split_face" { "plane" } else { "target" }] =
                        json!({"origin":center(part),"normal":n});
                    self.live.reference = Reference::None;
                    self.live.tools.along = Some("Через центр".into());
                    self.live.tools.shift = 0.;
                }
            });
        }
    }

    fn offset_plane(&mut self, delta: f64) {
        let key = if self.key() == "replace_face" {
            "target"
        } else {
            "plane"
        };
        if let Some((o, n)) = plane(&self.op.args[key]) {
            self.op.args[key] = json!({"origin":add(o,n,delta),"normal":n});
            self.live.tools.shift += delta;
        }
    }
    pub(in crate::editor::model3) fn modify_parameters(&mut self, ui: &mut Ui) -> bool {
        if !self.guided() {
            return false;
        }
        if self.is_silhouette() {
            let mut a = self.live.tools.angle;
            settings::field(ui, "Поворот вида", |ui| {
                settings::measure(ui, ui.max_rect(), &mut a, true, "°", 1., -360. ..=360.)
            });
            if a != self.live.tools.angle {
                self.silhouette_angle(a);
            }
            return true;
        }
        let edit = matches!(self.target, Target::Edit(..));
        match self.key() {
            "draft" => {
                let a = &mut self.op.args;
                let mut mode = a["_sides"].as_u64().unwrap_or_default();
                settings::field(ui, "Разъём", |ui| {
                    settings::combo(
                        ui,
                        "draft-sides",
                        &mut mode,
                        &[
                            (0, "Без разъёма", true),
                            (1, "Одна сторона", true),
                            (2, "Симметрично", true),
                            (3, "Две стороны", true),
                        ],
                    )
                });
                a["_sides"] = json!(mode);
                if mode == 0 {
                    let mut absolute = a["_absolute"] == true;
                    settings::field(ui, "Отсчёт угла", |ui| {
                        settings::combo(
                            ui,
                            "draft-angle",
                            &mut absolute,
                            &[(false, "От грани", true), (true, "От направления", true)],
                        )
                    });
                    a["_absolute"] = json!(absolute);
                }
                let mut level = a["_level"].as_f64().unwrap_or_default();
                settings::field(ui, "Смещение", |ui| {
                    settings::measure(ui, ui.max_rect(), &mut level, true, "мм", 1., -1e6..=1e6)
                });
                a["_level"] = json!(level);
                let mut spatial = a.get("_parting").is_some();
                if (mode != 0 && ui.checkbox(&mut spatial, "Линия разъёма в 3D").changed())
                    || mode == 0 && spatial
                {
                    let t = &mut self.live.tools;
                    t.level_pick = false;
                    t.last_node = None;
                    a["_level"] = json!(0.);
                    if mode != 0 && spatial {
                        a["_parting"] = json!([]);
                        t.line_pick = 1;
                    } else {
                        a.as_object_mut().unwrap().remove("_parting");
                        spatial = false;
                        t.line_pick = 0;
                    }
                }
                if spatial {
                    let t = &mut self.live.tools;
                    ui.horizontal_wrapped(|ui| {
                        for (id, label) in [(1, "По рёбрам"), (2, "По точкам"), (0, "Готово")]
                        {
                            if ui.selectable_value(&mut t.line_pick, id, label).changed() {
                                t.last_node = None;
                            }
                        }
                    });
                    if let Some(path) = a["_parting"].as_array_mut() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("Участков · {}", path.len()));
                            if ui.small_button("Назад").clicked() {
                                path.pop();
                                t.last_node = if t.line_pick == 2 {
                                    path.last().and_then(|v| point(&v[1]))
                                } else {
                                    None
                                };
                            }
                            if ui.small_button("Очистить").clicked() {
                                path.clear();
                                t.last_node = None;
                                if t.line_pick == 0 {
                                    t.line_pick = 1
                                }
                            }
                        });
                    }
                    ui.small("Выберите линию на каждой плоской стенке. Кривые рёбра разбиваются на прямые участки.");
                } else if !self.live.tools.neutral_pick
                    && ui
                        .selectable_label(self.live.tools.level_pick, "Задать уровень по ребру")
                        .clicked()
                {
                    self.live.tools.level_pick ^= true;
                }
                input(ui, "angle", &mut a["angle"]);
                if mode == 3 {
                    let mut angle = a["_angle2"]
                        .as_f64()
                        .or_else(|| a["angle"].as_f64())
                        .unwrap_or(3.);
                    settings::field(ui, "Угол 2", |ui| {
                        settings::measure(
                            ui,
                            ui.max_rect(),
                            &mut angle,
                            true,
                            "°",
                            1.,
                            -89.9..=89.9,
                        )
                    });
                    a["_angle2"] = json!(angle);
                }
                if mode != 0 && !spatial {
                    ui.small("Плоскость разъёма должна пересечь выбранные стенки.");
                }
            }
            "replace_face" | "split_face"
                if self.op.tool.is_some() && self.live.reference == Reference::None =>
            {
                let a = &mut self.op.args;
                let mut d = a["_shift"].as_f64().unwrap_or_default();
                settings::field(ui, "Сдвиг", |ui| {
                    settings::measure(ui, ui.max_rect(), &mut d, true, "мм", 1., -1e6..=1e6)
                });
                a["_shift"] = json!(d);
                ui.small("Сдвиг поверхности вдоль нормали в точке выбора.");
                if self.op.key == "replace_face" {
                    if a["_trim"] != true && a["faces"].as_array().is_some_and(|v| v.len() == 1) {
                        let mut auto = a["_auto_extend"] == true;
                        if ui.checkbox(&mut auto, "Продлить автоматически").changed()
                        {
                            a["_auto_extend"] = json!(auto);
                            a["_extend"] = json!(0.);
                        }
                        if !auto {
                            let mut stock = a["_extend"].as_f64().unwrap_or_default();
                            settings::field(ui, "Продление", |ui| {
                                settings::measure(
                                    ui,
                                    ui.max_rect(),
                                    &mut stock,
                                    true,
                                    "мм",
                                    1.,
                                    0. ..=1e6,
                                )
                            });
                            a["_extend"] = json!(stock);
                            ui.small("Если поверхность за пределами тела, продлите исходную грань до пересечения.");
                        }
                    }
                    let mut flip = a["_reverse"] == true;
                    ui.checkbox(&mut flip, "Оставить другую сторону");
                    a["_reverse"] = json!(flip);
                }
            }
            "align" => {
                let args = &mut self.op.args;
                if args.get("to_plane").is_some() {
                    input(ui, "flip", &mut args["flip"]);
                    input(ui, "angle", &mut args["angle"]);
                    if edit {
                        input(ui, "to_plane", &mut args["to_plane"]);
                    }
                } else if args.get("from").is_some() && self.live.reference != Reference::Source {
                    ui.push_id("align-src", |ui| input(ui, "from", &mut args["from"]));
                    if self.live.reference == Reference::None {
                        ui.push_id("align-dst", |ui| input(ui, "to", &mut args["to"]));
                    } else if ui.button("Ввести конечную точку").clicked() {
                        self.live.reference = Reference::None;
                    }
                }
            }
            _ if self.live.reference == Reference::None => {
                let mut d = self.live.tools.shift;
                settings::field(ui, "Смещение", |ui| {
                    settings::measure(ui, ui.max_rect(), &mut d, true, "мм", 1., -1e6..=1e6)
                });
                if d != self.live.tools.shift {
                    self.offset_plane(d - self.live.tools.shift);
                }
                let key = if self.key() == "replace_face" {
                    "target"
                } else {
                    "plane"
                };
                ui.collapsing("Положение плоскости", |ui| {
                    input(ui, key, &mut self.op.args[key])
                });
            }
            _ => {
                ui.small("Задайте опорную геометрию на модели.");
            }
        }
        if edit {
            ui.collapsing("Исходная геометрия", |ui| {
                for k in ["faces", "neutral", "from_plane"] {
                    if let Some(v) = self.op.args.get_mut(k) {
                        ui.push_id(k, |ui| input(ui, k, v));
                    }
                }
            });
        }
        true
    }

    pub(super) fn modify_overlay(
        &mut self,
        e: &Editor,
        ui: &mut Ui,
        res: &Response,
        r: Rect,
        p: &Painter,
        proj: Projection,
    ) -> bool {
        let key = self.op.key.clone();
        let k = key.as_str();
        if !self.guided()
            && !matches!(
                k,
                "split_body"
                    | "press_pull"
                    | "move"
                    | "transform_face"
                    | "scale"
                    | "combine"
                    | "bounding_solid"
                    | "cell_grid"
            )
        {
            return false;
        }
        if self.live.transform.drag.is_some() {
            return false;
        }
        let xy = |x| screen(x, proj, r);
        let t = &self.live.tools;
        let waiting = self.wants_plane();
        let edit = matches!(self.target, Target::Edit(..));
        if let Some(first) = self.live.transform.first {
            p.circle(xy(first), 5., BLUE, Stroke::new(1.7, Color32::WHITE));
            if let Some(q) = res.hover_pos() {
                p.line_segment([xy(first), q], Stroke::new(1.6, BLUE));
            }
        }
        let mut seam_mid = None;
        if k == "draft"
            && let Some(path) = self.op.args["_parting"].as_array()
            && let Some(part) = self.active.and_then(|i| e.doc.parts.get(i))
            && let Some((_, n)) = plane(&self.op.args["neutral"])
        {
            let pose = part.spec.component.pose;
            let offset = self.op.args["_level"].as_f64().unwrap_or_default();
            for edge in path.iter().take(64) {
                if let (Some(a), Some(b)) = (point(&edge[0]), point(&edge[1])) {
                    let ends = [a, b].map(|v| add(v, n, offset));
                    let line = ends.map(|v| xy(pose.point(v)));
                    seam_mid.get_or_insert(add(ends[0], add(b, a, -1.), 0.5));
                    p.line_segment(line, Stroke::new(5., Color32::WHITE));
                    p.line_segment(line, Stroke::new(3., BLUE));
                    for v in line {
                        p.circle(v, 4., BLUE, Stroke::new(1.5, Color32::WHITE));
                    }
                }
            }
            if let Some(first) = t.last_node {
                let start = xy(pose.point(first));
                p.circle(start, 5., BLUE, Stroke::new(1.7, Color32::WHITE));
                if let Some(q) = res.hover_pos() {
                    p.line_segment([start, q], Stroke::new(1.5, BLUE));
                }
            }
        }
        if k == "replace_face"
            && self.op.args["bounded"] == true
            && let Some(tool) = self.op.tool.as_ref()
            && let Some(part) = e.doc.parts.iter().find(|p| p.spec.model_id == tool.id)
            && let Ok(mut ids) = self.op.target_patches()
        {
            if let Some(i) = self.op.args["tool_face"].as_u64() {
                ids.push(i as usize);
            }
            for (edge, faces) in part.mesh.edges.iter().zip(&part.mesh.edge_faces) {
                if faces.iter().any(|id| ids.contains(&(*id as usize))) {
                    p.add(Shape::line(
                        edge.iter().map(|q| xy([q.x, q.y, q.z])).collect(),
                        Stroke::new(2.4, BLUE),
                    ));
                }
            }
        }
        let aim = t.line_pick == 2
            || self.live.transform.pivot
            || self.live.transform.between
            || k == "align" && !t.align_planes && self.live.reference != Reference::None;
        if !self.is_dragging()
            && !ui.input(|s| s.pointer.any_down())
            && (!edit
                || waiting
                || t.axis_pick
                || t.level_pick
                || t.line_pick == 1
                || t.patches
                || aim)
            && let Some(q) = res.hover_pos()
            && let Ok(hits) = e.hits_at(r, q)
            && let Some(&h) = hits.iter().find(|h| !h.is_cut())
        {
            let part = &e.doc.parts[h.body];
            if aim {
                p.circle(
                    xy(snap(part, h, q, proj, r)),
                    5.,
                    BLUE,
                    Stroke::new(1.7, Color32::WHITE),
                );
            } else if (t.axis_pick || t.level_pick || t.line_pick == 1 || k == "press_pull")
                && let Some(j) = edge_at(&part.mesh, h.id, q, r, proj)
            {
                let pts = part.mesh.edges[j]
                    .iter()
                    .map(|v| xy([v.x, v.y, v.z]))
                    .collect();
                p.add(Shape::line(pts, Stroke::new(3., BLUE)));
            } else if !t.axis_pick
                && (waiting
                    || t.patches
                    || self.live.need_body
                    || self.live.need_face
                    || self.live.reference != Reference::None
                    || matches!(
                        k,
                        "press_pull" | "combine" | "bounding_solid" | "transform_face"
                    )
                    || (k == "draft" && !t.faces.iter().any(|a| a.body == h.body && a.id == h.id))
                    || k == "split_body" && Some(h.body) != self.active)
            {
                e.preview_hit(res, h);
            }
        }
        if self.live.trial.is_none() || !self.live.preview || self.hint().is_some() {
            for h in &t.faces {
                e.preview_hit(res, *h);
            }
        }
        if waiting
            || aim
            || t.axis_pick
            || t.level_pick
            || t.line_pick != 0
            || t.patches
            || self.live.need_body
            || self.live.need_face
            || self.live.reference != Reference::None
        {
            return false;
        }
        let active = if k == "bounding_solid" {
            self.op
                .derived
                .as_ref()
                .and_then(|s| s.inputs.last())
                .and_then(|t| e.doc.parts.iter().position(|p| p.spec.model_id == t.id))
        } else {
            self.active
        };
        let Some(i) = active else {
            return false;
        };
        let Some(part) = e.doc.parts.get(i) else {
            return false;
        };
        let pose = part.spec.component.pose;
        let mid = center(part);
        let a = &self.op.args;
        let mut field = "";
        let mut range = -1e6..=1e6;
        let mut unit_text = "мм";
        let mut guide = None;
        let mut angular = false;
        let mut location = mid;
        let mut direction = [0., 0., 1.];
        let value = match k {
            "draft" => {
                let Some((o, n)) = plane(&a["neutral"]) else {
                    return false;
                };
                let o = add(o, n, a["_level"].as_f64().unwrap_or_default());
                guide = Some((o, n));
                location = point(&a["faces"][0]).unwrap_or(mid);
                let pull = point(&a["pull"]).unwrap_or(n);
                let v = xy(pose.point(add(location, pull, 1.))) - xy(pose.point(location));
                p.arrow(
                    xy(pose.point(location)),
                    v.normalized() * 42.,
                    Stroke::new(2., Color32::from_rgb(0, 164, 132)),
                );
                field = "angle";
                angular = true;
                range = -89.99..=89.99;
                a[field].as_f64()
            }
            "move" if a.get("angle").is_some() => {
                location = add(
                    point(&a["origin"]).unwrap_or(mid),
                    point(&a["translate"]).unwrap_or_default(),
                    1.,
                );
                field = "angle";
                angular = true;
                a[field].as_f64()
            }
            "align" if a.get("to_plane").is_some() => {
                if let Some((o, n)) = plane(&a["to_plane"]) {
                    location = o;
                    guide = Some((o, n));
                }
                field = "angle";
                angular = true;
                a[field].as_f64()
            }
            "align" => {
                let (Some(from), Some(to)) = (point(&a["from"]), point(&a["to"])) else {
                    return false;
                };
                let d = add(to, from, -1.);
                location = to;
                direction = unit(d).unwrap_or([1., 0., 0.]);
                p.extend(Shape::dashed_line(
                    &[xy(pose.point(from)), xy(pose.point(to))],
                    Stroke::new(1.6, BLUE),
                    5.,
                    3.,
                ));
                range = 0. ..=1e6;
                Some(dot(d, d).sqrt())
            }
            "split_face" if t.silhouette => {
                if let Some((o, n)) = plane(&a["plane"]) {
                    guide = Some((o, n));
                    location = project(mid, o, n);
                }
                angular = true;
                range = -360. ..=360.;
                Some(t.angle)
            }
            "split_body" => {
                let (Ok(n), Some(dist)) = (self.op.cutting_normal(), a["offset"].as_f64()) else {
                    return false;
                };
                location = add(mid, n, dist - dot(mid, n));
                guide = Some((location, n));
                direction = n;
                field = "offset";
                Some(dist)
            }
            "replace_face" | "split_face" if self.op.tool.is_some() => {
                field = "_shift";
                direction = point(&a["_dir"]).unwrap_or(direction);
                let d = a[field].as_f64().unwrap_or_default();
                location = add(point(&a["_at"]).unwrap_or(mid), direction, d);
                Some(d)
            }
            "replace_face" | "split_face" => {
                let Some((o, n)) = plane(
                    &a[if k == "replace_face" {
                        "target"
                    } else {
                        "plane"
                    }],
                ) else {
                    return false;
                };
                guide = Some((o, n));
                direction = n;
                location = project(point(&a["faces"][0]).unwrap_or(mid), o, n);
                Some(t.shift)
            }
            "cell_grid" if !self.op.sections.is_empty() => {
                field = "size";
                range = 0.001..=1e6;
                a[field].as_f64()
            }
            "bounding_solid" if !self.op.derived.as_ref().is_none_or(|s| s.inputs.is_empty()) => {
                field = "margin";
                direction = [1., 0., 0.];
                location[0] = part.local_box.map(|v| v.1[0]).unwrap_or_default()
                    + a[field].as_f64().unwrap_or_default();
                a[field].as_f64()
            }
            _ => return false,
        };
        let Some(mut number) = value else {
            return false;
        };
        if let Some((o, n)) = guide
            && seam_mid.is_none()
        {
            let u = unit(cross(
                n,
                if n[2].abs() > 0.9 {
                    [0., 1., 0.]
                } else {
                    [0., 0., 1.]
                },
            ))
            .unwrap_or([1., 0., 0.]);
            let v = cross(n, u);
            let d = part
                .local_box
                .map(|(a, b)| {
                    let l = add(b, a, -1.);
                    dot(l, l).sqrt() * 0.57
                })
                .unwrap_or(20.);
            let c = if k == "align" {
                location
            } else {
                project(mid, o, n)
            };
            let pts = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
                .map(|(x, y)| xy(pose.point(add(add(c, u, x * d), v, y * d))));
            p.add(Shape::convex_polygon(
                pts.to_vec(),
                Color32::from_rgba_unmultiplied(242, 165, 48, 23),
                Stroke::new(1.6, Color32::from_rgb(234, 145, 28)),
            ));
        }
        let mut extra = false;
        let mut angle_offset = Vec2::ZERO;
        if k == "draft"
            && let Some((o, n)) = guide
        {
            let mut level = a["_level"].as_f64().unwrap_or_default();
            let before = level;
            let root = seam_mid.unwrap_or_else(|| project(mid, o, n));
            let dir = point(&a["pull"]).unwrap_or(n);
            let mut second = a["_angle2"].as_f64().unwrap_or(3.);
            let original = second;
            let mode = a["_sides"].as_u64().unwrap_or_default();
            let at = xy(pose.point(root));
            let axis = xy(pose.point(add(root, n, 1.))) - at;
            extra |= ui
                .push_id("draft-plane", |ui| {
                    self.live
                        .tools
                        .level
                        .show(ui, res, at, axis, &mut level, "мм", -1e6..=1e6)
                })
                .inner;
            if mode != 0 {
                let base = seam_mid.unwrap_or_else(|| project(location, o, n));
                let span = part
                    .local_box
                    .map(|(l, h)| dot(add(h, l, -1.), dir).abs() * 0.32)
                    .unwrap_or(3.);
                location = add(base, dir, span);
                direction = dir;
                // Keep both angle arcs and their fields clear of the linear
                // dimension even at a low zoom or on a short wall.
                let pivot = xy(pose.point(location));
                let sep = pivot - at;
                if sep.length() < 130. {
                    let unit = if sep.length() > 0.01 {
                        sep.normalized()
                    } else {
                        vec2(0., -1.)
                    };
                    angle_offset = unit * (130. - sep.length());
                    p.line_segment([pivot, pivot + angle_offset], Stroke::new(1.2, BLUE));
                }
                if mode == 3 {
                    let root = xy(pose.point(add(base, dir, -span)));
                    let primary = pivot + angle_offset;
                    let sep = root - primary;
                    let shift = if sep.length() < 218. {
                        if sep.length() > 0.01 {
                            sep.normalized()
                        } else {
                            vec2(0., 1.)
                        }
                    } else {
                        Vec2::ZERO
                    };
                    let at = root + shift * (218. - sep.length()).max(0.);
                    p.line_segment([root, at], Stroke::new(1.2, BLUE));
                    let axis = xy(pose.point(add(base, dir, -span - 1.))) - root;
                    extra |= ui
                        .push_id("draft-second", |ui| {
                            self.live.tools.second.show(
                                ui,
                                res,
                                at,
                                axis,
                                &mut second,
                                "°",
                                -89.9..=89.9,
                            )
                        })
                        .inner;
                }
            }
            if before != level {
                self.op.args["_level"] = json!(level);
            }
            if original != second {
                self.op.args["_angle2"] = json!(second);
            }
        }
        let at = xy(pose.point(location));
        let axis = xy(pose.point(add(location, direction, 1.))) - at;
        if angular {
            unit_text = "°";
        }
        let before = number;
        let captured = self.live.tools.handle.show(
            ui,
            res,
            at + angle_offset,
            axis,
            &mut number,
            unit_text,
            range,
        );
        if number != before {
            if !field.is_empty() {
                self.op.args[field] = json!(number);
            } else if self.is_silhouette() {
                self.silhouette_angle(number);
            } else if k == "align" {
                self.op.args["to"] = json!(add(location, direction, number - before));
            } else {
                self.offset_plane(number - before);
            }
            self.error.clear();
        }
        captured || extra
    }
}
