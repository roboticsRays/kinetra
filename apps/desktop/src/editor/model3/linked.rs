use super::*;
type Point = [f64; 3];
fn dot(a: Point, b: Point) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn extent(mesh: &Mesh, normal: Point) -> f64 {
    mesh.positions
        .iter()
        .map(|q| dot([q.x, q.y, q.z], normal))
        .fold(f64::NEG_INFINITY, f64::max)
}
pub(super) fn clean_default(v: f64) -> f64 {
    // Do not round numeric user input or meaningful sub-micron offsets.
    let near = (v * 1e9).round() / 1e9;
    if (v - near).abs() <= 8. * f64::EPSILON * v.abs().max(1.) {
        near
    } else {
        v
    }
}
type Surface = kernel::api::record::brep::Surface;
fn minus(a: Point, b: Point) -> Point {
    std::array::from_fn(|j| a[j] - b[j])
}
fn length(v: Point) -> f64 {
    dot(v, v).sqrt()
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct RoundSupport {
    // Axis offset for a cylinder, centre for a sphere. Store in part coordinates.
    centre: Point,
    axis: Option<Point>,
    radius: f64,
}
impl RoundSupport {
    fn new(surface: &Surface, local: assembly::Pose) -> Option<Self> {
        match surface {
            Surface::Cylinder { frame, radius } => {
                let [a, b, c] = frame.x_axis;
                let [x, y, z] = frame.y_axis;
                let dir = minus(
                    local.point([b * z - c * y, c * x - a * z, a * y - b * x]),
                    local.t,
                );
                let norm = length(dir);
                if norm < 1e-10 {
                    return None;
                }
                let axis = dir.map(|v| v / norm);
                let p = local.point(frame.origin);
                Some(Self {
                    axis: Some(axis),
                    centre: minus(p, axis.map(|v| v * dot(p, axis))),
                    radius: *radius,
                })
            }
            Surface::Sphere { frame, radius } => Some(Self {
                axis: None,
                centre: local.point(frame.origin),
                radius: *radius,
            }),
            _ => None,
        }
    }
    fn radial(&self, p: Point) -> Point {
        let d = minus(p, self.centre);
        self.axis.map_or(d, |a| minus(d, a.map(|v| v * dot(d, a))))
    }
    fn resolve(&self, b: &kernel::Body, n: Point, p: Point) -> Result<Point> {
        Ok(self.locate(b, n, p, Default::default())?.1)
    }
    fn locate(
        &self,
        b: &kernel::Body,
        n: Point,
        p: Point,
        pose: assembly::Pose,
    ) -> Result<(usize, Point)> {
        let local = assembly::Pose::default().relative(pose);
        let r = self.radial(p);
        if self.radius <= 1e-8
            || (length(r) - self.radius).abs() > 1e-5
            || (dot(r, n).abs() - self.radius).abs() > 1e-5
        {
            return Err("Точка вне исходной круговой опоры".into());
        }
        let mut found = None;
        for (i, f) in b.try_record()?.faces.iter().enumerate() {
            let Some(other) = Self::new(&f.surface, local) else {
                continue;
            };
            if length(minus(other.centre, self.centre)) > 1e-6
                || !match (self.axis, other.axis) {
                    (None, None) => true,
                    (Some(a), Some(k)) => (dot(a, k).abs() - 1.).abs() < 1e-8,
                    _ => false,
                }
            {
                continue;
            }
            let q: Point = std::array::from_fn(|j| p[j] + r[j] * (other.radius / self.radius - 1.));
            let q = pose.point(q);
            if let Some(t) = b.face_normal_at(i, q.into())?
                && dot(n, local.dir([t.x, t.y, t.z])) > 0.999999
            {
                if found.is_some() {
                    return Err(
                        "Несколько подходящих граней на одной оси. Перевыберите опору".into(),
                    );
                }
                found = Some((i, q));
            }
        }
        found.ok_or_else(|| "Круговая опора потеряна. Перевыберите грань".into())
    }
}

// An oriented cone preserves distance along the axis. A ring torus preserves
// the angles around both circles. Face order is deliberately irrelevant.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct LatheSupport {
    origin: Point,
    axis: Point,
    radius: f64,
    kind: LatheKind,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum LatheKind {
    Cone(f64),
    Torus(f64),
}
impl LatheSupport {
    fn new(surface: &Surface, local: assembly::Pose) -> Option<Self> {
        let (frame, radius, kind) = match surface {
            Surface::Cone {
                frame,
                radius_at_origin,
                half_angle,
            } => (frame, *radius_at_origin, LatheKind::Cone(half_angle.tan())),
            Surface::Torus {
                frame,
                major_radius,
                minor_radius,
                ..
            } if major_radius > minor_radius && *minor_radius > 1e-8 => {
                (frame, *major_radius, LatheKind::Torus(*minor_radius))
            }
            _ => return None,
        };
        let [a, b, c] = frame.x_axis;
        let [x, y, z] = frame.y_axis;
        let dir = minus(
            local.point([b * z - c * y, c * x - a * z, a * y - b * x]),
            local.t,
        );
        let norm = length(dir);
        if norm < 1e-10 {
            return None;
        }
        Some(Self {
            origin: local.point(frame.origin),
            axis: dir.map(|v| v / norm),
            radius,
            kind,
        })
    }
    fn map(&self, other: &Self, p: Point) -> Option<(Point, Point, Point)> {
        let d = minus(p, self.origin);
        let z = dot(d, self.axis);
        let ray = minus(d, self.axis.map(|v| v * z));
        let r = length(ray);
        if r < 1e-8 || (dot(self.axis, other.axis).abs() - 1.).abs() > 1e-9 {
            return None;
        }
        let radial = ray.map(|v| v / r);
        let centre = minus(other.origin, self.origin);
        if length(minus(centre, self.axis.map(|v| v * dot(self.axis, centre)))) > 1e-6 {
            return None;
        }
        match (&self.kind, &other.kind) {
            (LatheKind::Cone(k), LatheKind::Cone(t)) => {
                let slope = t * dot(self.axis, other.axis);
                let next = other.radius + slope * (z - dot(centre, self.axis));
                if next < 1e-8 || (self.radius + k * z - r).abs() > 1e-5 || slope * k <= 0. {
                    return None;
                }
                let normal =
                    |s: f64| std::array::from_fn(|i| (radial[i] - s * self.axis[i]) / s.hypot(1.));
                Some((
                    std::array::from_fn(|i| p[i] + radial[i] * (next - r)),
                    normal(*k),
                    normal(slope),
                ))
            }
            (LatheKind::Torus(a), LatheKind::Torus(b)) => {
                let v = minus(d, radial.map(|x| x * self.radius));
                if length(centre) > 1e-6 || *a <= 1e-8 || (length(v) - a).abs() > 1e-5 {
                    return None;
                }
                let n = v.map(|x| x / a);
                let q =
                    std::array::from_fn(|i| other.origin[i] + radial[i] * other.radius + n[i] * b);
                Some((q, n, n))
            }
            _ => None,
        }
    }
    fn resolve(&self, b: &kernel::Body, n: Point, p: Point) -> Result<Point> {
        Ok(self.locate(b, n, p, Default::default())?.1)
    }
    fn locate(
        &self,
        b: &kernel::Body,
        n: Point,
        p: Point,
        pose: assembly::Pose,
    ) -> Result<(usize, Point)> {
        let local = assembly::Pose::default().relative(pose);
        let mut found = None;
        for (i, f) in b.try_record()?.faces.iter().enumerate() {
            let Some(other) = Self::new(&f.surface, local) else {
                continue;
            };
            let Some((q, was, next)) = self.map(&other, p) else {
                continue;
            };
            let side = dot(n, was);
            if (side.abs() - 1.).abs() > 1e-6 {
                continue;
            }
            let q = pose.point(q);
            if let Some(t) = b.face_normal_at(i, q.into())?
                && dot(next, local.dir([t.x, t.y, t.z])) * side > 0.999999
            {
                if found.is_some() {
                    return Err("Неоднозначная поверхность вращения. Перевыберите грань".into());
                }
                found = Some((i, q));
            }
        }
        found.ok_or_else(|| "Коническая или тороидальная опора потеряна. Перевыберите грань".into())
    }
}

// Face identifiers are ephemeral. A saved pick is local to the occurrence,
// with a witness inside its trimmed patch. Never fall back to the old index.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct SavedSurface {
    point: Point,
    normal: Point,
    shape: SavedShape,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum SavedShape {
    Plane(face::PlaneAnchor),
    Round(RoundSupport),
    Lathe(LatheSupport),
}
impl SavedSurface {
    pub(in crate::editor) fn capture(
        part: &Part,
        id: u32,
        at: Point,
        normal: Point,
    ) -> Result<Self> {
        let local = assembly::Pose::default().relative(part.spec.component.pose);
        let point = local.point(at);
        let normal = local.dir(normal);
        let record = part.pick_geometry()?.try_record()?;
        let surface = &record
            .faces
            .get(id as usize)
            .ok_or("Грань недоступна")?
            .surface;
        let shape = if let Some(r) = RoundSupport::new(surface, local) {
            SavedShape::Round(r)
        } else if let Some(r) = LatheSupport::new(surface, local) {
            SavedShape::Lathe(r)
        } else {
            SavedShape::Plane(face::PlaneAnchor::capture_at(
                part.local(),
                id,
                Some(point),
            )?)
        };
        let saved = Self {
            point,
            normal,
            shape,
        };
        if saved.resolve(part)?.0 != id as usize {
            return Err("Неоднозначная грань. Выберите точку внутри грани".into());
        }
        Ok(saved)
    }

    pub(in crate::editor) fn valid(&self) -> bool {
        (length(self.normal) - 1.).abs() < 1e-6
            && self.point.iter().all(|v| v.is_finite())
            && match &self.shape {
                SavedShape::Plane(p) => p.valid(),
                SavedShape::Round(r) => {
                    r.radius > 1e-8 && r.axis.is_none_or(|a| (length(a) - 1.).abs() < 1e-6)
                }
                SavedShape::Lathe(r) => (length(r.axis) - 1.).abs() < 1e-6,
            }
    }

    pub(in crate::editor) fn resolve(&self, part: &Part) -> Result<(usize, Point)> {
        let pose = part.spec.component.pose;
        match &self.shape {
            SavedShape::Plane(p) => {
                let (id, point) = p.resolve_point(part.local())?;
                Ok((id as usize, pose.point(point)))
            }
            SavedShape::Round(r) => r.locate(part.pick_geometry()?, self.normal, self.point, pose),
            SavedShape::Lathe(r) => r.locate(part.pick_geometry()?, self.normal, self.point, pose),
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Anchor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    witness: Option<Point>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    patch:Option<Box<face::PlaneAnchor>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    round: Option<RoundSupport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lathe: Option<LatheSupport>,
    pub(in crate::editor) predecessor: Option<u64>,
    normal: Point,
    level: f64,
    outer: bool,
}
impl Op {
    fn point(&self) -> Option<Point> {
        let v = match self.key.as_str() {
            "hole" => &self.args["position"],
            "shell" | "offset_face" | "draft" | "replace_face" | "split_face" | "dogbone"
                if self.args["faces"].as_array()?.len() == 1 =>
            {
                &self.args["faces"][0]
            }
            "transform_face" | "press_pull" | "thread" | "dome" => &self.args["face"],
            _ => return None,
        };
        serde_json::from_value(v.clone()).ok()
    }
    fn set_point(&mut self, point: Point) {
        if self.args.get("faces").is_some() {
            self.args["faces"] = json!([point]);
        } else if self.args.get("face").is_some() {
            self.args["face"] = json!(point);
        } else if self.args.get("position").is_some() {
            self.args["position"] = json!(point);
        }
    }
    pub(super) fn attach(&mut self, e: &Editor, i: usize) {
        if e.doc.selected != Some(i) {
            return;
        }
        self.attach_hit(&e.doc.parts[i],e.current_hit(),e.face.as_ref());
    }
    pub(in crate::editor) fn attach_hit(&mut self,part:&Part,hit:Option<viewport::Hit>,support:Option<&Support>) {
        let allowed = ["face", "faces", "position"]
            .iter()
            .any(|key| self.args.get(key).is_some());
        if !allowed {
            return;
        }
        self.anchor = None;
        if let Some(h) = hit {
            let inv = assembly::Pose::default().relative(part.spec.component.pose);
            self.set_point(inv.point(h.point));
        } else if let Some(f) = support {
            let next = Self::new(&self.key, Some(f));
            if let Some(p) = next.point() {
                self.set_point(p)
            }
        }
        if let Some(f) = support {
            let n = f.frame[2];
            let z = dot(n, f.frame[3]);
            self.anchor = Some(Anchor {
                patch:face::PlaneAnchor::capture(part.local(),f.id).ok().map(Box::new),
                witness: f.witness().map(|[a, b]| {
                    let [u, v, _, o] = f.frame;
                    std::array::from_fn(|j| o[j] + a * u[j] + b * v[j])
                }),
                round: None,
                lathe: None,
                predecessor: part.spec.last_active(),
                normal: n,
                level: z,
                outer: (extent(part.local(), n) - z).abs() < 1e-5,
            });
        } else if let Some(h) = hit
            && let Some(n) = h.normal
            && let Ok(b) = part.pick_geometry()
            && let Ok(r) = b.try_record()
            && let Some(f) = r.faces.get(h.id as usize)
        {
            let inv = assembly::Pose::default().relative(part.spec.component.pose);
            let round = RoundSupport::new(&f.surface, inv);
            let lathe = LatheSupport::new(&f.surface, inv);
            if round.is_some() || lathe.is_some() {
                let normal = minus(inv.point(n), inv.t);
                self.anchor = Some(Anchor {
                    witness: None,
                    patch:None,
                    round,
                    lathe,
                    normal,
                    level: dot(normal, inv.point(h.point)),
                    outer: false,
                    predecessor: part.spec.last_active(),
                });
            }
        }
    }
    pub(in crate::editor) fn requires_v22(&self) -> bool {
        self.anchor.as_ref().is_some_and(|a| a.witness.is_some())
    }
    pub(in crate::editor) fn requires_v19(&self) -> bool {
        matches!(self.key.as_str(), "split_body" | "split_result")
            && (self.args.get("keep_name_at").is_some()
                || self.shaped_cut() && self.cut_count().is_ok_and(|n| n > 1))
    }
    pub(in crate::editor) fn requires_v17(&self) -> bool {
        self.chain.is_some() || self.anchor.as_ref().is_some_and(|a| a.lathe.is_some())
    }
    pub(in crate::editor) fn requires_v14(&self) -> bool {
        self.anchor.as_ref().is_some_and(|a| a.round.is_some())
            || matches!(self.key.as_str(), "split_body" | "split_result")
                && (self.args["plane"] == "custom" || self.args.get("cuts").is_some())
    }
    pub(in crate::editor) fn requires_v13(&self) -> bool {
        self.anchor.is_some()
            || matches!(
                self.key.as_str(),
                "split_body" | "split_result" | "snapshot"
            )
    }
    pub(in crate::editor) fn editable_face_count(&self)->usize{
        if matches!(self.key.as_str(),"shell"|"offset_face"|"draft"|"replace_face"|"split_face"|"dogbone"){
            self.args["faces"].as_array().map_or(0,Vec::len)
        }else{0}
    }
    // Older and multi-face operations store a point per patch. Only report
    // missing patches, never turn a kernel/size error into a reference error.
    fn missing_patch(&self,body:&solidarcad_step::Body)->Option<usize>{
        if self.editable_face_count()==0{return None}
        let b=kernel::Body::from_record(body.to_record().ok()?.0).ok()?;
        let n=b.try_record().ok()?.faces.len();
        for (index,p) in self.args["faces"].as_array()?.iter().enumerate(){
            let point:Point=serde_json::from_value(p.clone()).ok()?;
            if !(0..n).any(|j|b.face_normal_at(j,point.into()).ok().flatten().is_some()){return Some(index)}
        }
        None
    }
    pub(in crate::editor) fn on_stage(
        &self,
        spec: &Profile,
        stage: u64,
        body: &solidarcad_step::Body,
        mesh: &Mesh,
    ) -> Result<(solidarcad_step::Body, f64)> {
        let Some(link) = &self.anchor else {
            return self.build(spec, Some(body)).map_err(|e|{
                if let Some(i)=self.missing_patch(body){binding::mark(binding::Slot::FaceAt(i),e)}else{e}
            });
        };
        let op = self.resolve_anchor(spec, stage, body, mesh, link)
            .map_err(|err| binding::mark(binding::Slot::Face,err))?;
        op.build(spec, Some(body))
    }
    fn resolve_anchor(&self,spec:&Profile,stage:u64,body:&solidarcad_step::Body,mesh:&Mesh,link:&Anchor)->Result<Self> {
        let n = link.normal;
        if (dot(n, n) - 1.).abs() > 1e-6 || !spec.follows(stage, link.predecessor) {
            return Err("Исходный шаг опоры недоступен. Перевыберите грань".into());
        }
        let p = self.point().ok_or("Проверьте точку привязки грани")?;
        if (dot(n, p) - link.level).abs() > 1e-4 {
            return Err(
                "Точка вне выбранной опоры. Перевыберите грань или снимите привязку".into(),
            );
        }
        if link.witness.is_some_and(|w| {
            (dot(n, w) - link.level).abs() > 1e-4 || link.round.is_some() || link.lathe.is_some()
        }) {
            return Err("Повреждена контрольная точка опоры".into());
        }
        if let Some(lathe) = &link.lathe {
            if link.round.is_some() {
                return Err("Двойная привязка опоры".into());
            }
            let mut op = self.clone();
            op.set_point(lathe.resolve(&kernel::Body::from_record(body.to_record()?.0)?, n, p)?);
            return Ok(op);
        }
        if let Some(round) = &link.round {
            let mut op = self.clone();
            op.set_point(round.resolve(&kernel::Body::from_record(body.to_record()?.0)?, n, p)?);
            return Ok(op);
        }
        let level = if link.outer {
            extent(mesh, n)
        } else {
            link.level
        };
        let q: Point = std::array::from_fn(|j| p[j] + n[j] * (level - dot(n, p)));
        let b = kernel::Body::from_record(body.to_record()?.0)?;
        // The editable tool location and the independent interior witness
        // must resolve to the *same* bounded face. Never trust a face index.
        let witness = link
            .witness
            .map(|w| -> Point { std::array::from_fn(|j| w[j] + n[j] * (level - dot(n, w))) });
        let mut count = 0;
        for (i, f) in b.try_record()?.faces.iter().enumerate() {
            if !matches!(
                f.surface,
                Surface::Plane { .. } | Surface::PlaneThrough { .. }
            ) {
                continue;
            }
            if let Some(v) = b.face_normal_at(i, q.into())?
                && dot(n, [v.x, v.y, v.z]) > 0.999999
            {
                if let Some(w) = witness
                    && b.face_normal_at(i, w.into())?.is_none()
                {
                    let same_patch=link.patch.as_ref().is_some_and(|patch|{
                        patch.original_at(link.witness) && patch.resolve(mesh).is_ok_and(|id|id as usize==i)
                    });
                    if !same_patch{return Err("Точка операции и исходная опора теперь на разных участках. Перевыберите грань".into());}
                }
                count += 1;
            }
        }
        if count != 1 {
            return Err("Опора потеряна или неоднозначна. Перевыберите грань".into());
        }
        let mut op = self.clone();
        op.set_point(q);
        Ok(op)
    }
    pub(super) fn cut_count(&self) -> Result<usize> {
        match self.args.get("cuts") {
            None => Ok(1),
            Some(v) => v
                .as_f64()
                .filter(|n| n.fract() == 0. && (1.0..=99.).contains(n))
                .map(|n| n as usize)
                .ok_or_else(|| "Укажите целое число сечений от 1 до 99".into()),
        }
    }
    pub(super) fn cutting_normal(&self) -> Result<Point> {
        let v = match self.args["plane"].as_str() {
            Some("XY") => [0., 0., 1.],
            Some("YZ") => [1., 0., 0.],
            Some("XZ") => [0., 1., 0.],
            Some("custom") => serde_json::from_value(self.args["normal"].clone())
                .map_err(|_| "Укажите три координаты нормали")?,
            _ => return Err("Проверьте плоскость разделения".into()),
        };
        let norm = dot(v, v).sqrt();
        if !norm.is_finite() || norm < 1e-10 {
            return Err("Нормаль плоскости должна быть ненулевой".into());
        }
        Ok(v.map(|x| x / norm))
    }
    pub(super) fn split_controls(&mut self, ui: &mut Ui, e: &Editor, i: usize, edit: bool) {
        let was_surface = self.args["plane"] == "face";
        let was_chain = self.args["plane"] == "chain";
        ui.horizontal_wrapped(|ui| {
            for plane in ["XY", "YZ", "XZ"] {
                ui.selectable_value(&mut self.args["plane"], json!(plane), plane);
            }
            if ui
                .selectable_value(&mut self.args["plane"], json!("custom"), "По нормали")
                .clicked()
                && self.args.get("normal").is_none()
            {
                self.args["normal"] = json!([0, 0, 1]);
            }
            ui.menu_button("Взять плоскость", |ui| {
                let mut assign = |ui: &mut Ui, name: &str, f: extrusion::Frame| {
                    if ui.button(name).clicked() {
                        self.args["plane"] = json!("custom");
                        self.args["normal"] = json!(f[2]);
                        self.args["offset"] = json!(clean_default(dot(f[2], f[3])));
                        ui.close_menu();
                    }
                };
                if e.doc.selected == Some(i)
                    && let Some(s) = &e.face
                {
                    assign(ui, "Выбранная грань", s.frame);
                }
                let pose = e.doc.parts[i].spec.component.pose;
                for (idx, sk) in e.doc.sketches.iter().enumerate() {
                    let world = assembly::Pose::from_frame(sk.sketch_frame());
                    assign(
                        ui,
                        &format!("Эскиз {}", idx + 1),
                        world.relative(pose).frame(),
                    );
                }
                for (name, plane) in e.doc.datum_planes() {
                    assign(
                        ui,
                        name,
                        assembly::Pose::from_frame(plane).relative(pose).frame(),
                    );
                }
                ui.small("Копируется положение опоры в момент выбора.");
            });
        });
        if was_chain && self.args["plane"] != "chain" {
            self.chain = None;
            self.args = json!({"plane":self.args["plane"],"normal":self.args.get("normal").cloned().unwrap_or(json!([0,0,1])),"offset":self.args.get("offset").cloned().unwrap_or(json!(0.))});
        }
        if was_surface && self.args["plane"] != "face" {
            self.tool = None;
            let fields = self.args.as_object_mut().unwrap();
            fields.remove("tool_face");
            fields.remove("surface_key");
            fields.remove("bounded");
            fields.remove("patches");
            fields.entry("offset").or_insert(json!(0.0));
        }
        if let Err(err) = self.chain_menu(ui, e, i) {
            ui.colored_label(ui.colors().error, err.to_string());
        }
        if let Err(err) = self.cutter_controls(ui, e, i) {
            ui.colored_label(ui.colors().error, err.to_string());
        }
        if self.args["plane"] == "chain" {
            if let Err(err) = self.chain_controls(ui) {
                ui.colored_label(ui.colors().error, err.to_string());
            }
            return;
        }
        if self.args["plane"] == "face" {
            if let Ok(key) = serde_json::from_value::<Cutter>(self.args["surface_key"].clone()) {
                let tool = self
                    .tool
                    .as_ref()
                    .and_then(|t| e.doc.parts.iter().position(|p| p.spec.model_id == t.id))
                    .map(|j| e.doc.name(j))
                    .unwrap_or_else(|| "Снимок".into());
                ui.label(format!("{tool} · {}", key.title()));
            }
            let mut bounded = self.args["bounded"] == true;
            if ui
                .checkbox(&mut bounded, "По границам граней без продления")
                .changed()
            {
                if bounded {
                    self.args["bounded"] = json!(true);
                } else if let Some(fields) = self.args.as_object_mut() {
                    fields.remove("bounded");
                    fields.remove("patches");
                }
            }
            if bounded {
                if let Err(err) = self.patch_controls(ui, e) {
                    ui.colored_label(ui.colors().error, err.to_string());
                }
                ui.small("Выберите примыкающие грани одного тела. Их общая поверхность должна пройти насквозь.");
            } else {
                ui.small("Поверхность должна пройти насквозь. Тело-инструмент останется в сборке.");
            }
            return;
        }
        if self.args["plane"] == "custom" {
            input(ui, "normal", &mut self.args["normal"]);
        }
        input(ui, "offset", &mut self.args["offset"]);
        {
            let mut n = self.cut_count().unwrap_or(1);
            let room = 100usize.saturating_sub(e.doc.parts.len() + e.doc.deferred.len());
            let limit = if edit { 99 } else { room.max(1) };
            ui.horizontal(|ui| {
                ui.label("Число сечений");
                if ui.add(DragValue::new(&mut n).range(1..=limit)).changed() {
                    self.args["cuts"] = json!(n);
                    if n > 1 && self.args.get("pitch").is_none() {
                        self.args["pitch"] = json!(1.);
                    }
                }
            });
            ui.small(format!("Число связанных частей · {}", n + 1));
        }
        if self.cut_count().is_ok_and(|n| n > 1) {
            input(ui, "pitch", &mut self.args["pitch"]);
        }
        ui.small("Смещение от начала координат вдоль единичной нормали. По умолчанию исходное имя остаётся с отрицательной стороны.");
    }
    pub(super) fn keep_controls(&mut self, ui: &mut Ui, e: &Editor, i: usize) {
        let hit = e.current_hit().filter(|h| h.body == i).map(|h| {
            let inv = assembly::Pose::default().relative(e.doc.parts[i].spec.component.pose);
            inv.point(h.point).map(clean_default)
        });
        let mut keep = self.args.get("keep_name_at").is_some();
        if ui
            .checkbox(&mut keep, "Сохранить имя и связи у части с точкой")
            .changed()
        {
            if keep {
                self.args["keep_name_at"] = json!(hit.unwrap_or([0.; 3]));
            } else if let Some(obj) = self.args.as_object_mut() {
                obj.remove("keep_name_at");
            }
        }
        if keep {
            if let Some(hit) = hit
                && ui.button("Взять точку на выбранной грани").clicked()
            {
                self.args["keep_name_at"] = json!(hit);
            }
            input(ui, "keep_name_at", &mut self.args["keep_name_at"]);
            ui.small("Укажите точку в одной части или на её внешней грани, вне линии разреза.");
        }
    }
    fn keep_point(&self) -> Result<Option<Point>> {
        let Some(v) = self.args.get("keep_name_at") else {
            return Ok(None);
        };
        let point: Point =
            serde_json::from_value(v.clone()).map_err(|_| "Укажите три координаты точки")?;
        if !point.iter().all(|v| v.is_finite()) {
            return Err("Проверьте координаты точки".into());
        }
        Ok(Some(point))
    }
    // A linked result refers to a persistent feature ID, not to the
    // parent's last operation or its current row in the tree.
    pub(in crate::editor) fn split_origin(&self) -> Option<[u64; 2]> {
        let owner = self.tool.as_ref()?.id;
        let step = self.args["source_step"].as_u64()?;
        (self.key == "split_result" && owner != 0 && step != 0).then_some([owner, step])
    }
    pub(super) fn split_source(&self, d: &Document) -> Option<(usize, usize, Self)> {
        let [owner, step] = self.split_origin()?;
        let i = d.parts.iter().position(|p| p.spec.model_id == owner)?;
        let p = &d.parts[i].spec;
        let k = p.details.iter().position(|op| op.id == step)?;
        let Kind::Model(source) = &p.details[k].kind else {
            return None;
        };
        (source.key == "split_body" && !p.details[k].disabled && p.active_counts().ok()?.1 > k)
            .then(|| (i, k, source.clone()))
    }
    // Only explicit authoring can change the number of dependent bodies.
    // Replaying a damaged file must never silently discard or fabricate parts.
    pub(super) fn split_operands(&mut self, part: &Part) -> Result<Vec<Operand>> {
        let src = Operand::new(part, part.spec.component.pose)?;
        if !self.shaped_cut() {
            return Ok(vec![src; self.cut_count()?]);
        }
        let (body, _) =
            solidarcad_step::Body::from_record(&serde_json::from_str(&src.record)?, false)?;
        let pieces = self.pieces(&body)?;
        if pieces.len() > 2 || self.args.get("cuts").is_some() {
            self.args["cuts"] = json!(pieces.len() - 1);
        }
        pieces
            .into_iter()
            .skip(1)
            .map(|(piece, _)| {
                Ok(Operand {
                    id: src.id,
                    record: Editor::piece_record(&piece)?.into(),
                })
            })
            .collect()
    }
    pub(super) fn shaped_cut(&self) -> bool {
        self.args["plane"] == "chain" || self.args["plane"] == "face"
    }
    // Return the source first, then its siblings in the native operation order.
    fn pieces(&self, body: &solidarcad_step::Body) -> Result<Vec<(solidarcad_step::Body, f64)>> {
        let parts = if self.args["plane"] == "chain" {
            self.chain_pieces(body)?
        } else {
            self.surface_pieces(body)?
        };
        if !(2..=100).contains(&parts.len()) {
            return Err("Требуется от 2 до 100 частей".into());
        }
        let mut total = 0.;
        let mut result = Vec::with_capacity(parts.len());
        let mut matched = None;
        let keep = self.keep_point()?;
        for (i, p) in parts.into_iter().enumerate() {
            let v = p.volume(1e-9)?;
            if !v.is_finite() || v <= 0. {
                return Err("Пустая часть разделения".into());
            }
            total += v;
            if let Some(q) = keep
                && kernel::Body::from_record(p.to_record()?.0)?.classify_point(q.into())?
                    != kernel::PointClass::Outside
                && matched.replace(i).is_some()
            {
                return Err(
                    "Точка принадлежит нескольким частям. Укажите точку вне разреза".into(),
                );
            }
            result.push((p, v));
        }
        if !total.is_finite() || (total - body.volume(1e-9)?).abs() > 1e-6 * total.max(1.) {
            return Err("Разделение не сохраняет объём".into());
        }
        if keep.is_some() {
            let index = matched.ok_or("Точка вне разделяемого тела")?;
            result[..=index].rotate_right(1);
        }
        Ok(result)
    }
    pub(super) fn partition(
        &self,
        body: &solidarcad_step::Body,
        derived: bool,
    ) -> Result<(solidarcad_step::Body, f64)> {
        use kernel::api::record::Plane;
        let cuts = self.cut_count()?;
        let piece = if !derived {
            0
        } else {
            match self.args.get("piece") {
                None => 1,
                Some(v) => v
                    .as_u64()
                    .filter(|&j| j > 0 && j <= cuts as u64)
                    .ok_or("Некорректный номер части")? as usize,
            }
        };
        if self.shaped_cut() {
            let mut pieces = self.pieces(body)?;
            if pieces.len() != cuts + 1 {
                return Err(format!(
                    "Изменилось число частей с {} до {}. Проверьте кривые и положение инструмента в операции разделения",
                    cuts + 1,
                    pieces.len()
                )
                .into());
            }
            return Ok(pieces.swap_remove(piece));
        }
        let n = self.cutting_normal()?;
        let pitch = if cuts == 1 {
            0.
        } else {
            self.args["pitch"]
                .as_f64()
                .filter(|x| x.is_finite() && *x > 1e-7)
                .ok_or("Шаг между сечениями должен быть положительным")?
        };
        let offset = self.args["offset"]
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or("Проверьте смещение")?;
        let cross =
            |[a, b, c]: Point, [x, y, z]: Point| [b * z - c * y, c * x - a * z, a * y - b * x];
        let axis = if n[0].abs() < 0.8 {
            [1., 0., 0.]
        } else {
            [0., 1., 0.]
        };
        let t = cross(n, axis);
        let x = t.map(|v| v / dot(t, t).sqrt());
        let y = cross(n, x);
        // An interior piece has two bounding planes. Rebuild only those cuts,
        // always from the same pre-split solid, independently of sibling order.
        let mut base = kernel::Body::from_record(body.to_record()?.0)?;
        let piece = if let Some(q) = self.keep_point()? {
            if base.classify_point(q.into())? == kernel::PointClass::Outside {
                return Err("Точка вне разделяемого тела".into());
            }
            let mut keep = 0;
            for k in 0..cuts {
                let side = dot(n, q) - (offset + pitch * k as f64);
                if side.abs() <= 1e-7 {
                    return Err("Точка на плоскости разделения".into());
                }
                if side > 0. {
                    keep += 1;
                }
            }
            if piece == 0 {
                keep
            } else if piece <= keep {
                piece - 1
            } else {
                piece
            }
        } else {
            piece
        };
        for (index, positive) in [
            (piece.checked_sub(1), true),
            ((piece < cuts).then_some(piece), false),
        ] {
            let Some(j) = index else { continue };
            let level = offset + pitch * j as f64;
            if !level.is_finite() || level.abs() > 1e9 {
                return Err("Сечение вне допустимого диапазона".into());
            }
            let plane = Plane {
                origin: n.map(|v| v * level).into(),
                x: x.into(),
                y: y.into(),
            };
            let parts = kernel::split_body(&base, &kernel::SplitTool::Plane(plane))?;
            if parts.len() != 2 {
                return Err(format!("Сечение {} должно разделить тело на две части", j + 1).into());
            }
            let mut kept = None;
            for b in parts {
                let c = kernel::measure_mass(&b)?.centroid;
                let side = dot(n, [c.x, c.y, c.z]) - level;
                if !side.is_finite() || side.abs() < 1e-8 {
                    return Err("Неоднозначный результат разделения".into());
                }
                if (side > 0.) == positive && kept.replace(b).is_some() {
                    return Err("Несколько результатов на одной стороне".into());
                }
            }
            base = kept.ok_or("Нет материала по одну сторону плоскости")?;
        }
        let (out, _) = solidarcad_step::Body::from_record(base.try_record()?, true)?;
        let volume = out.volume(1e-9)?;
        if !volume.is_finite() || volume <= 0. {
            return Err("Пустая часть".into());
        }
        Ok((out, volume))
    }
    pub(super) fn snapshot(&self) -> Result<(solidarcad_step::Body, f64)> {
        let src = self.tool.as_ref().ok_or("Нет геометрии")?;
        let data = exchange::snapshot_json(&src.record)?;
        let (body, _) =
            solidarcad_step::Body::from_record(&serde_json::from_slice(&data)?, false)?;
        if self.key=="snapshot" && (self.args.get("_offset").is_some() || self.args.get("_rotation").is_some()) {
            let mut pose=assembly::Pose::default();
            let angles:[f64;3]=serde_json::from_value(self.args.get("_rotation").cloned().unwrap_or(json!([0,0,0])))?;
            for (i,a) in angles.into_iter().enumerate(){
                let mut axis=[0.;3];axis[i]=1.;
                pose.rotate(axis,a.to_radians(),[0.;3]);
            }
            pose.t=serde_json::from_value(self.args.get("_offset").cloned().unwrap_or(json!([0,0,0])))?;
            pose.validate()?;
            pose.apply(&body)?;
        }
        let v = body.volume(1e-9)?;
        if !v.is_finite() || v <= 0. {
            return Err("Недопустимый объём".into());
        }
        Ok((body, v))
    }
}
impl Profile {
    pub(super) fn refresh_output(&mut self, doc: Option<&Document>) -> Result<()> {
        let Some(op) = self.base.as_mut().filter(|o| o.key == "split_result") else {
            return Ok(());
        };
        let tool = op.tool.as_mut().ok_or("Нет источника разделения")?;
        if tool.id == 0 {
            return Ok(());
        }
        let Some(doc) = doc else {
            tool.id = 0;
            return Ok(());
        };
        let parent = doc
            .parts
            .iter()
            .find(|p| p.spec.model_id == tool.id)
            .ok_or("Источник разделения удалён")?;
        let id = op.args["source_step"]
            .as_u64()
            .ok_or("Не задан шаг разделения")?;
        let mut before = parent.spec.clone();
        let k = before
            .details
            .iter()
            .position(|d| d.id == id)
            .ok_or("Есть зависимая часть. Сначала удалите её или снимите связь")?;
        if before.active_counts()?.1 <= k || before.details[k].disabled {
            return Err("Сначала отсоедините зависимую часть разделения".into());
        }
        let Kind::Model(split) = &before.details[k].kind else {
            return Err("Исходная операция заменена".into());
        };
        if split.key != "split_body" {
            return Err("Шаг разделения потерян".into());
        }
        let split = split.clone();
        let piece = op.args.get("piece").cloned().unwrap_or(json!(1));
        op.args = split.args.clone();
        op.args["source_step"] = json!(id);
        op.args["piece"] = piece;
        before.resume_at = Some(id);
        before.component.pose = Default::default();
        let mut split = split;
        split.args["piece"] = op.args["piece"].clone();
        *tool = split.output_operand(&before.make()?)?;
        Ok(())
    }
}
impl Editor {
    fn piece_record(body: &solidarcad_step::Body) -> Result<String> {
        let record = serde_json::to_string(&body.to_record()?.0)?;
        if record.len() > 8_000_000 {
            return Err("Слишком большой объём геометрии".into());
        }
        Ok(record)
    }
    pub(super) fn split_label(name: &str, step: u64, piece: usize) -> String {
        if step <= 1 {
            format!("{name} · часть {piece}")
        } else {
            format!("{name} · разделение #{step} · часть {piece}")
        }
    }
    #[cfg(test)]
    pub(super) fn split_selected(&mut self, i: usize, op: Op) -> Result<()> {
        Panel::new(op, Target::Append(i), Some(i)).apply(self)
    }
    pub(super) fn partition_doc(mut d: Document, i: usize, mut op: Op) -> Result<Document> {
        let part = d.parts.get(i).ok_or("Нет тела")?;
        let operands = op.split_operands(part)?;
        let cuts = operands.len();
        if d.parts.len() + d.deferred.len() + cuts > 100 {
            return Err("Предел проекта — 100 тел".into());
        }
        let mut p = part.spec.clone();
        let mut output = op.clone();
        output.key = "split_result".into();
        output.chain = None;
        p.insert_detail(Detail {
            id: 0,
            disabled: false,
            after: 0,
            expressions: Default::default(),
            kind: Kind::Model(op),
        });
        p.prepare_stages()?;
        output.args["source_step"] = json!(p.next_stage);
        let pose = p.component.pose;
        d.parts[i] = Rc::new(p.make()?);
        if cuts > 1 {
            d.parts.try_reserve(cuts)?;
        }
        for (index, operand) in operands.into_iter().enumerate() {
            let k = index + 1;
            output.args["piece"] = json!(k);
            output.tool = Some(operand);
            let mut new = Profile {
                base: Some(output.clone()),
                model_id: d.next_id(),
                ..Default::default()
            };
            new.component.pose = pose;
            new.component.name = Self::split_label(&d.name(i), d.parts[i].spec.next_stage, k + 1);
            new.seed(&d.variables);
            d.selected = Some(d.parts.len());
            d.parts.push(Rc::new(new.make()?));
        }
        d.solve()?;
        Ok(d)
    }
    pub(super) fn detach_body(&mut self, i: usize, copy: bool) -> Result<()> {
        let mut d = self.doc.clone();
        let src = d.parts.get(i).ok_or("Нет тела")?;
        if copy && d.parts.len() + d.deferred.len() >= 100 {
            return Err("Предел проекта — 100 тел".into());
        }
        let mut tool = Operand::new(src, src.spec.component.pose)?;
        tool.id = 0;
        let mut p = Profile {
            model_id: src.spec.model_id,
            component: src.spec.component.clone(),
            base: Some(Op {
                key: "snapshot".into(),
                args: json!({}),
                tool: Some(tool),
                chain: None,
                sections: vec![],
                derived: None,
                array: None,
                anchor: None,
            }),
            ..Default::default()
        };
        p.component.source = None;
        if copy {
            p.model_id = d.next_id();
            p.component.name = format!("{} · копия", d.name(i));
            p.component.code.clear();
            p.component.mates.clear();
            p.component.fixed = false;
            p.component.pose.t[0] += 10.;
            d.selected = Some(d.parts.len());
            d.parts.push(Rc::new(p.make()?));
        } else {
            d.parts[i] = Rc::new(p.make()?);
        }
        d.solve()?;
        self.change(d);
        self.message = if copy {
            "Независимая копия со сдвигом X на 10 мм"
        } else {
            "Связи геометрии сняты. Доступна отмена"
        }
        .into();
        Ok(())
    }
}

impl Document {
    // Keep a split result out of the active assembly, the picker, the BOM
    // and exports while its source operation lies beyond the history cursor.
    // Instance geometry is recovered from the seed, including for saved versions.
    pub(in crate::editor) fn stored_profiles(&self) -> Vec<Profile> {
        self.parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .map(|p| {
                let mut spec = p.spec.clone();
                if let Some(op) = spec.base.as_mut().filter(|op| op.array.is_some())
                    && let Some(src) = op.tool.as_mut()
                {
                    src.record = "".into();
                }
                spec
            })
            .collect()
    }
    pub(in crate::editor) fn stored_hidden(&self) -> Vec<usize> {
        self.hidden
            .iter()
            .copied()
            .filter(|&i| self.user_hidden(i))
            .chain(
                self.deferred
                    .iter()
                    .enumerate()
                    .filter_map(|(i, (_, hidden))| hidden.then_some(self.parts.len() + i)),
            )
            .collect()
    }
    // On a transactional copy, make every stored row available for
    // reference checks. This does not enable any suppressed operation.
    pub(in crate::editor) fn collect_outputs(&mut self) -> Result<()> {
        if self.parts.len() + self.deferred.len() > 100 {
            return Err("Предел проекта — 100 тел".into());
        }
        let n = self.parts.len();
        let held = self.deferred.len();
        // When an operation is inserted while the cursor is rolled back, new
        // components precede the inactive suffix. Its internal indexes must
        // follow that suffix, not point to the newly appended components.
        if held != 0 && !self.views.paused_order.is_empty() {
            let old = self
                .views
                .paused_order
                .len()
                .checked_sub(held)
                .ok_or("Некорректная история сборки")?;
            if old > n {
                return Err("Изменился состав сборки при откате".into());
            }
            if n > old {
                let map = (0..old).chain(n..n + held).collect::<Vec<_>>();
                for sketch in &mut self.deferred_sketches {
                    sketch.remap_body_positions(&map)?;
                }
                for (p, _) in &mut self.deferred {
                    let mut spec = p.spec.clone();
                    if spec.remap_body_positions(&map)? {
                        *p = Rc::new(spec.make()?);
                    }
                }
            }
        }
        for (p, hidden) in std::mem::take(&mut self.deferred) {
            if hidden {
                self.hidden.push(self.parts.len());
            }
            self.parts.push(p);
        }
        Ok(())
    }
    pub(in crate::editor) fn reconcile_outputs(&mut self) -> Result<()> {
        self.collect_outputs()?;
        let mut pause = self.views.build.held_bodies();
        let explicit = !pause.is_empty();
        let mut siblings = std::collections::BTreeSet::new();

        for p in &self.parts {
            let Some(op) = p.spec.base.as_ref().filter(|v| v.key == "split_result") else {
                continue;
            };
            let Some(id) = op.tool.as_ref().map(|t| t.id).filter(|id| *id != 0) else {
                continue;
            };
            let parent = &self
                .parts
                .iter()
                .find(|q| q.spec.model_id == id)
                .ok_or("Источник разделения удалён")?
                .spec;
            let source = op.args["source_step"]
                .as_u64()
                .ok_or("Нет шага разделения")?;
            let k = parent
                .details
                .iter()
                .position(|d| d.id == source)
                .ok_or("Сначала отсоедините зависимые части разделения")?;
            let Kind::Model(split) = &parent.details[k].kind else {
                return Err("Шаг разделения потерян".into());
            };
            let piece = op
                .args
                .get("piece")
                .map_or(Some(1), V::as_u64)
                .ok_or("Недопустимый номер части")?;
            if piece == 0
                || piece > split.cut_count()? as u64
                || !siblings.insert((id, source, piece))
            {
                return Err("Повторяющийся или недопустимый номер части разделения".into());
            }
            if split.key != "split_body" {
                return Err("Исходный шаг разделения заменён".into());
            }
            if parent.active_counts()?.1 <= k || parent.details[k].disabled {
                pause.insert(p.spec.model_id);
            }
        }
        if pause.is_empty() && self.views.paused_order.is_empty() {
            return Ok(());
        }
        // Keep the order seen by the user before the first rollback.
        let mut order = std::mem::take(&mut self.views.paused_order);
        let mut keys = std::collections::BTreeSet::new();
        if self
            .parts
            .iter()
            .any(|p| p.spec.model_id == 0 || !keys.insert(p.spec.model_id))
        {
            if order.is_empty() && pause.is_empty() {
                return Ok(());
            }
            return Err("Для отката нужны уникальные номера деталей".into());
        }
        if order.iter().any(|id| !keys.contains(id)) {
            return Err("Потерян компонент в истории сборки".into());
        }
        for p in &self.parts {
            if !order.contains(&p.spec.model_id) {
                order.push(p.spec.model_id);
            }
        }
        if !pause.is_empty() {
            loop {
                let count = pause.len();
                let active = self
                    .parts
                    .iter()
                    .map(|p| !pause.contains(&p.spec.model_id))
                    .collect::<Vec<_>>();
                for p in &self.parts {
                    if pause.contains(&p.spec.model_id) {
                        continue;
                    }
                    let inputs = p.spec.active_inputs()?;
                    if p.spec
                        .component
                        .mates
                        .iter()
                        .any(|m| active.get(m.target) == Some(&false))
                        || !inputs.ready(&active)?
                        || pause.iter().any(|&id| inputs.uses_limit(id))
                    {
                        pause.insert(p.spec.model_id);
                    }
                }
                if pause.len() == count {
                    break;
                }
            }
            if !explicit && pause.len() == self.parts.len() {
                return Err("Цикл разделения тел".into());
            }
            self.index_occurrences()?;
        }
        let mut sorted = Vec::new();
        for held in [false, true] {
            for id in order.iter().filter(|id| pause.contains(*id) == held) {
                sorted.push(
                    self.parts
                        .iter()
                        .position(|p| p.spec.model_id == *id)
                        .ok_or("Потеряно тело")?,
                );
            }
        }
        self.reorder_parts(&sorted)?;
        if pause.is_empty() {
            return Ok(());
        }
        self.views.paused_order = order;
        let first = self.parts.len() - pause.len();
        let mut dropped = self.parts.split_off(first);
        for (k, p) in dropped.drain(..).enumerate() {
            self.deferred.push((p, self.hidden.contains(&(first + k))));
        }
        self.hidden.retain(|i| *i < first);
        if self.selected.is_some_and(|i| i >= first) {
            self.selected = (0..first).rev().find(|i| !self.hidden.contains(i));
        }
        Ok(())
    }
}
// A cutter belongs to a different part. Keep its axis or support plane in
// that part's frame, not the ordinal assigned to a mesh in the world scene.
#[derive(Clone, Serialize, Deserialize)]
enum Cutter {
    Plane {
        normal: Point,
        level: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        witness: Option<Point>,
    },
    Round(RoundSupport),
    Lathe(LatheSupport),
    Patch { witness: Point, normal: Point },
}

impl Cutter {
    fn candidates(part: &Part) -> Result<Vec<(usize, Self)>> {
        let b = part.pick_geometry()?;
        let local = assembly::Pose::default().relative(part.spec.component.pose);
        let mut available = Vec::new();
        for (i, face) in b.try_record()?.faces.iter().enumerate() {
            if let Some(round) = RoundSupport::new(&face.surface, local) {
                available.push((i, Self::Round(round)));
            } else if let Some(lathe) = LatheSupport::new(&face.surface, local) {
                available.push((i, Self::Lathe(lathe)));
            } else if matches!(
                face.surface,
                Surface::Plane { .. } | Surface::PlaneThrough { .. }
            ) && let Some(p) = b.planar_face(i)
            {
                let x = p.x;
                let y = p.y;
                let n = [
                    x.y * y.z - x.z * y.y,
                    x.z * y.x - x.x * y.z,
                    x.x * y.y - x.y * y.x,
                ];
                let normal = minus(local.point(n), local.t);
                let o = p.origin;
                let level = dot(normal, local.point([o.x, o.y, o.z]));
                available.push((
                    i,
                    Self::Plane {
                        normal,
                        level,
                        witness: None,
                    },
                ));
            }
        }
        Ok(available)
    }
    fn matches(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Plane {
                    normal: a,
                    level: z,
                    ..
                },
                Self::Plane {
                    normal: b,
                    level: w,
                    ..
                },
            ) => length(minus(*a, *b)) < 1e-7 && (z - w).abs() < 1e-6,
            (Self::Lathe(a), Self::Lathe(b)) => {
                length(minus(a.origin,b.origin)) < 1e-6 && dot(a.axis,b.axis)>0.99999999
                    && std::mem::discriminant(&a.kind)==std::mem::discriminant(&b.kind)
            }
            (Self::Round(a), Self::Round(b)) => {
                length(minus(a.centre, b.centre)) < 1e-6
                    && match (a.axis, b.axis) {
                        (None, None) => true,
                        (Some(u), Some(v)) => (dot(u, v).abs() - 1.).abs() < 1e-8,
                        _ => false,
                    }
            }
            _ => false,
        }
    }
    // Distinguish trimmed faces on the same support, even after the
    // kernel reorders them. Store a point in the cutter's own coordinates.
    fn bind(src: &Part, index: usize) -> Result<Self> {
        let available = Self::candidates(src)?;
        let mut key = available
            .iter()
            .find(|(i, _)| *i == index)
            .ok_or("Нет подходящей грани")?
            .1
            .clone();
        if let Self::Plane { witness, .. } = &mut key {
            let f = Support::pick(&src.mesh, u32::try_from(index)?)?;
            let [u, v, _, o] = f.frame;
            let [a, b] = f.witness().ok_or("На секущей грани нет внутренней точки")?;
            let q = std::array::from_fn(|j| o[j] + a * u[j] + b * v[j]);
            *witness = Some(
                assembly::Pose::default()
                    .relative(src.spec.component.pose)
                    .point(q),
            );
        }
        let (resolved, key) = key.resolve(src, &available)?;
        if resolved != index {
            return Err("Проверьте выбранный участок поверхности".into());
        }
        Ok(key)
    }
    fn resolve(&self, src: &Part, available: &[(usize, Self)]) -> Result<(usize, Self)> {
        if let Self::Patch{witness,normal}=self{
            let pose=src.spec.component.pose;
            let q=pose.point(*witness);
            let b=src.pick_geometry()?;
            let i=b.face_at(q.into(),1e-6).ok_or("Поверхность изменилась. Выберите её заново")?;
            if b.face_normal_at(i,q.into())?.is_some_and(|n|dot([n.x,n.y,n.z],pose.dir(*normal))>0.999999){
                return Ok((i,self.clone()));
            }
            return Err("Исходный участок поверхности изменился".into());
        }
        let mut found = None;
        let point = match self {
            Self::Plane {
                normal,
                level,
                witness: Some(w),
            } => {
                if !w.iter().all(|v| v.is_finite()) || (dot(*normal, *w) - *level).abs() > 1e-5 {
                    return Err("Контрольная точка вне секущей плоскости".into());
                }
                Some(src.spec.component.pose.point(*w))
            }
            _ => None,
        };
        for (i, key) in available {
            if !self.matches(key) {
                continue;
            }
            if let Some(q) = point
                && src.pick_geometry()?.face_normal_at(*i, q.into())?.is_none()
            {
                continue;
            }
            if found.is_some() {
                return Err("Секущая поверхность неоднозначна. Перевыберите участок".into());
            }
            // Keep the original point across rebuilds. Refresh radii on round cutters.
            found = Some((
                *i,
                if point.is_some() {
                    self.clone()
                } else {
                    key.clone()
                },
            ));
        }
        found.ok_or_else(|| {
            "Потерян выбранный участок секущей поверхности. Перевыберите грань".into()
        })
    }
    fn title(&self) -> String {
        match self {
            Self::Plane {
                normal: [x, y, z],
                level,
                ..
            } => format!("Плоскость ({x:.2}, {y:.2}, {z:.2}), d = {level:.3}"),
            Self::Patch{..} => "Криволинейная поверхность".into(),
            Self::Lathe(r) => match r.kind { LatheKind::Cone(_) => "Конус", LatheKind::Torus(_) => "Тор" }.into(),
            Self::Round(r) => format!(
                "{} R {:.3}",
                if r.axis.is_some() {
                    "Цилиндр"
                } else {
                    "Сфера"
                },
                r.radius
            ),
        }
    }
}

impl Op {
    pub(super) fn set_surface_cutter(&mut self,src:&Part,pose:assembly::Pose,index:usize,q:Point,n:Point)->Result<()> {
        // On sculpted patches and multiple trims of the same analytic support,
        // re-find the picked patch by an interior point and normal in part space.
        let key=Self::surface_key(src,index,q,n)?;
        self.tool=Some(Operand::new(src,pose)?);
        self.chain=None;
        self.args=json!({"plane":"face","surface_key":key,"tool_face":index});
        Ok(())
    }
    fn surface_key(src:&Part,index:usize,q:Point,n:Point)->Result<Cutter>{
        let key=if let Ok(k)=Cutter::bind(src,index){k}else{
            let inv=assembly::Pose::default().relative(src.spec.component.pose);
            let k=Cutter::Patch{witness:inv.point(q),normal:inv.dir(n)};
            if k.resolve(src,&[])?.0!=index{return Err("Укажите внутреннюю точку грани".into());}
            k
        };
        Ok(key)
    }
    pub(super) fn target_patches(&self)->Result<Vec<usize>> {
        let mut ids=self.patches()?.into_iter().map(|(i,_)|i).collect::<Vec<_>>();
        ids.sort_unstable();
        Ok(ids)
    }
    pub(super) fn set_cutter(
        &mut self,
        src: &Part,
        pose: assembly::Pose,
        index: usize,
    ) -> Result<()> {
        let key = Cutter::bind(src, index)?;
        self.tool = Some(Operand::new(src, pose)?);
        self.chain = None;
        self.args = json!({"plane":"face","surface_key":key,"tool_face":index});
        Ok(())
    }
    pub(super) fn sync_cutter(&mut self, src: &Part, pose: assembly::Pose) -> Result<()> {
        let available = Cutter::candidates(src)?;
        let find = |key: &Cutter| key.resolve(src, &available);
        let key: Cutter = serde_json::from_value(self.args["surface_key"].clone())?;
        let (index, current) = find(&key)?;
        if self.args.get("patches").is_some() {
            let mut patches = self.patches()?;
            for patch in &mut patches {
                *patch = find(&patch.1)?;
            }
            self.args["patches"] = json!(patches);
        }
        self.args["tool_face"] = json!(index);
        self.args["surface_key"] = json!(current);
        self.tool = Some(Operand::new(src, pose)?);
        Ok(())
    }
    fn patches(&self) -> Result<Vec<(usize, Cutter)>> {
        let Some(v) = self.args.get("patches") else {
            return Ok(vec![]);
        };
        if self.args["bounded"] != true || !v.as_array().is_some_and(|p| p.len() <= 63) {
            return Err("Для разделения выберите до 64 смежных граней".into());
        }
        let patches: Vec<(usize, Cutter)> = serde_json::from_value(v.clone())?;
        let mut seen = std::collections::BTreeSet::new();
        if let Some(id) = self.args["tool_face"].as_u64() {
            seen.insert(id as usize);
        }
        if patches.iter().any(|(i, _)| !seen.insert(*i)) {
            return Err("Грань уже выбрана".into());
        }
        Ok(patches)
    }
    pub(super) fn toggle_patch(&mut self, src: &Part, id: usize) -> Result<()> {
        self.patch_at(src,id,None)
    }
    pub(super) fn patch_at(&mut self,src:&Part,id:usize,at:Option<Point>)->Result<()> {
        if self.args["bounded"] != true
            || !self
                .tool
                .as_ref()
                .is_some_and(|t| t.id != 0 && t.id == src.spec.model_id)
        {
            return Err("Выберите грань того же инструмента".into());
        }
        let mut patches = self.patches()?;
        if self.args["tool_face"] == id {
            return Err("Это основная грань".into());
        }
        if let Some(i) = patches.iter().position(|(k, _)| *k == id) {
            patches.remove(i);
        } else {
            if patches.len() >= 63 {
                return Err("До 64 секущих граней".into());
            }
            let key=if let Some(q)=at {
                let n=src.pick_geometry()?.face_normal_at(id,q.into())?.ok_or("Не определена нормаль участка")?;
                Self::surface_key(src,id,q,[n.x,n.y,n.z])?
            }else{ Cutter::bind(src,id)? };
            patches.push((id,key));
        }
        if patches.is_empty() {
            if let Some(fields) = self.args.as_object_mut() {
                fields.remove("patches");
            }
        } else {
            self.args["patches"] = json!(patches);
        }
        Ok(())
    }
    fn patch_controls(&mut self, ui: &mut Ui, e: &Editor) -> Result<()> {
        let Some(src) = self
            .tool
            .as_ref()
            .and_then(|t| e.doc.parts.iter().find(|p| p.spec.model_id == t.id))
        else {
            return Ok(());
        };
        let primary = self.args["tool_face"]
            .as_u64()
            .ok_or("Нет основной грани")? as usize;
        let patches = self.patches()?;
        let mut picked = None;
        ui.menu_button(
            format!("Граней в поверхности · {}", patches.len() + 1),
            |ui| {
                if let Ok(choices) = Cutter::candidates(src) {
                    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                        for (id, key) in choices {
                            let label = format!("{} · {}", id + 1, key.title());
                            if id == primary {
                                ui.strong(format!("Основная · {label}"));
                                continue;
                            }
                            if ui
                                .selectable_label(patches.iter().any(|(k, _)| *k == id), label)
                                .clicked()
                            {
                                picked = Some(id);
                            }
                        }
                    });
                }
            },
        );
        if let Some(h) = e.current_hit().filter(|h| {
            e.doc.parts[h.body].spec.model_id == src.spec.model_id && h.id as usize != primary
        }) {
            let verb = if patches.iter().any(|(k, _)| *k == h.id as usize) {
                "Убрать"
            } else {
                "Добавить"
            };
            if ui.button(format!("{verb} грань {}", h.id + 1)).clicked() {
                picked = Some(h.id as usize);
            }
        }
        if let Some(id) = picked {
            self.toggle_patch(src, id)?;
        }
        Ok(())
    }
    fn cutter_controls(&mut self, ui: &mut Ui, e: &Editor, i: usize) -> Result<()> {
        if e.doc.parts.len() < 2 {
            return Ok(());
        }
        let mut chosen = None;
        ui.menu_button("Грань другого тела", |ui| {
            for (j, src) in e.doc.parts.iter().enumerate().filter(|(j, _)| *j != i) {
                ui.menu_button(e.doc.name(j), |ui| {
                    let Ok(choices) = Cutter::candidates(src) else {
                        ui.label("Ошибка чтения граней");
                        return;
                    };
                    if choices.is_empty() {
                        ui.label("Нет плоских, цилиндрических или сферических граней");
                    }
                    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                        for (index, key) in choices {
                            if ui
                                .button(format!("{} · {}", index + 1, key.title()))
                                .clicked()
                            {
                                chosen = Some((j, index));
                                ui.close_menu();
                            }
                        }
                    });
                });
            }
        });
        if let Some(h) = e.current_hit().filter(|h| h.body != i)
            && ui
                .button(format!("Взять грань {} · {}", h.id + 1, e.doc.name(h.body)))
                .clicked()
        {
            chosen = Some((h.body, h.id as usize));
        }
        if let Some((j, face)) = chosen {
            self.set_cutter(&e.doc.parts[j], e.doc.parts[i].spec.component.pose, face)?;
        }
        Ok(())
    }
    fn surface_pieces(&self, body: &solidarcad_step::Body) -> Result<Vec<solidarcad_step::Body>> {
        let (tool, _) = self.snapshot()?;
        let sheet = kernel::Body::from_record(tool.to_record()?.0)?;
        let face = self.args["tool_face"]
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&i| i < sheet.try_record().map_or(0, |r| r.faces.len()))
            .ok_or("Нет секущей грани")?;
        let base = kernel::Body::from_record(body.to_record()?.0)?;
        let extras = self.patches()?;
        let parts = if self.args["bounded"] == true {
            let ids = extras.iter().map(|(i, _)| *i).collect::<Vec<_>>();
            kernel::split_body_by_faces(&base, &sheet, face, &ids).map_err(|error| {
                let reason=error.to_string();
                if reason.contains("do not cut the body through") {
                    "Выбранные грани не пересекают тело насквозь. Выберите смежные грани или отключите «По границам граней без продления».".to_owned()
                } else if reason.contains("connected") || reason.contains("contiguous") {
                    "Секущие грани должны образовывать одну связную поверхность.".to_owned()
                } else {
                    format!("Не удалось разделить тело выбранными гранями. {reason}")
                }
            })?
        } else {
            kernel::split_body(&base, &kernel::SplitTool::Face { body: &sheet, face })?
        };
        let had = base.lumps().map_or(1, |v| v.len());
        let mut sides = Vec::new();
        let mut further = Vec::new();
        for part in parts {
            let lumps = part.lumps().unwrap_or_default();
            if lumps.len() > had {
                let mut it = lumps.into_iter();
                sides.extend(it.next());
                further.extend(it);
            } else {
                sides.push(part);
            }
        }
        sides
            .into_iter()
            .chain(further)
            .map(|b| Ok(solidarcad_step::Body::from_record(b.try_record()?, true)?.0))
            .collect()
    }
    // A derived profile has one graph edge to the original. The original in
    // turn owns the cutter. Cache each derived solid for the file's first pass.
    fn output_operand(&self, before: &Part) -> Result<Operand> {
        let mut src = Operand::new(before, before.spec.component.pose)?;
        if self.args["plane"] == "face" || self.args["plane"] == "chain" {
            let (body, _) =
                solidarcad_step::Body::from_record(&serde_json::from_str(&src.record)?, false)?;
            let (out, _) = self.partition(&body, true)?;
            src.record = Editor::piece_record(&out)?.into();
        }
        Ok(src)
    }
}
impl Document {
    // All indexes are translated together. Call only on a trial document,
    // before solving, to avoid partially changing the edited assembly.
    pub(in crate::editor) fn reorder_parts(&mut self, order: &[usize]) -> Result<()> {
        let n = self.parts.len();
        if order.len() != n || !self.deferred.is_empty() {
            return Err("Проверьте состав сборки".into());
        }
        if order.iter().copied().eq(0..n) {
            return Ok(());
        }
        let mut map = vec![usize::MAX; n];
        for (next, &prev) in order.iter().enumerate() {
            if prev >= n || map[prev] != usize::MAX {
                return Err("Некорректный порядок компонентов".into());
            }
            map[prev] = next;
        }
        self.index_occurrences()?;
        let mut new = Vec::with_capacity(n);
        for &idx in order {
            let p = &self.parts[idx];
            let mut s = p.spec.clone();
            new.push(if s.remap_body_positions(&map)? {
                Rc::new(s.make()?)
            } else {
                p.clone()
            });
        }
        for sketch in self.sketches.iter_mut().chain(&mut self.deferred_sketches) {
            sketch.remap_body_positions(&map)?;
        }
        for hidden in &mut self.hidden {
            *hidden = *map.get(*hidden).ok_or("Потеряно скрытое тело")?;
        }
        self.hidden.sort_unstable();
        self.selected = self.selected.and_then(|i| map.get(i).copied());
        self.parts = new;
        Ok(())
    }
}

#[test]
fn conical_and_toroidal_supports_follow_radius() {
    for (key, field, value, q, want) in [
        ("cone", "radius", 16., [5.1, 6.8, 10.], [6.3, 8.4, 10.]),
        (
            "torus",
            "major",
            18.,
            [10.44, 13.92, 3.2],
            [12.24, 16.32, 3.2],
        ),
    ] {
        let mut spec = Profile {
            base: Some(Op::new(key, None)),
            ..Default::default()
        };
        let part = spec.make().unwrap();
        let geometry = part.pick_geometry().unwrap();
        let (support, n) = geometry
            .try_record()
            .unwrap()
            .faces
            .iter()
            .enumerate()
            .find_map(|(i, f)| {
                let support = LatheSupport::new(&f.surface, Default::default())?;
                let n = geometry.face_normal_at(i, q.into()).ok()??;
                Some((support, [n.x, n.y, n.z]))
            })
            .unwrap_or_else(|| panic!("no {key} face at {q:?}"));
        spec.base.as_mut().unwrap().args[field] = json!(value);
        let rebuilt = spec.make().unwrap();
        let projected = support
            .resolve(rebuilt.pick_geometry().unwrap(), n, q)
            .unwrap();
        assert!(length(minus(projected, want)) < 1e-5, "{key} {projected:?}");
        spec.component.pose.t = [1., 0., 0.];
        assert!(
            support
                .resolve(spec.make().unwrap().pick_geometry().unwrap(), n, q)
                .is_err()
        );
    }
}
