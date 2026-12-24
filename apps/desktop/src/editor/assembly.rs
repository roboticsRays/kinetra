mod supports;
mod mechanism;
mod kinematics;
#[cfg(test)]
thread_local! {
    // A/B tests use the same binary and the same driver, on the benchmark thread only.
    pub(in crate::editor) static BANK_VARIANT: std::cell::Cell<&'static str> = const {std::cell::Cell::new("current")};
}
mod angle;
mod position;
mod shape;
pub(super) use shape::LocalShape;
mod tools;
mod relationships;
pub(super) use mechanism::Mechanism;
mod limits;
mod motion;
mod screw;
mod spherical;
mod planar;
use planar::PlaneMotion;
use spherical::Ball;
use screw::Lead;
use motion::{Motion,Plan};
use limits::{LimitFields, Limits};
mod placed;
use super::*;
type V = [f64; 3];
const BASIS: [V; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn mul(a: V, t: f64) -> V {
    a.map(|x| x * t)
}
fn dot(a: V, b: V) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V) -> V {
    mul(a, 1. / length(a).max(1e-15))
}
fn tangent(a: V) -> V {
    unit(cross(a, BASIS[usize::from(a[0].abs() > 0.8)]))
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Pose {
    r: [V; 3],
    pub t: V,
}
impl Default for Pose {
    fn default() -> Self {
        Self {
            r: BASIS,
            t: [0.; 3],
        }
    }
}
impl Pose {
    pub(super) fn from_frame([a, b, c, t]: extrusion::Frame) -> Self {
        Self { r: [a, b, c], t }
    }
    pub(super) fn frame(self) -> extrusion::Frame {
        [self.r[0], self.r[1], self.r[2], self.t]
    }
    pub(super) fn relative(self, parent: Pose) -> Pose {
        let inv = |v: V| parent.r.map(|a| dot(a, v));
        Pose {
            r: self.r.map(inv),
            t: inv(sub(self.t, parent.t)),
        }
    }
    pub(super) fn compose(self, child: Pose) -> Pose {
        Pose {
            r: child.r.map(|a| self.dir(a)),
            t: self.point(child.t),
        }
    }
    pub(super) fn dir(self, x: V) -> V {
        (0..3).fold([0.; 3], |a, i| add(a, mul(self.r[i], x[i])))
    }
    pub(super) fn point(self, x: V) -> V {
        add(self.dir(x), self.t)
    }
    pub(in crate::editor) fn rotate(&mut self, axis: V, angle: f64, center: V) {
        let (s, c) = angle.sin_cos();
        let f = |x: V| {
            add(
                add(mul(x, c), mul(cross(axis, x), s)),
                mul(axis, dot(axis, x) * (1. - c)),
            )
        };
        self.r = self.r.map(f);
        self.t = add(center, f(sub(self.t, center)));
    }
    pub(in crate::editor) fn validate(self) -> Result<()> {
        let [x, y, z] = self.r;
        if self.r.iter().flatten().chain(&self.t).any(|x| !x.is_finite())
            || length(sub(cross(x, y), z)) > 1e-7
            || self.r.iter().any(|&v| (length(v) - 1.).abs() > 1e-7)
            || dot(x, y).abs() > 1e-7
            || self.t.iter().any(|v| v.abs() > 1e6)
        {
            return Err("Неверное размещение".into());
        }
        Ok(())
    }
    pub fn apply(self, body: &solidarcad_step::Body) -> Result<()> {
        self.validate()?;
        let [x, y, z] = self.r;
        let row = |v: V| [v[0], v[1], v[2], 0.];
        let [a, b, c] = self.t;
        body.transform(&[row(x), row(y), row(z), [a, b, c, 1.]])?;
        Ok(())
    }
    pub fn reflected(&mut self, k: usize, o: f64) {
        let mut origin = [0.; 3];
        origin[k] = 2. * o;
        let mut t = self.point(origin);
        t[k] = 2. * o - t[k];
        for axis in &mut self.r {
            axis[k] *= -1.
        }
        self.r[k] = mul(self.r[k], -1.);
        self.t = t;
    }
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
enum Joint {
    #[default]
    Contact,
    Offset,
    Parallel,
    Square,
    Axis,
    Revolute,
    Prismatic,
    Cylindrical,
    Screw,
    Spherical,
    Planar,
    Tangency,
    Angle,
    Center,
    Rigid,
    Parent,
}
use Joint::*;
impl Joint {
    fn label(self) -> &'static str {
        match self {
            Contact => "Совпадение",
            Offset => "Расстояние",
            Parallel => "Параллельность",
            Square => "Перпендикулярность",
            Axis => "Соосность",
            Revolute => "Вращательная пара",
            Prismatic => "Поступательная пара",
            Cylindrical => "Цилиндрическая пара",
            Screw => "Винтовая пара",
            Spherical => "Сферическая пара",
            Planar => "Плоская пара",
            Tangency => "Касание",
            Angle => "Угол",
            Center => "По центрам",
            Rigid => "Жёсткая связь",
            Parent => "Родительский компонент",
        }
    }
    fn is_pair(self) -> bool {
        matches!(self, Revolute | Prismatic | Cylindrical | Screw | Spherical | Planar)
    }
    fn unit(self) -> Option<&'static str> {
        match self {
            Angle | Revolute | Spherical => Some("°"),
            Offset | Prismatic | Cylindrical | Screw | Planar => Some(" мм"),
            _ => None,
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Mate {
    #[serde(default, skip_serializing_if="placed::JointInfo::empty")]
    pub(in crate::editor) info: placed::JointInfo,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Pose>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    supports: Option<Box<[supports::SupportKey; 2]>>,
    #[serde(default)]
    relative: Pose,
    pub target: usize,
    a: u32,
    b: u32,
    kind: Joint,
    value: f64,
    flip: bool,
}
#[derive(Clone, Copy)]
struct Ref {
    p: V,
    n: V,
}
impl Mate {
    pub(in crate::editor) fn rigid_target(&self) -> Option<usize> {
        (!self.disabled && matches!(self.kind, Rigid | Parent)).then_some(self.target)
    }
}
impl Part {
    pub(in crate::editor) fn shaft_face(&self, face: u32) -> Result<(V,V)> {
        let axis = self.reference(face,true)?;
        Ok((axis.p,axis.n))
    }
    pub(super) fn local(&self) -> &Mesh {
        self.local.as_deref().unwrap_or(&self.mesh)
    }
    // Editing a mate changes component metadata first. The solver will place
    // this body and all its followers in dependency order. A pull, join or
    // linked sketch can still change its shape; that path must run make().
    fn with_joint_spec(&self, mut spec: Profile) -> Result<Self> {
        let next = std::mem::replace(&mut spec.component, self.spec.component.clone());
        let same_shape = spec == self.spec;
        spec.component = next;
        if !same_shape {
            return spec.make();
        }
        self.with_local_geometry(spec)
    }
    // A clean instance reuses its seed's exact solid and tessellation.
    pub(super) fn with_local_geometry(&self, spec: Profile) -> Result<Self> {
        let pose = spec.component.pose;
        pose.validate()?;
        let unchanged = pose == self.spec.component.pose;
        let same_id = spec.model_id == self.spec.model_id;
        let mut part = Self {
            spec,
            local_box: self.local_box,
            local_shape: Rc::clone(&self.local_shape),
            mesh_box: Default::default(),
            finish_cache: if same_id { self.finish_cache.clone() } else { Default::default() },
            local_body: Rc::clone(&self.local_body),
            array_record: self.array_record.clone(),
            local: self.local.clone(),
            mesh: if unchanged { &self.mesh } else { self.local() }.clone(),
            world_box: Default::default(),
            world_body: Default::default(),
            pick_body: Default::default(),
            step: Default::default(),
            volume: self.volume,
        };
        if unchanged {
            part.mesh_box = self.mesh_box.clone();
            part.world_body = self.world_body.clone();
            part.world_box = self.world_box.clone();
            part.step = self.step.clone();
            return Ok(part);
        }
        // Never accumulate frame-to-frame error. Transform the original
        // samples and normals, preserving all face and edge identifiers.
        if self.local.is_none() {
            part.local = Some(Rc::new(self.mesh.clone()));
        }
        for v in part.mesh.positions.iter_mut().chain(part.mesh.edges.iter_mut().flatten()) {
            *v = pose.point([v.x, v.y, v.z]).into();
        }
        if pose.r != BASIS {
            for n in &mut part.mesh.normals {
                *n = pose.dir([n.x, n.y, n.z]).into();
            }
        }
        Ok(part)
    }
    fn cylinder_radius(&self, id: u32) -> Result<f64> {
        let body = self.pick_geometry()?;
        let record = body.try_record()?;
        if let Some(solidcraft_engine::kernel::api::record::brep::Surface::Cylinder {
            radius,
            ..
        }) = record.faces.get(id as usize).map(|f| &f.surface)
        {
            Ok(*radius)
        } else {
            Err("Для касания нужна боковая грань цилиндра на подвижном теле".into())
        }
    }
    fn reference(&self, id: u32, axis: bool) -> Result<Ref> {
        let m = self.local();
        if !axis {
            let [_, _, n, p] = Support::pick(m, id)?.frame;
            return Ok(Ref { p, n });
        }
        let points: Vec<V> = m
            .triangles
            .iter()
            .zip(&m.tri_face)
            .filter(|(_, f)| **f == id)
            .flat_map(|(t, _)| {
                t.iter().map(|&i| {
                    let v = m.positions[i as usize];
                    [v.x, v.y, v.z]
                })
            })
            .collect();
        if points.len() < 9 {
            return Err("Выберите боковую поверхность цилиндра".into());
        }
        for line in &m.edges {
            let k = line.len();
            if k < 5 {
                continue;
            }
            let pt = |i: usize| {
                let v = line[i];
                [v.x, v.y, v.z]
            };
            let x = pt(0);
            let u = sub(pt(k / 3), x);
            let v = sub(pt(2 * k / 3), x);
            let w = cross(u, v);
            if length(w) < 1e-9 {
                continue;
            }
            let n = unit(w);
            let p = add(
                x,
                mul(
                    add(mul(cross(v, w), dot(u, u)), mul(cross(w, u), dot(v, v))),
                    0.5 / dot(w, w),
                ),
            );
            let radius = length(sub(x, p));
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            if points.iter().all(|&q| {
                let d = sub(q, p);
                let h = dot(d, n);
                lo = lo.min(h);
                hi = hi.max(h);
                (length(cross(d, n)) - radius).abs() < 1e-5
            }) && hi - lo > 1e-6
            {
                return Ok(Ref {
                    p: add(p, mul(n, (lo + hi) * 0.5)),
                    n,
                });
            }
        }
        Err("Не найдена цилиндрическая грань с круговой кромкой".into())
    }
}
impl Ref {
    fn world(self, q: Pose) -> Self {
        Self {
            p: q.point(self.p),
            n: q.dir(self.n),
        }
    }
}
impl Mate {
    pub(in crate::editor) fn definition(&self) -> serde_json::Value {
        let mut args = serde_json::json!({"Вид":self.kind.label()});
        if let Some(axis)=&self.info.mount {
            args["Точка"]=serde_json::json!(axis.point);
            args["Ось"]=serde_json::json!(axis.normal);
        } else if !matches!(self.kind, Rigid | Parent) {
            args["Грани"] = serde_json::json!([self.a + 1, self.b + 1]);
            args["Обратить"] = serde_json::json!(self.flip);
        }
        if let Some(lead) = self.info.screw {
            args["Шаг резьбы"] = serde_json::json!(lead.pitch);
            args["Направление резьбы"] = serde_json::json!(lead.hand());
        }
        if let Some(plane) = self.info.plane {
            args["Ось U"] = serde_json::json!(plane.u);
            let ranges = self.ranges();
            for (j, value) in self.coordinates().into_iter().enumerate() {
                let key = planar::LABELS[j];
                args[key] = serde_json::json!(value);
                let name = ["хода U", "хода V", "угла"][j];
                for (prefix, bound) in [("Минимум", ranges[j].min), ("Максимум", ranges[j].max)] {
                    if let Some(v) = bound {
                        args[format!("{prefix} {name}")] = serde_json::json!(v);
                    }
                }
            }
        } else if let Some(ball) = self.info.ball {
            args["Оси XYZ"] = serde_json::json!(ball.axes);
            let ranges = self.ranges();
            for (j, value) in self.coordinates().into_iter().enumerate() {
                let name = spherical::NAMES[j];
                args[format!("Угол {name}")] = serde_json::json!(value);
                for (label,bound) in [("Минимум",ranges[j].min),("Максимум",ranges[j].max)] {
                    if let Some(x) = bound {
                        args[format!("{label} {name}")] = serde_json::json!(x);
                    }
                }
            }
        } else if let Some(turn) = self.info.rotation {
            args["Ход"] = serde_json::json!(self.value);
            args["Угол поворота"] = serde_json::json!(turn.angle);
            for (name, value) in [
                ("Минимум хода", self.info.limits.min), ("Максимум хода", self.info.limits.max),
                ("Минимум угла", turn.limits.min), ("Максимум угла", turn.limits.max),
            ] {
                if let Some(x) = value {
                    args[name] = serde_json::json!(x);
                }
            }
        } else if let Some(unit) = self.kind.unit() {
            args["Значение"] = serde_json::json!(self.value);
            if self.kind.is_pair() {
                args["Единица"] = serde_json::json!(unit.trim());
                if let Some(min) = self.info.limits.min {
                    args["Минимум"] = serde_json::json!(min);
                }
                if let Some(max) = self.info.limits.max {
                    args["Максимум"] = serde_json::json!(max);
                }
            }
        }
        args
    }
    pub(in crate::editor) fn is_planar(&self) -> bool {
        self.kind == Planar
    }
    pub(in crate::editor) fn is_spherical(&self) -> bool {
        self.kind == Spherical
    }
    pub(in crate::editor) fn is_screw(&self) -> bool {
        self.kind == Screw
    }
    pub(in crate::editor) fn is_cylindrical(&self) -> bool {
        self.kind == Cylindrical
    }
    pub(in crate::editor) fn is_pair(&self) -> bool {
        self.kind.is_pair()
    }
    pub(super) fn anchored_faces(&self) -> bool {
        self.supports.is_some()
    }
    // Work in the support component's coordinates. The stored relative pose
    // is the zero of the drive, independent of previous solver iterations.
    fn pair_pose(&self, local: Ref, target: Ref) -> Pose {
        let mut pose = self.relative;
        let a = local.world(pose);
        let cylindrical = self.axis_support(0) || self.axis_support(1);
        let n = if cylindrical && dot(a.n, target.n) >= 0. {
            target.n
        } else {
            mul(target.n, -1.)
        };
        Self::align(&mut pose, a, n);
        let mut shift = sub(target.p, a.p);
        if cylindrical {
            // A shaft and a bore may have different lengths. Keep the
            // original insertion depth when making their axes coincident.
            shift = sub(shift, mul(n, dot(n, shift)));
        }
        pose.t = add(pose.t, shift);
        let q = if self.flip { -self.value } else { self.value };
        match self.kind {
            Revolute => pose.rotate(target.n, q.to_radians(), target.p),
            Prismatic => pose.t = add(pose.t, mul(target.n, q)),
            _ => unreachable!(),
        }
        pose
    }
    fn align(pose: &mut Pose, a: Ref, n: V) -> f64 {
        let k = cross(a.n, n);
        let theta = length(k).atan2(dot(a.n, n));
        if theta > 1e-11 {
            pose.rotate(
                if length(k) < 1e-11 {
                    tangent(a.n)
                } else {
                    unit(k)
                },
                theta,
                a.p,
            )
        }
        theta
    }
    fn project(&self, pose: &mut Pose, local: Ref, target: Ref) -> f64 {
        let a = local.world(*pose);
        let mut n = target.n;
        if self.kind == Tangency && self.axis_support(1) {
            let delta = sub(a.p, target.p);
            if self.axis_support(0) {
                if dot(a.n,n)<0. { n=mul(n,-1.); }
                let angle=Self::align(pose,a,n);
                let r=sub(delta,mul(n,dot(delta,n)));
                let u=if length(r)<1e-10 { tangent(n) }else{ unit(r) };
                let shift=sub(mul(u,self.value),r);
                pose.t=add(pose.t,shift);
                return angle.max(length(shift));
            }
            let radial=sub(a.n,mul(n,dot(n,a.n)));
            let normal=if length(radial)<1e-10 {tangent(n)}else{unit(radial)};
            let angle=Self::align(pose,a,normal);
            let dist=if self.flip {self.value}else{-self.value};
            let shift=dist-dot(delta,normal);
            pose.t=add(pose.t,mul(normal,shift));
            return angle.max(shift.abs());
        }
        if self.kind == Axis {
            if dot(a.n, n) < 0. {
                n = mul(n, -1.)
            }
        } else if self.flip ^ matches!(self.kind, Contact | Offset | Center) {
            n = mul(n, -1.)
        }
        if matches!(self.kind, Square | Angle | Tangency) {
            let t = if matches!(self.kind, Square | Tangency) {
                90.
            } else {
                self.value
            }
            .to_radians();
            let v = sub(a.n, mul(n, dot(n, a.n)));
            let v = if length(v) < 1e-10 {
                tangent(n)
            } else {
                unit(v)
            };
            n = add(mul(n, t.cos()), mul(v, t.sin()));
        }
        let theta = Self::align(pose, a, n);
        let delta = sub(target.p, a.p);
        let shift = match self.kind {
            Axis => sub(delta, mul(n, dot(n, delta))),
            Tangency => mul(
                target.n,
                dot(target.n, delta) + if self.flip { -self.value } else { self.value },
            ),
            Center if self.info.midplanes.is_some() => mul(target.n, dot(target.n,delta)),
            Center => delta,
            Contact | Offset => mul(
                target.n,
                dot(target.n, delta) + if self.kind == Offset { self.value } else { 0. },
            ),
            _ => [0.; 3],
        };
        pose.t = add(pose.t, shift);
        theta.max(length(shift))
    }
}
impl Profile {
    pub(in crate::editor) fn parent_row(&self) -> Option<usize> {
        self.component
            .mates
            .iter()
            .find(|m| m.kind == Parent)
            .map(|m| m.target)
    }
}
impl Document {
    pub(in crate::editor) fn nest(
        &mut self,
        rows: &[usize],
        parent: Option<usize>,
    ) -> Result<bool> {
        if rows.is_empty() {
            return Err("Выберите переносимые тела".into());
        }
        if parent.is_some_and(|j| j >= self.parts.len() || rows.contains(&j)) {
            return Err("Нельзя поместить тело в себя".into());
        }
        let mut changed = false;
        for &i in rows {
            let mut s = self.parts.get(i).ok_or("Тело потеряно")?.spec.clone();
            if s.parent_row() == parent {
                continue;
            }
            let c = &mut s.component;
            c.mates.retain(|m| m.kind != Parent);
            if let Some(j) = parent {
                if c.fixed || !c.mates.is_empty() || c.source.is_some() {
                    return Err("Сначала освободите перемещаемое тело от фиксации, сопряжений и внешних связей".into());
                }
                if self.parts[j].spec.component.source.is_some() {
                    return Err("Нельзя менять состав внешнего компонента".into());
                }
                let relative = c.pose.relative(self.parts[j].spec.component.pose);
                c.mates.push(Mate {
                    disabled: false,
                    before: Some(c.pose),
                    info: Default::default(),
                    supports: None,
                    target: j,
                    relative,
                    kind: Parent,
                    a: 0,
                    b: 0,
                    value: 0.,
                    flip: false,
                });
            }
            self.parts[i] = Rc::new(s.make()?);
            changed = true;
        }
        Ok(changed)
    }
}
#[derive(Clone, Copy)]
enum Rebuild {
    Changed,
    Edited(u64),
    All,
}
impl Rebuild {
    fn includes(self, body: u64) -> bool {
        match self {
            Self::Changed => false,
            Self::Edited(id) => id == body,
            Self::All => true,
        }
    }
}

impl Document {
    pub(super) fn solve(&mut self) -> Result<()> {
        self.solve_with_outputs(None)
    }
    // Only explicit edits may change the output set. File loading, undo
    // snapshots and rollback always require the saved counts to agree.
    pub(super) fn solve_edited_inputs(&mut self) -> Result<()> {
        self.solve_with_outputs(Some(self.next_id()))
    }
    pub(in crate::editor) fn solve_with_outputs(&mut self, floor: Option<u64>) -> Result<()> {
        self.solve_trial(floor, None)
    }
    // Joint creation, previews and movement start from a solved assembly.
    // Refresh dependencies as usual, but don't replay an identical, already
    // validated sketch journal on each pointer event or animation frame.
    fn solve_pose(&mut self, start: &Document) -> Result<()> {
        self.solve_trial(None, Some((start, start, &[])))
    }
    fn solve_trial(&mut self, floor: Option<u64>, motion: Option<kinematics::MotionStep<'_>>) -> Result<()> {
        self.solve_rebuild(floor, motion, Rebuild::Changed)
    }

    // Stage definitions only. Building them in tree order would combine new
    // dimensions with the previous cutter, seed or projected sketch. Only the
    // dependency walk is allowed to consume geometry from the staged document.
    pub(in crate::editor) fn rebuild_profiles(
        &mut self,
        resize: bool,
        mut edit: impl FnMut(&mut Profile) -> Result<()>,
    ) -> Result<()> {
        let mut trial = self.clone();
        let floor = resize.then(|| trial.next_id());
        for part in &mut trial.parts {
            let mut profile = part.spec.clone();
            edit(&mut profile)?;
            *part = Rc::new(part.with_local_geometry(profile)?);
        }
        // Rolled-back rows aren't providers in the live graph. Keep their
        // saved inputs usable until their history marker is advanced.
        if !trial.deferred.is_empty() {
            let sources = Document { sketches: trial.stored_sketches(), ..Default::default() };
            for (part, _) in &mut trial.deferred {
                let mut profile = part.spec.clone();
                edit(&mut profile)?;
                profile.sync_sketch_inputs(Some(&sources))?;
                *part = Rc::new(profile.make()?);
            }
        }
        trial.solve_rebuild(floor, None, Rebuild::All)?;
        *self = trial;
        Ok(())
    }

    // Inline sketch edits need a rebuild even if there are no external links.
    // The old solid remains private to this trial until its inputs are ready.
    pub(super) fn edit_profile(&mut self, row: usize, profile: Profile) -> Result<()> {
        let mut trial = self.clone();
        let id = profile.model_id;
        let part = trial.parts.get_mut(row).ok_or("Тело не найдено")?;
        *part = Rc::new(part.with_local_geometry(profile)?);
        trial.solve_rebuild(Some(trial.next_id()), None, Rebuild::Edited(id))?;
        *self = trial;
        Ok(())
    }

    fn solve_rebuild(&mut self, floor: Option<u64>, motion: Option<kinematics::MotionStep<'_>>, force: Rebuild) -> Result<()> {
        let validated = motion.map_or(&[][..], |(start, _, _)| start.sketches.as_slice());
        self.check_configurations()?;
        let mut trial = self.clone();
        trial.check_build_endpoints()?;
        trial.reconcile_outputs()?;
        trial.solve_graph(floor, validated, motion, force).map_err(|e| binding::capture(e,&trial))?;
        trial.rebuild_datums()?;
        // A datum can depend on an upstream body, while a downstream
        // extrusion can itself provide another datum. Resolve on the copy
        // only, and refuse a non-converging dependency before committing.
        let axes = trial.pattern_axis_count();
        let limit = trial.views.supports.len() + axes;
        for pass in 0..=limit {
            let moved = trial.sync_plane_sketches()?;
            if !moved && (axes == 0 || !trial.pattern_axes_dirty()?) {
                break;
            }
            if pass == limit {
                return Err("Цикл зависимостей вспомогательной геометрии, эскиза или массива".into());
            }
            trial.solve_graph(floor, validated, None, Rebuild::Changed).map_err(|e| binding::capture(e,&trial))?;
            trial.rebuild_datums()?;
        }
        trial.sync_empty_patterns()?;
        trial.sync_join_visibility();
        if motion.is_none() { trial.refresh_dimensions(Some(self)); }
        *self = trial;
        Ok(())
    }
    fn rebuild_node(&mut self, i: usize, mut spec: Profile, floor: Option<u64>) -> Result<bool> {
        let (row, changed) = if let Some(min) = floor {
            self.resize_splits(i, &mut spec, min)?
        } else {
            (i, false)
        };
        self.parts[row] = Rc::new(self.make_instance_or_part(spec)?);
        Ok(changed)
    }
    fn solve_graph(&mut self, floor: Option<u64>, validated: &[Profile], motion: Option<kinematics::MotionStep<'_>>, force: Rebuild) -> Result<()> {
        // A changed output set invalidates the indices in both ready lists.
        // Restart only after committing the updated producer on the trial.
        for pass in 0..=100 {
            let solved = self.solve_kinematics(if pass == 0 { motion } else { None })?;
            if !self.graph_pass(floor, validated, &solved, force)? {
                return Ok(());
            }
        }
        Err("Не удалось стабилизировать состав связанных частей".into())
    }
    fn graph_pass(&mut self, floor: Option<u64>, validated: &[Profile], solved: &[bool], force: Rebuild) -> Result<bool> {
        let mut done = vec![false; self.parts.len()];
        let mut free = vec![false; self.sketches.len()];
        for _ in 0..self.parts.len() + self.sketches.len() {
            let mut advanced = false;
            for i in 0..free.len() {
                if free[i] || !self.sketches[i].dependencies_ready(self, &done, &free)? {
                    continue;
                }
                let mut spec = self.sketches[i].clone();
                // Compare after refreshing projections and source links. A
                // moved support plane also invalidates this equality on pass 2.
                spec.update_links(self)
                    .and_then(|_| {
                        if validated.get(i) == Some(&spec) {
                            Ok(())
                        } else {
                            spec.validate_sketch()
                        }
                    })
                    .map_err(|e| {
                        if e.is::<binding::Failure>() {binding::locate(e,[spec.model_id,0])}
                        else {format!("Эскиз #{} · {e}",spec.model_id).into()}
                    })?;
                self.sketches[i] = spec;
                free[i] = true;
                advanced = true;
            }
            for i in 0..self.parts.len() {
                if done[i] {
                    continue;
                }
                let c = &self.parts[i].spec.component;
                if c.mates.iter().filter(|m| m.kind == Parent).count() > 1
                    || c.mates.len() > 32
                    || c.mates
                        .iter()
                        .any(|m| m.target >= done.len() || m.target == i)
                {
                    return Err("Некорректная ссылка сопряжения".into());
                }
                let context = |e: Box<dyn std::error::Error>| format!("Тело {} · #{} · {e}", i + 1, self.parts[i].spec.model_id);
                if !c
                    .mates
                    .iter()
                    .all(|m| (m.disabled && m.kind != Parent) || done[m.target]
                        || (solved.get(i) == Some(&true) && m.kinematic_edge()))
                    || !self.parts[i].spec.dependencies_ready(self, &done, &free).map_err(context)?
                {
                    continue;
                }
                let mut spec = self.parts[i].spec.clone();
                if let Some(id) = spec.shared {
                    spec.inherit(
                        self.sketches
                            .iter()
                            .find(|p| p.model_id == id)
                            .ok_or("Связанный эскиз не найден")?,
                    ).map_err(context)?;
                }
                spec.sync_pulls(self).map_err(|e| binding::context(e, i, spec.model_id))?;
                let updated = spec.update_links(self).map_err(|e|binding::context(e,i,spec.model_id))?;
                if force.includes(spec.model_id) || updated || spec != self.parts[i].spec {
                    let id = spec.model_id;
                    if self.rebuild_node(i, spec, floor)
                        .map_err(|e| binding::context(e,i,id))?
                    {
                        return Ok(true);
                    }
                }
                let c = &self.parts[i].spec.component;
                let mut pose = if let Some(shaft) = self.views.modules.drive_pose(self.parts[i].spec.model_id) {
                    if self.grounded(i) || c.mates.iter().any(|m| !m.disabled) {
                        return Err(format!("{} уже на валу. Сначала снимите деталь с вала в панели «Электроника».", self.name(i)).into());
                    }
                    shaft
                } else { c.pose };
                let mut mates = c.mates.clone();
                for m in &mut mates {
                    m.check_limits()?;
                }
                let refs = mates
                    .iter_mut()
                    .enumerate()
                    .filter(|(_,m)| !m.disabled)
                    .map(|(index,m)| {
                        let target = &self.parts[m.target];
                        m.refresh_faces(&self.parts[i], target).map_err(|e| {
                            if e.is::<binding::Failure>() {binding::mate(e,self.parts[i].spec.model_id,index)}
                            else {format!("{} и {} · {e}", self.name(i), self.name(m.target)).into()}
                        })?;
                        if m.info.mount.is_some() || matches!(m.kind, Rigid | Parent) {
                            let q = Ref {
                                p: [0.; 3],
                                n: BASIS[0],
                            };
                            return Ok((q, q));
                        }
                        let mut a = self.parts[i].reference(m.a, m.axis_support(0))?;
                        let mut b = target.reference(m.b, m.axis_support(1))?;
                        if let Some(mid)=&m.info.midplanes {
                            mid.resolve(&self.parts[i],target,&mut a,&mut b)?;
                        }
                        if m.kind.is_pair() {
                            return Ok((a, m.orient_axis(b)));
                        }
                        Ok((a, b.world(target.spec.component.pose)))
                    })
                    .collect::<Result<Vec<_>>>()?;
                let mut ok = false;
                for _ in 0..128 {
                    let mut residual = 0f64;
                    for (m, &(a, b)) in mates.iter().filter(|m| !m.disabled).zip(&refs) {
                        if matches!(m.kind, Rigid | Parent) || m.kind.is_pair() {
                            let relative = if let Some(axis) = &m.info.mount {
                                axis.apply(m)
                            } else if m.kind.is_pair() {
                                m.pair_pose(a, b)
                            } else {
                                m.relative
                            };
                            let new = self.parts[m.target].spec.component.pose.compose(relative);
                            residual = residual.max(length(sub(pose.t, new.t)));
                            for k in 0..3 {
                                residual = residual.max(length(sub(pose.r[k], new.r[k])))
                            }
                            pose = new;
                            continue;
                        }
                        residual = residual.max(m.project(&mut pose, a, b))
                    }
                    if residual < 1e-7 {
                        ok = true;
                        break;
                    }
                    if self.grounded(i) {
                        return Err(format!("{} зафиксировано", self.name(i)).into());
                    }
                }
                if !ok {
                    return Err(format!("Конфликт сопряжений у {}", self.name(i)).into());
                }
                if c.mates != mates
                    || length(sub(c.pose.t, pose.t)) > 1e-8
                    || (0..3).any(|j| length(sub(c.pose.r[j], pose.r[j])) > 1e-9)
                {
                    let mut spec = self.parts[i].spec.clone();
                    spec.component.pose = pose;
                    spec.component.mates = mates;
                    spec.sync_pulls(self)?;
                    if floor.is_none() {
                        self.parts[i] = Rc::new(self.parts[i].with_joint_spec(spec)?);
                    } else if self.rebuild_node(i, spec, floor)? {
                        return Ok(true);
                    }
                }
                done[i] = true;
                advanced = true;
            }
            if done.iter().chain(&free).all(|v| *v) {
                return Ok(false);
            }
            if !advanced {
                let ids = done
                    .iter()
                    .zip(&self.parts)
                    .filter(|(ok, _)| !**ok)
                    .map(|(_, p)| format!("тело #{}", p.spec.model_id))
                    .chain(
                        free.iter()
                            .zip(&self.sketches)
                            .filter(|(ok, _)| !**ok)
                            .map(|(_, p)| format!("эскиз #{}", p.model_id)),
                    )
                    .collect::<Vec<_>>();
                return Err(format!("Цикл зависимостей · {}", ids.join(", ")).into());
            }
        }
        Ok(false)
    }
    pub(in crate::editor) fn collisions(
        &self,
    ) -> Vec<(usize, usize, std::result::Result<f64, String>)> {
        let mut hits = vec![];
        let finished = self.finished_parts()
            .map(|(i, part)| (i, part, part.contact_box()))
            .collect::<Vec<_>>();
        for (k, &(i, a, bounds)) in finished.iter().enumerate() {
            for &(j, b, other) in &finished[k + 1..] {
                if Part::definitely_apart(bounds, other) {
                    continue;
                }
                let v = a.body().and_then(|left| solidarcad_step::overlap(left, b.body()?))
                    .map_err(|e| e.to_string());
                if !matches!(v,Ok(x) if x<=1e-7) {
                    hits.push((i, j, v))
                }
            }
        }
        hits
    }
}
#[derive(Default)]
pub(super) struct Assembly {
    tools: Option<tools::Tools>,
    relationship: Option<relationships::Relationship>,
    pub(in crate::editor) placement: placed::Interaction,
    motion: Motion,
    pub(in crate::editor) drive: Option<motion::Drive>,
    pub(in crate::editor) joint_angle: Option<angle::AngleInput>,
    pub(super) preview: Option<Box<Document>>,
    pub(super) preview_texture: Option<(Camera, [usize; 2], gpu::SceneTexture)>,
    movable: bool,
    import: String,
    editing: Option<(usize, usize)>,
    pub open: bool,
    pub picking: Option<usize>,
    pub faces: [Option<(usize, u32)>; 2],
    kind: Joint,
    flip: bool,
    pub report: Option<Vec<(usize, usize, std::result::Result<f64, String>)>>,
    axis: usize,
    angle: f64,
}
impl Editor {
    fn update_part(&mut self, i: usize, s: Profile) -> Result<()> {
        let mut doc = self.doc.clone();
        doc.parts[i] = Rc::new(s.make()?);
        doc.selected = Some(i);
        doc.solve()?;
        self.change(doc);
        Ok(())
    }
    pub(super) fn mate_window(&mut self, ctx: &Context) {
        if self.assembly.relationship.is_none() && self.assembly.joint_angle.is_none() {
            self.assembly.preview = None;
            self.assembly.preview_texture = None;
        }
        self.assembly_tools_panel(ctx);
        self.relationship_panel(ctx);
        self.drive_panel(ctx);
        self.angle_panel(ctx);
        self.placement_panel(ctx);
        if !self.assembly.open || self.draft.is_some() {
            return;
        }
        let mut open = true;
        let mut open_after=true;
        Window::new("Сборка · сопряжения")
            .default_pos(pos2((ctx.screen_rect().right()-426.).max(8.), (ctx.screen_rect().height() - 800.).clamp(8., 188.)))
            .movable(self.assembly.movable)
            .default_width(382.)
            .default_height((ctx.screen_rect().height() - 120.).clamp(330., 650.))
            .open(&mut open)
            .vscroll(true)
            .show(ctx, |ui| {
                motion::setup(ui);
                ui.checkbox(&mut self.assembly.movable,"Перемещать окно");
                ui.collapsing("Вставить узел или деталь", |ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.assembly.import).hint_text("Файл .sldrcad"),
                    );
                    if ui.button("Вставить компоненты").clicked() {
                        self.message = match self.insert_components() {
                            Ok(()) => "Компоненты добавлены".into(),
                            Err(e) => e.to_string(),
                        };
                    }
                });
                heading(ui, "СОПРЯЖЕНИЕ ГРАНЕЙ");
                for k in 0..2 {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(
                                self.assembly.picking == Some(k),
                                ["1. Опора", "2. Подвижная"][k],
                            )
                            .clicked()
                        {
                            self.assembly.movable = false;
                            self.assembly.picking = Some(k);
                            self.solo = false;
                            self.texture = None;
                        }
                        if let Some((i, id)) = self.assembly.faces[k] {
                            ui.label(format!("{} · грань {}", self.doc.name(i), id + 1));
                        } else {
                            ui.label("Выберите в сцене");
                        }
                    });
                }
                let previous = self.assembly.kind;
                ui.horizontal(|ui|{
                    ui.add_sized([105.,26.],eframe::egui::Label::new("Тип движения"));
                    ComboBox::from_id_salt("face_motion_kind").width(245.).selected_text(previous.label()).show_ui(ui,|ui|{
                        for mode in [Revolute, Prismatic, Contact, Offset, Axis, Tangency, Parallel, Square, Angle, Center, Rigid] {
                            ui.selectable_value(&mut self.assembly.kind,mode,mode.label());
                        }
                    });
                });
                let kind = self.assembly.kind;
                if previous != kind {
                    self.assembly.motion = Motion::default();
                    self.assembly.flip = false;
                    self.assembly.picking = if kind.is_pair() {
                        self.assembly.faces.iter().position(Option::is_none)
                    } else { None };
                }
                if kind.is_pair() {
                    ui.small(if kind == Revolute {
                        "Поворот вокруг общей оси без осевого смещения."
                    } else {
                        "Ход вдоль общей оси без поворота."
                    });
                    ui.small("Ось задаётся цилиндром или нормалью через центр плоского торца.");
                    ui.checkbox(&mut self.assembly.flip, "Обратить направление");
                } else if kind == Rigid {
                    ui.small("Сохранить текущее взаимное положение тел.");
                } else if kind == Tangency {
                    ui.small("Сначала выберите опорную плоскость, затем цилиндрическую грань подвижного тела.");
                    ui.checkbox(&mut self.assembly.flip, "Обратить сторону касания");
                } else if kind == Axis {
                    ui.small("Укажите две боковые цилиндрические поверхности.");
                } else {
                    ui.checkbox(&mut self.assembly.flip, "Обратить направление");
                }
                let faces=self.assembly.faces;
                let ready=matches!(faces,[Some((t,_)),Some((i,_))] if i!=t);
                let mut preview=None;
                let mut value=0.;
                let mut limits=Some(Limits::default());
                if kind.unit().is_some(){
                    let original=self.assembly.editing.and_then(|(i,k)|self.doc.parts.get(i)?.spec.component.mates.get(k)).filter(|m|m.kind==kind);
                    let axis=faces[0].and_then(|(i,id)|{
                        let p=self.doc.parts.get(i)?;
                        let r=p.reference(id,true).or_else(|_|p.reference(id,false)).ok()?;
                        Some(r.world(p.spec.component.pose).n)
                    });
                    let input=&mut self.assembly.motion;
                    let plan=input.show(ui,kind,original,axis,false,ready);
                    limits=plan.map(|p|p.limits[0]);
                    if let Some(plan)=plan{
                        value=plan.values[0];
                        preview=input.sample(kind,original.map_or([0.;3],Mate::coordinates),plan,ctx.input(|i|i.time));
                    }
                }
                if let [Some((target, _)), Some((i, _))] = faces && target==i {
                    ui.small("Выберите грани двух разных компонентов.");
                }
                let title=if self.assembly.editing.is_some(){"Применить"}else{"Добавить сопряжение"};
                let (apply,cancel)=motion::buttons(ui,title,ready&&limits.is_some());
                if cancel || ctx.input(|i|i.key_pressed(Key::Escape)){
                    self.assembly.clear();
                    open_after=false;
                    return;
                }
                if let Some(range)=limits && ready && (apply || preview.is_some()){
                    let sample=preview.filter(|_|!apply);
                    let trial=self.face_motion_trial(sample.map_or(value,|p|p.values[0]),range);
                    match trial {
                        Ok(d) if apply=>{
                            self.change(d);
                            self.message="Сопряжение сохранено".into();
                        }
                        Ok(d)=>self.show_motion_preview(ctx,d),
                        Err(e)=>{self.message=e.to_string();self.assembly.motion.fail(e);}
                    }
                }
                ui.separator();

                let mut remove = None;
                for (i, p) in self.doc.parts.iter().enumerate() {
                    for (k, m) in p.spec.component.mates.iter().enumerate() {
                        if m.is_internal(){continue;}
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("×").clicked() {
                                remove = Some((i, k))
                            }
                            if ui.small_button("Правка").clicked() {
                                if m.info.mount.is_some(){
                                    self.assembly.placement.edit = Some(placed::JointEdit::new(i, k, m));
                                    open_after = false;
                                    return;
                                }
                                self.assembly.editing = Some((i, k));
                                self.assembly.picking = None;
                                self.assembly.kind = m.kind;
                                self.assembly.flip = m.flip;
                                self.assembly.motion = Motion::new(m,false);
                                self.assembly.faces = [Some((m.target, m.b)), Some((i, m.a))];
                            }
                            if m.disabled {ui.label("Подавлено");}
                            if !matches!(m.kind, Rigid | Parent) && m.info.mount.is_none() {
                                if m.anchored_faces(){
                                    ui.label("Опоры").on_hover_text("Привязка по геометрии обеих граней");
                                } else {
                                    ui.label("По номеру").on_hover_text("Проверьте обе грани и обновите сопряжение для привязки по геометрии");
                                }
                            }
                            ui.label(format!(
                                "{} · {} · {} {}",
                                self.doc.name(i),
                                self.doc.name(m.target),
                                m.tree_name(k),
                                if m.is_planar() {
                                    let [u,v,a] = m.coordinates();
                                    format!("U {u:.2} мм · V {v:.2} мм · {a:.2}°")
                                } else if m.is_spherical() {
                                    let [x,y,z] = m.coordinates();
                                    format!("X {x:.2}° · Y {y:.2}° · Z {z:.2}°")
                                } else if let Some(turn) = m.info.rotation {
                                    format!("{} мм · {}°", m.value, turn.angle)
                                } else {
                                    m.kind.unit().map(|u| format!("{}{u}", m.value)).unwrap_or_default()
                                }
                            ));
                        });
                    }
                }
                if let Some((i, k)) = remove {
                    if let Err(e) = self.remove_mate_step(i,k) {
                        self.message = e.to_string()
                    }
                }
                if let Some(i) = self.doc.selected {
                    ui.separator();
                    ui.label(format!("Поворот · {}", self.doc.name(i)));
                    ui.horizontal(|ui| {
                        for (j, a) in ["X", "Y", "Z"].iter().enumerate() {
                            ui.selectable_value(&mut self.assembly.axis, j, *a);
                        }
                        ui.add(DragValue::new(&mut self.assembly.angle).suffix("°"));
                        if ui
                            .add_enabled(
                                !self.doc.parts[i].spec.component.fixed,
                                Button::new("Повернуть"),
                            )
                            .clicked()
                        {
                            let mut s = self.doc.parts[i].spec.clone();
                            let center = std::array::from_fn(|j| {
                                let [a, b] = self.doc.parts[i].bounds(j);
                                (a + b) * 0.5
                            });
                            s.component.pose.rotate(
                                BASIS[self.assembly.axis],
                                self.assembly.angle.to_radians(),
                                center,
                            );
                            if let Err(e) = self.update_part(i, s) {
                                self.message = e.to_string()
                            }
                        }
                    });
                }
                ui.separator();
                heading(ui, "КОЛЛИЗИИ");
                if ui.button("Проверить все тела").clicked() {
                    self.assembly.report = Some(self.doc.collisions())
                }
                let mut isolate = None;
                if let Some(rows) = &self.assembly.report {
                    let n = self.doc.finished_parts().count();
                    ui.label(format!(
                        "Пар {} · пересечений {} · ошибок {}",
                        n * n.saturating_sub(1) / 2,
                        rows.iter().filter(|x| x.2.is_ok()).count(),
                        rows.iter().filter(|x| x.2.is_err()).count()
                    ));
                    for (i, j, r) in rows {
                        if ui
                            .small_button(format!("Показать пару {} и {}", i + 1, j + 1))
                            .clicked()
                        {
                            isolate = Some((*i, *j));
                        }
                        ui.colored_label(
                            ui.colors().error,
                            format!(
                                "{} / {} · {}",
                                self.doc.name(*i),
                                self.doc.name(*j),
                                match r {
                                    Ok(v) => format!("{v:.7} мм³"),
                                    Err(e) => format!("не проверено · {e}"),
                                }
                            ),
                        );
                    }
                }
                if let Some((a, b)) = isolate {
                    let mut doc = self.doc.clone();
                    doc.hidden = (0..doc.parts.len()).filter(|&i| i != a && i != b).collect();
                    doc.selected = Some(a);
                    self.change(doc);
                    self.camera = Camera::default();
                    self.message = "Показаны два тела. Ctrl+Z вернёт видимость.".into();
                }
                ui.label(&self.message);
            });
        self.assembly.open = open && open_after;
        if !open {
            self.assembly.movable = false;
            self.assembly.picking = None;
        }
    }
}

impl Assembly {
    pub(super) fn pick_face(&mut self, k: usize, face: (usize, u32)) {
        if let Some(r) = &mut self.relationship {
            self.picking = r.pick(k,face);
            return;
        }
        self.faces[k] = Some(face);
        self.picking = (self.kind.is_pair() && k == 0 && self.faces[1].is_none()).then_some(1);
    }
    pub fn clear(&mut self) {
        self.tools = None;
        self.relationship = None;
        self.placement = Default::default();
        self.motion = Motion::default();
        self.drive=None;
        self.joint_angle = None;
        self.preview=None;
        self.preview_texture = None;
        self.flip = false;
        self.editing = None;
        self.faces = [None; 2];
        self.report = None;
        self.picking = None
    }
}
impl Document {
    pub(super) fn unlink(&mut self, i: usize) -> Result<()> {
        self.unlink_group(&[i])
    }
    // Remap only survivors. References between two removed bodies do not
    // prevent deleting them together, regardless of component order.
    pub(super) fn unlink_group(&mut self, indices: &[usize]) -> Result<()> {
        if !self.deferred.is_empty() {
            return Err("Перед удалением тела восстановите операции разделения на шкале".into());
        }
        let removed = indices
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        if indices.is_empty()
            || removed.len() != indices.len()
            || removed.iter().any(|&i| i >= self.parts.len())
        {
            return Err("Выберите тела для удаления".into());
        }
        self.index_occurrences()?;
        let ids = removed
            .iter()
            .map(|&i| self.parts[i].spec.model_id)
            .filter(|id| *id != 0)
            .collect::<std::collections::BTreeSet<_>>();
        for sketch in self.sketches.iter_mut().chain(&mut self.deferred_sketches) {
            for &i in removed.iter().rev() {
                sketch.shift_links(i)?;
            }
        }
        for (row, p) in self.parts.iter_mut().enumerate() {
            if removed.contains(&row) {
                continue;
            }
            if let Some(link) = &p.spec.component.source
                && link.members.iter().any(|id| ids.contains(id))
            {
                return Err(
                    "Выберите весь связанный экземпляр или сначала отсоедините его от файла".into(),
                );
            }
            if let Some(id) = ids.iter().find(|&&id| p.spec.uses_limit(id)) {
                return Err(format!("Тело B{id} используется в операции тела B{}. Выберите зависимые тела вместе или снимите связь",p.spec.model_id).into());
            }
            let mut spec = p.spec.clone();
            let mut changed = false;
            for &i in removed.iter().rev() {
                changed |= spec.shift_links(i)?;
                for m in &mut spec.component.mates {
                    if m.target == i {
                        return Err("Сначала удалите сопряжения с этим телом".into());
                    }
                    if m.target > i {
                        m.target -= 1;
                        changed = true;
                    }
                }
            }
            if changed {
                *p = Rc::new(spec.make()?);
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn joint_stock_does_not_trigger_false_collisions() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-tabs-result.sldrcad"))?;
        assert_eq!(d.parts.len(), 4);
        assert!(d.collisions().is_empty(), "{:?}", d.collisions());
        Ok(())
    }
    fn cube(x: f64) -> Profile {
        Profile {
            tool: Tool::Rect,
            points: vec![[x, 0.], [x + 10., 10.]],
            depth: 10.,
            ..Default::default()
        }
    }
    fn doc(a: Profile, b: Profile) -> Document {
        Document {
            parts: vec![Rc::new(a.make().unwrap()), Rc::new(b.make().unwrap())],
            ..Default::default()
        }
    }
    fn face(p: &Part, n: V) -> u32 {
        *p.local()
            .tri_face
            .iter()
            .find(|&&id| p.reference(id, false).is_ok_and(|f| dot(f.n, n) > 0.99))
            .unwrap()
    }
    #[test]
    fn collision_filter_matches_exact_rotated_solids_and_missing_bounds() -> Result<()> {
        let mut d = Document::default();
        for (index, x) in [0., 4., 25., 35., 50., 92., 96., 180.].into_iter().enumerate() {
            let mut profile = cube(0.);
            profile.model_id = index as u64 + 1;
            let pose = &mut profile.component.pose;
            pose.rotate([0., 0., 1.], index as f64 * 0.41, [5., 5., 5.]);
            pose.t[0] += x;
            let mut part = profile.make()?;
            if index == 1 { part.local_box = None; }
            d.parts.push(Rc::new(part));
        }
        let mut expected = Vec::new();
        for (i, a) in d.parts.iter().enumerate() {
            for (j, b) in d.parts.iter().enumerate().skip(i + 1) {
                let v = solidarcad_step::overlap(a.body()?, b.body()?)?;
                if v > 1e-7 { expected.push((i, j, v)); }
            }
        }
        let hits = d.collisions();
        assert!(!expected.is_empty());
        assert_eq!(hits.len(), expected.len());
        for ((i,j,v),(a,b,r)) in expected.into_iter().zip(hits) {
            assert_eq!((i,j),(a,b));
            assert!((r.unwrap() - v).abs() < 1e-6);
        }
        Ok(())
    }

    #[test]
    fn collision_filter_rejects_all_distant_pairs_without_world_solids() -> Result<()> {
        let mut d = Document::default();
        let original = cube(0.).make()?;
        for i in 0..100 {
            let mut profile = original.spec.clone();
            profile.model_id = i + 1;
            profile.component.pose.t[0] = (i + 1) as f64 * 20.;
            d.parts.push(Rc::new(original.with_local_geometry(profile)?));
        }
        assert!(d.parts.iter().all(|p| p.world_body.get().is_none()));
        assert!(d.collisions().is_empty());
        assert!(d.parts.iter().all(|p| p.world_body.get().is_none()));
        Ok(())
    }

    #[test]
    fn rigid_motion_preserves_local_geometry_and_refreshes_world_caches() -> Result<()> {
        let start = cube(2.).make()?;
        let source = start.step()?.clone();
        let mut next = start.spec.clone();
        next.component.pose.rotate(BASIS[2], std::f64::consts::FRAC_PI_2, [0.; 3]);
        next.component.pose.t = [7., 13., 5.];
        let moved = start.with_joint_spec(next.clone())?;
        let pose = next.component.pose;
        assert!(moved.step.get().is_none() && moved.world_body.get().is_none());
        assert!(Rc::ptr_eq(&moved.local_body, &start.local_body));
        assert_eq!(moved.mesh.tri_face, start.mesh.tri_face);
        assert_eq!(moved.mesh.edge_faces, start.mesh.edge_faces);
        for (a, b) in start.mesh.positions.iter().zip(&moved.mesh.positions)
            .chain(start.mesh.edges.iter().flatten().zip(moved.mesh.edges.iter().flatten()))
        {
            assert!(length(sub(pose.point([a.x,a.y,a.z]), [b.x,b.y,b.z])) < 1e-10);
        }
        for (a, b) in start.mesh.normals.iter().zip(&moved.mesh.normals) {
            assert!(length(sub(pose.dir([a.x,a.y,a.z]), [b.x,b.y,b.z])) < 1e-10);
        }
        let rebuilt = next.make()?;
        let (lo, hi) = moved.body()?.bounds()?;
        let (expected_lo, expected_hi) = rebuilt.body()?.bounds()?;
        assert!(length(sub(lo, expected_lo)) < 1e-7 && length(sub(hi, expected_hi)) < 1e-7);
        assert_eq!(moved.world_box(), Some((lo, hi)));
        assert_eq!(moved.volume, start.volume);
        assert_ne!(moved.step()?, &source);
        assert_eq!(start.step()?, &source);
        let back = moved.with_joint_spec(start.spec.clone())?;
        assert_eq!(back.body()?.bounds()?, start.body()?.bounds()?);
        assert_eq!(back.mesh.positions, start.mesh.positions);
        assert!(Rc::ptr_eq(back.local.as_ref().unwrap(), moved.local.as_ref().unwrap()));
        // A shape edit concurrent with a pose change must not reuse stale geometry.
        next.depth *= 2.;
        let deeper = start.with_joint_spec(next)?;
        assert!((deeper.volume - 2. * start.volume).abs() < 1e-6);
        Ok(())
    }
    #[test]
    fn overlap_and_contact() {
        let d = doc(cube(0.), cube(5.));
        let hits = d.collisions();
        assert_eq!(hits.len(), 1);
        assert!((hits[0].2.as_ref().unwrap() - 500.).abs() < 1e-4);
        assert!(doc(cube(0.), cube(10.)).collisions().is_empty());
        let hits = doc(cube(0.), cube(0.)).collisions();
        assert_eq!(hits.len(), 1);
        assert!((hits[0].2.as_ref().unwrap() - 1000.).abs() < 1e-5);
        let mut inner = cube(2.);
        inner.points[1] = [6., 6.];
        inner.points[0] = [2., 2.];
        inner.offset = 2.;
        inner.depth = 4.;
        let hits = doc(cube(0.), inner).collisions();
        assert_eq!(hits.len(), 1);
        assert!((hits[0].2.as_ref().unwrap() - 64.).abs() < 1e-5);
    }
    #[test]
    fn mate_panel_is_stationary_during_selection_at_all_dpi() -> Result<()> {
        for dpi in [1., 1.5, 2.] {
            let ctx = Context::default();
            ctx.set_pixels_per_point(dpi);
            let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
            e.doc = doc(cube(0.), cube(30.));
            e.assembly.open = true;
            let draw = |e: &mut Editor, events| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                        events,
                        ..Default::default()
                    },
                    |ctx| e.mate_window(ctx),
                )
            };
            let at = |out: FullOutput, name: &str| {
                out.shapes
                    .into_iter()
                    .find_map(|s| match s.shape {
                        Shape::Text(t) if t.galley.text() == name => Some(t.pos),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {name}"))
            };
            draw(&mut e, vec![]);
            let name = "1. Опора";
            let origin = at(draw(&mut e, vec![]), name);
            let pos = origin + vec2(8., 6.);
            let click = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            draw(&mut e, vec![Event::PointerMoved(pos), click(true)]);
            draw(&mut e, vec![click(false)]);
            assert_eq!(e.assembly.picking, Some(0));
            let out = draw(&mut e, vec![Event::PointerMoved(pos2(800., 390.))]);
            assert_eq!(at(out, name), origin);
        }
        Ok(())
    }

    #[test]
    fn suppress_history_mate_freezes_solution_until_reactivation() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-mates-result.sldrcad"))?;
        let mut d = d.build_at(d.build_range().1)?;
        let mut child = d.parts[1].spec.clone();
        let start = child.component.pose;
        child.component.mates[0].disabled = true;
        d.parts[1] = Rc::new(child.make()?);
        let mut parent = d.parts[0].spec.clone();
        parent.component.pose.t = [12., 23., 31.];
        d.parts[0] = Rc::new(parent.make()?);
        d.solve()?;
        assert!(d.parts[1].spec.component.pose == start);
        let mut child = d.parts[1].spec.clone();
        child.component.mates[0].disabled = false;
        d.parts[1] = Rc::new(child.make()?);
        d.solve()?;
        assert!(d.parts[1].spec.component.pose != start);
        Ok(())
    }
    #[test]
    fn protected_mount_cannot_jump_onto_boss_covering_witness() -> Result<()> {
        let d = doc(cube(0.), cube(0.));
        let a = face(&d.parts[1], mul(BASIS[2], -1.));
        let b = face(&d.parts[0], BASIS[2]);
        let m = Mate {
            disabled: false,
            before: None,
            info: Default::default(),
            supports: None,
            relative: Default::default(),
            a,
            b,
            target: 0,
            kind: Offset,
            value: 2.,
            flip: false,
        }
        .anchored(&d.parts[1], &d.parts[0])?;
        let support = Support::pick(d.parts[0].local(), b)?;
        let w = support.witness().unwrap();
        for sign in [-1., 1.] {
            let mut s = cube(0.);
            let [x, y] = w.map(|a| a * sign);
            s.features.push(super::super::face::Feature {
                outer_support: false,
                reserve: None,
                pull: None,
                id: 1,
                book: None,
                rules: vec![],
                frame: support.frame,
                witness: Some(w),
                cut: false,
                tool: Tool::Rect,
                points: vec![[x - 0.8, y - 0.8], [x + 0.8, y + 0.8]],
                depth: 3.,
            });
            let boss = s.make()?;
            let mut test = m.clone();
            let result = test.refresh_faces(&d.parts[1], &boss);
            if sign > 0. {
                assert!(result.is_err(), "lost original support");
            } else {
                result?;
                assert!((boss.reference(test.b, false)?.p[2] - 10.).abs() < 1e-6);
            }
        }
        Ok(())
    }
    #[test]
    fn stable_planes_track_height_and_reject_a_missing_patch() -> Result<()> {
        let mut d = doc(cube(0.), cube(0.));
        let a = face(&d.parts[1], mul(BASIS[2], -1.));
        let b = face(&d.parts[0], BASIS[2]);
        let mut mate = Mate {
            disabled: false,
            before: None,
            info: Default::default(),
            supports: None,
            relative: Default::default(),
            a,
            b,
            target: 0,
            kind: Offset,
            value: 2.,
            flip: false,
        }
        .anchored(&d.parts[1], &d.parts[0])?;
        // Simulate a different face numbering after upstream operations.
        mate.a = face(&d.parts[1], BASIS[0]);
        mate.b = u32::MAX;
        let mut child = d.parts[1].spec.clone();
        child.component.mates.push(mate);
        d.parts[1] = Rc::new(child.make()?);
        d.solve()?;
        assert_eq!(d.file_format(), "solidarcad.sketch/26");
        let m = &d.parts[1].spec.component.mates[0];
        assert_eq!((m.a, m.b), (a, b));
        assert!((d.parts[1].spec.component.pose.t[2] - 12.).abs() < 1e-6);
        let mut base = cube(0.);
        base.depth = 27.;
        base.component.pose.t = [1., 3., 5.];
        d.parts[0] = Rc::new(base.make()?);
        d.solve()?;
        assert!((d.parts[1].spec.component.pose.t[2] - 34.).abs() < 1e-6);
        let loaded = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
        assert!(loaded.parts[1].spec.component.mates[0].anchored_faces());
        d.parts[0] = Rc::new(cube(100.).make()?);
        let snapshot = d.parts[1].clone();
        assert!(d.solve().is_err());
        assert!(Rc::ptr_eq(&snapshot, &d.parts[1]));
        Ok(())
    }

    fn add_pair(
        d: &mut Document,
        row: usize,
        kind: Joint,
        a: u32,
        b: u32,
        value: f64,
    ) -> Result<()> {
        let mut s = d.parts[row].spec.clone();
        let m = Mate {
            disabled: false,
            before: Some(s.component.pose),
            info: Default::default(),
            supports: None,
            relative: s.component.pose.relative(d.parts[0].spec.component.pose),
            a,
            b,
            target: 0,
            kind,
            value,
            flip: false,
        }
        .anchored(&d.parts[row], &d.parts[0])?;
        s.component.mates.push(m);
        d.parts[row] = Rc::new(s.make()?);
        d.solve()
    }

    #[test]
    fn kinematic_pairs_have_one_coordinate_in_the_support_frame() -> Result<()> {
        for kind in [Revolute, Prismatic] {
            let mut d = doc(cube(0.), cube(35.));
            let a = face(&d.parts[1], mul(BASIS[2], -1.));
            let b = face(&d.parts[0], BASIS[2]);
            add_pair(&mut d, 1, kind, a, b, 0.)?;
            assert_eq!(d.file_format(), "solidarcad.sketch/35");
            let mut base = d.parts[0].spec.clone();
            base.component.pose.rotate(BASIS[1], 0.73, [0.; 3]);
            base.component.pose.t = [22., -3., 9.];
            d.parts[0] = Rc::new(base.make()?);
            // Start the solver far off the joint to expose unwanted degrees of freedom.
            for (step, reverse, expected) in
                [(90., false, 90.), (-120., false, -30.), (0., true, 30.)]
            {
                let mut child = d.parts[1].spec.clone();
                child.component.pose.rotate(BASIS[0], 0.41, [0.; 3]);
                child.component.pose.t = [7., 8., 65.];
                child.component.mates[0].flip = reverse;
                child.component.mates[0].a = u32::MAX;
                child.drive(step)?;
                d.parts[1] = Rc::new(child.make()?);
                d.solve()?;
                d.solve()?;
                d = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
                let q = d.parts[1].spec.component.pose.relative(base.component.pose);
                let mut want = Pose::default();
                let mut center = [5., 5., 10.];
                if kind == Revolute {
                    want.rotate(BASIS[2], f64::to_radians(expected), [0.; 3]);
                } else {
                    center[2] += expected;
                }
                assert!(length(sub(q.point([40., 5., 0.]), center)) < 1e-6);
                for k in 0..3 {
                    assert!(length(sub(q.r[k], want.r[k])) < 1e-6);
                }
            }
            let mut child = d.parts[1].spec.clone();
            child.component.mates[0].disabled = true;
            assert!(child.drive(1.).is_err());
        }
        Ok(())
    }

    #[test]
    fn joint_limits_face_pairs_clamp_drive_and_survive_restore() -> Result<()> {
        for kind in [Revolute, Prismatic] {
            let mut d = doc(cube(0.), cube(35.));
            let a = face(&d.parts[1], mul(BASIS[2], -1.));
            let b = face(&d.parts[0], BASIS[2]);
            add_pair(&mut d, 1, kind, a, b, 0.)?;
            for (lo, hi, delta, expected) in [
                (None, Some(21.75), 200., 21.75),
                (Some(-12.), None, -100., -12.),
                (Some(7.), Some(7.), 30., 7.),
                (None, None, 93., 100.),
            ] {
                let mut child = d.parts[1].spec.clone();
                let limits = Limits { min: lo, max: hi };
                child.component.mates[0].info.limits = limits;
                child.component.mates[0].flip = true;
                child.drive(delta)?;
                d.parts[1] = Rc::new(child.make()?);
                d.solve()?;
                d = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
                let m = &d.parts[1].spec.component.mates[0];
                assert_eq!(m.value, expected);
                assert_eq!(m.info.limits, limits);
                let pose = d.parts[1].spec.component.pose;
                if kind == Prismatic {
                    assert!((pose.point([40., 5., 0.])[2] - (10. - expected)).abs() < 1e-6);
                } else {
                    assert!((pose.r[0][1] + expected.to_radians().sin()).abs() < 1e-6);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn kinematic_pairs_on_pins_preserve_insertion_depth() -> Result<()> {
        let orig = File::load(&home::sample_path("assembly.sldrcad"))?;
        let mut d = Document {
            parts: vec![orig.parts[0].clone()],
            selected: Some(1),
            ..Default::default()
        };
        for (i, kind, name, size, value) in [
            (1, Revolute, "Рычаг", [25., 4.], 30.),
            (4, Prismatic, "Ползун", [6., 6.], 4.),
        ] {
            let pin = &orig.parts[i];
            let mut s = pin.spec.clone();
            let x = s.points[0][0];
            let top = Support::pick(pin.local(), face(pin, BASIS[2]))?;
            s.component.name = name.into();
            s.component.code = format!("КП.00{}", d.parts.len() + 1);
            s.component.group = "Подвижные звенья".into();
            s.features.push(super::super::face::Feature {
                outer_support: false,
                reserve: None,
                pull: None,
                id: s.next_stage.max(1),
                book: None,
                rules: vec![],
                frame: top.frame,
                witness: top.witness(),
                cut: false,
                tool: Tool::Rect,
                points: vec![[-size[1], -size[1]], size],
                depth: 4.,
            });
            s.next_stage = s.next_stage.max(1) + 1;
            let row = d.parts.len();
            d.parts.push(Rc::new(s.make()?));
            let cylinder = |p: &Part| {
                *p.local()
                    .tri_face
                    .iter()
                    .find(|&&id| {
                        p.reference(id, true)
                            .is_ok_and(|r| (r.p[0] - x).abs() < 1e-5)
                    })
                    .unwrap()
            };
            let a = cylinder(&d.parts[row]);
            let b = cylinder(&d.parts[0]);
            let dir = d.parts[0].reference(b, true)?.n[2].signum();
            add_pair(&mut d, row, kind, a, b, value * dir)?;
            let q = d.parts[row].spec.component.pose;
            let mut want = Pose::default();
            if kind == Revolute {
                want.rotate(BASIS[2], value.to_radians(), [x, 0., 0.]);
            } else {
                want.t[2] = value;
            }
            assert!(length(sub(q.t, want.t)) < 1e-6);
            assert!(length(sub(q.r[0], want.r[0])) < 1e-6);
        }
        let bytes = d.bytes()?;
        let restored = File::restore(serde_json::from_slice(&bytes)?)?;
        assert!(restored.collisions().is_empty());
        assert_eq!(
            restored.parts[1].spec.driver(),
            Some(("Вращательная пара", "°"))
        );
        assert_eq!(
            restored.parts[2].spec.driver(),
            Some(("Поступательная пара", " мм"))
        );
        if let Some(dir) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(
                std::path::Path::new(&dir).join("kinematic-pairs.sldrcad"),
                bytes,
            )?;
        }
        Ok(())
    }
    #[test]
    fn cylindrical_contact_keeps_axis_parallel_at_one_radius() -> Result<()> {
        let assembly = File::load(&home::sample_path("assembly.sldrcad"))?;
        let mut d = doc(cube(0.), assembly.parts[1].spec.clone());
        let shaft = &d.parts[1];
        let a = *shaft
            .local()
            .tri_face
            .iter()
            .find(|&&id| shaft.reference(id, true).is_ok())
            .unwrap();
        let b = face(&d.parts[0], BASIS[2]);
        let m = Mate {
            disabled: false,
            before: None,
            info: Default::default(),
            supports: None,
            relative: Default::default(),
            a,
            b,
            target: 0,
            kind: Tangency,
            value: 0.,
            flip: false,
        }
        .anchored(shaft, &d.parts[0])?;
        let radius = m.value;
        let mut moving = shaft.spec.clone();
        moving.component.mates = vec![m];
        moving.component.fixed = false;
        d.parts[1] = Rc::new(moving.make()?);
        d.solve()?;
        let axis = d.parts[1]
            .reference(a, true)?
            .world(d.parts[1].spec.component.pose);
        let plane = d.parts[0].reference(b, false)?;
        assert!(dot(axis.n, plane.n).abs() < 1e-6);
        assert!((dot(sub(axis.p, plane.p), plane.n) - radius).abs() < 1e-6);
        Ok(())
    }
    #[test]
    fn shaft_supports_follow_radius_and_reject_a_shifted_axis() -> Result<()> {
        let orig = File::load(&home::sample_path("assembly.sldrcad"))?;
        let mut d = Document {
            parts: orig.parts[..2].to_vec(),
            ..Default::default()
        };
        let id = |p: &Part| {
            *p.local()
                .tri_face
                .iter()
                .find(|&&i| {
                    p.reference(i, true)
                        .is_ok_and(|r| (r.p[0] - 18.).abs() < 0.001)
                })
                .unwrap()
        };
        let mut m = Mate {
            disabled: false,
            before: None,
            info: Default::default(),
            supports: None,
            relative: Default::default(),
            a: id(&d.parts[1]),
            b: id(&d.parts[0]),
            target: 0,
            kind: Axis,
            value: 0.,
            flip: false,
        }
        .anchored(&d.parts[1], &d.parts[0])?;
        let key = m.a;
        m.a = u32::MAX;
        let mut shaft = d.parts[1].spec.clone();
        shaft.component.mates.push(m);
        shaft.component.pose.t = [5., 6., 0.];
        shaft.rules[1].value[0] *= 0.8;
        let center = shaft.points[0];
        for k in 0..2 {
            shaft.points[1][k] = center[k] + 0.8 * (shaft.points[1][k] - center[k]);
        }
        d.parts[1] = Rc::new(shaft.make()?);
        d.solve()?;
        assert_eq!(d.parts[1].spec.component.mates[0].a, key);
        assert!(length(d.parts[1].spec.component.pose.t) < 1e-5);
        shaft.rules[0].value[0] += 0.01;
        for p in &mut shaft.points {
            p[0] += 0.01;
        }
        d.parts[1] = Rc::new(shaft.make()?);
        assert!(d.solve().is_err());
        Ok(())
    }
    #[test]
    fn follow_and_cycle() {
        let mut d = doc(cube(0.), cube(30.));
        let a = face(&d.parts[1], BASIS[2]);
        let b = face(&d.parts[0], BASIS[0]);
        let mut p = cube(30.);
        p.component.mates.push(Mate {
            disabled: false,
            before: None,
            info: Default::default(),
            supports: None,
            relative: Pose::default(),
            a,
            b,
            target: 0,
            kind: Offset,
            value: 2.,
            flip: false,
        });
        d.parts[1] = Rc::new(p.make().unwrap());
        d.solve().unwrap();
        assert!((d.parts[1].bounds(0)[0] - 12.).abs() < 1e-6);
        d.parts[0] = Rc::new(cube(3.).make().unwrap());
        d.solve().unwrap();
        assert!((d.parts[1].bounds(0)[0] - 15.).abs() < 1e-6);
        p.component.mates[0].target = 1;
        d.parts[0] = Rc::new(p.make().unwrap());
        assert!(d.solve().is_err());
    }
    #[test]
    fn shaft_in_hole() {
        let d = File::load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/assembly.sldrcad"
        ))
        .unwrap();
        let hits = d.collisions();
        assert!(hits.is_empty(), "{hits:?}");
        if let Some(path) = std::env::var_os("SOLIDARCAD_MATED") {
            let mut profiles: Vec<_> = d.parts.iter().map(|p| p.spec.clone()).collect();
            for i in 1..profiles.len() {
                let center = profiles[i].points[0];
                let cyl = |p: &Part| {
                    *p.local()
                        .tri_face
                        .iter()
                        .find(|&&id| {
                            p.reference(id, true).is_ok_and(|r| {
                                (r.p[0] - center[0]).hypot(r.p[1] - center[1]) < 1e-5
                            })
                        })
                        .unwrap()
                };
                profiles[i].component.mates = vec![
                    Mate {
                        disabled: false,
                        before: None,
                        info: Default::default(),
                        supports: None,
                        relative: Pose::default(),
                        target: 0,
                        a: cyl(&d.parts[i]),
                        b: cyl(&d.parts[0]),
                        kind: Axis,
                        value: 0.,
                        flip: false,
                    },
                    Mate {
                        disabled: false,
                        before: None,
                        info: Default::default(),
                        supports: None,
                        relative: Pose::default(),
                        target: 0,
                        a: face(&d.parts[i], mul(BASIS[2], -1.)),
                        b: face(&d.parts[0], mul(BASIS[2], -1.)),
                        kind: Contact,
                        value: 0.,
                        flip: true,
                    },
                ];
            }
            let f = File {
                parameter_workbook: false,
                views: Default::default(),
                variables: vec![],
                selected: Some(0),
                drawing: Default::default(),
                format: "solidarcad.sketch/5".into(),
                versions: vec![],
                profiles,
                hidden: vec![],
                sketches: d.sketches.clone(),
            };
            let bytes = serde_json::to_vec_pretty(&f).unwrap();
            let placed = File::restore(f).unwrap();
            assert!(placed.collisions().is_empty());
            std::fs::write(path, bytes).unwrap();
        }
        let mut pair = Document {
            parts: d.parts[..2].to_vec(),
            ..Default::default()
        };
        let id = |p: &Part| {
            *p.local()
                .tri_face
                .iter()
                .find(|&&i| {
                    p.reference(i, true)
                        .is_ok_and(|r| (r.p[0] - 18.).abs() < 0.001)
                })
                .unwrap()
        };
        let mut s = pair.parts[1].spec.clone();
        s.component.pose.t = [5., 6., 0.];
        s.component.mates.push(Mate {
            disabled: false,
            before: None,
            info: Default::default(),
            supports: None,
            relative: Pose::default(),
            target: 0,
            a: id(&pair.parts[1]),
            b: id(&pair.parts[0]),
            kind: Axis,
            value: 0.,
            flip: false,
        });
        pair.parts[1] = Rc::new(s.make().unwrap());
        pair.solve().unwrap();
        assert!(length(pair.parts[1].spec.component.pose.t) < 1e-5);
    }
}
impl Editor {
    fn insert_components(&mut self) -> Result<()> {
        let input = File::load(self.assembly.import.trim())?;
        let mut doc = self.doc.clone();
        doc.append_components(input, None)?;
        self.change(doc);
        Ok(())
    }
}
impl Document {
    pub(super) fn append_components(
        &mut self,
        input: Document,
        source: Option<&str>,
    ) -> Result<()> {
        let doc = self;
        let base = doc.parts.len();
        if input.parts.is_empty() || base + input.parts.len() > 100 {
            return Err("Для вставки нужны 3D-тела. В сборке допускается до 100 тел.".into());
        }
        let ids = doc.merge_component_parameters(&input)?;
        let bodies: Vec<_> = input.parts.iter().map(|b| b.spec.model_id).collect();
        for (offset, p) in input.parts.into_iter().enumerate() {
            let mut spec = p.spec.clone();
            spec.model_id = ids[offset];
            spec.component.source = source.map(|file| folder::Link {
                file: file.to_owned(),
                bodies: bodies.clone(),
                members: ids.clone(),
                offset,
            });
            spec.rebase_component(base, &ids, &doc.variables)?;
            for m in &mut spec.component.mates {
                m.target += base;
            }
            doc.parts.push(Rc::new(spec.make()?));
        }
        doc.selected = Some(base);
        doc.solve()
    }
}
#[test]
fn rigid_pose() {
    let mut a = Pose::default();
    a.t = [2., 4., 5.];
    a.rotate(BASIS[2], 0.7, [0.; 3]);
    let b = Pose {
        r: BASIS,
        t: [10., 0., 0.],
    };
    let local = b.relative(a);
    let q = a.compose(local);
    assert!(length(sub(q.t, b.t)) < 1e-8);
    a.t[0] += 7.;
    assert!((a.compose(local).t[0] - 17.).abs() < 1e-8);
}

impl Editor {
    pub(in crate::editor) fn joint_action(&mut self, key: &str) {
        self.assembly.clear();
        if key == "inplace" {
            self.begin_placement();
            return;
        }
        self.assembly.open = true;
        self.assembly.kind = match key {
            "revolute" => Revolute,
            "prismatic" => Prismatic,
            _ => Contact,
        };
        if let Some(h) = self.current_hit().filter(|h| !h.is_cut()) {
            self.assembly.faces[0] = Some((h.body, h.id));
        }
        if self.assembly.kind.is_pair() {
            self.assembly.movable = false;
            self.assembly.picking = self.assembly.faces.iter().position(Option::is_none);
            self.solo = false;
            self.texture = None;
        }
    }
}

impl Profile {
    fn driver_index(&self) -> Option<usize> {
        let mates = &self.component.mates;
        mates
            .iter()
            .position(|m| !m.disabled && m.kind.is_pair())
            .or_else(|| {
                mates
                    .iter()
                    .position(|m| !m.disabled && m.kind.unit().is_some())
            })
    }

    #[cfg(test)]
    pub(in crate::editor) fn driver(&self) -> Option<(&'static str, &'static str)> {
        let k = self.component.mates[self.driver_index()?].kind;
        Some((match k { Cylindrical => "Цилиндрическая пара · ход", Screw => "Винтовая пара · ход", Spherical => "Сферическая пара · X", Planar => "Плоская пара · U", _ => k.label() }, k.unit()?))
    }

    #[cfg(test)]
    pub(in crate::editor) fn drive(&mut self, delta: f64) -> Result<()> {
        let i = self
            .driver_index()
            .ok_or("Добавьте кинематическую пару или сопряжение «Угол» либо «Расстояние»")?;
        let m = &mut self.component.mates[i];
        let value = m.value + delta;
        if !value.is_finite() {
            return Err("Проверьте значение привода".into());
        }
        m.value = value;
        m.check_limits()?;
        Ok(())
    }
}
