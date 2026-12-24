//! An as-built joint fixes a point and a direction in the reference component.
//! The original relative pose is the zero for both travel and rotation.
use super::*;
mod planar_grips;
mod components;
mod rings;
#[cfg(test)]
mod bench;
#[cfg(test)]
mod linkage;
const PLACED_KINDS: [Joint; 7] = [
    Revolute,
    Prismatic,
    Cylindrical,
    Screw,
    Spherical,
    Planar,
    Rigid,
];
use crate::view::Projection;
const ACCENT: Color32 = Color32::from_rgb(0, 100, 244);
const CYAN: Color32 = Color32::from_rgb(0, 163, 165);

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Mount {
    pub point: V,
    pub normal: V,
}
impl Mount {
    pub(super) fn apply(&self, m: &Mate) -> Pose {
        let mut pose = m.relative;
        let v = if m.flip { -m.value } else { m.value };
        match m.kind {
            Planar => {
                if let Some(plane) = m.info.plane {
                    // Translating the rotated pose leaves the pivot at point + offset.
                    pose.rotate(self.normal, plane.turn.angle.to_radians(), self.point);
                    pose.t = add(pose.t, plane.offset(self.normal, m.value));
                }
            }
            Spherical => {
                if let Some(ball) = m.info.ball {
                    pose = ball.apply(m, self.point);
                }
            }
            Revolute => pose.rotate(self.normal, v.to_radians(), self.point),
            Prismatic | Cylindrical | Screw => {
                if let Some(turn) = m.info.rotation {
                    let angle = if m.flip { -turn.angle } else { turn.angle };
                    pose.rotate(self.normal, angle.to_radians(), self.point);
                }
                pose.t = add(pose.t, mul(m.info.slot.unwrap_or(self.normal), v));
            }
            _ => {}
        }
        pose
    }
}
// The primary coordinate of a cylindrical or screw pair is travel. Its other
// coordinate has its own stops and is measured from the same zero pose.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Rotation {
    pub angle: f64,
    #[serde(default, skip_serializing_if = "Limits::empty")]
    pub limits: Limits,
}
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::editor) struct JointInfo {
    pub name: String,
    #[serde(skip_serializing_if="Option::is_none")]
    pub(super) channel: Option<u64>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub(super) midplanes: Option<Box<relationships::Midplanes>>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub(super) slot: Option<V>,
    pub hidden: bool,
    pub mount: Option<Mount>,
    // Installation angle already included in the zero pose (relative).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) spin: Option<f64>,
    pub follower: bool,
    #[serde(skip_serializing_if = "Limits::empty")]
    pub(super) limits: Limits,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) rotation: Option<Rotation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) screw: Option<Lead>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ball: Option<Ball>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) plane: Option<PlaneMotion>,
}
impl JointInfo {
    pub(in crate::editor) fn empty(&self) -> bool {
        self == &Self::default()
    }
}
impl Mate {
    pub(in crate::editor) fn is_internal(&self) -> bool {
        self.kind == Parent || self.info.follower
    }
    pub(in crate::editor) fn tree_name(&self, k: usize) -> String {
        if self.info.name.is_empty() {
            format!("{} {}", if self.info.slot.is_some(){"Палец в пазу"}else{self.kind.label()}, k + 1)
        } else {
            self.info.name.clone()
        }
    }
    pub(in crate::editor) fn glyph(&self) -> &'static str {
        match self.kind {
            Revolute | Spherical => "rotate3",
            Prismatic | Planar => "move3",
            Cylindrical | Screw => "joint3",
            Rigid => "Link2",
            _ => "joint3",
        }
    }
    pub(in crate::editor) fn draggable(&self) -> bool {
        self.kind.is_pair() && !self.disabled
    }
    pub(super) fn world_axis(&self, d: &Document, i: usize) -> Option<Ref> {
        let target = d.parts.get(self.target)?;
        let q = target.spec.component.pose;
        if let Some(axis) = &self.info.mount {
            let mut r = Ref {
                p: axis.point,
                n: axis.normal,
            }
            .world(q);
            if let Some(plane) = self.info.plane {
                r.p = add(r.p, q.dir(plane.offset(axis.normal, self.value)));
            } else if matches!(self.kind, Prismatic | Cylindrical | Screw) {
                r.p = add(
                    r.p,
                    mul(self.info.slot.map_or(r.n, |u| q.dir(u)), if self.flip { -self.value } else { self.value }),
                );
            }
            return Some(r);
        }
        if self.kind == Rigid {
            // This is a display marker, so it needn't materialize the exact
            // transformed solid for every rigid follower on every drag frame.
            let (lo, hi) = d.parts[i].mesh_bounds_3d();
            return Some(Ref {
                p: std::array::from_fn(|k| (lo[k] as f64 + hi[k] as f64) * 0.5),
                n: q.r[2],
            });
        }
        let mut r = self
            .orient_axis(target.reference(self.b, self.axis_support(1)).ok()?)
            .world(q);
        if self.kind.is_pair() {
            let b = &d.parts[i];
            r.p = b
                .reference(self.a, self.axis_support(0))
                .ok()?
                .world(b.spec.component.pose)
                .p;
        }
        Some(r)
    }
}
#[derive(Clone, Copy)]
pub(super) struct Snap {
    pub(super) at: Ref,
    pub(super) label: &'static str,
}
fn project(r: Rect, p: &Projection, v: V) -> Pos2 {
    let [x, y, _] = p.point(v.map(|q| q as f32));
    r.min + vec2(x, y)
}
impl Part {
    pub(super) fn pivots(&self, id: u32, normal: V) -> Result<Vec<Snap>> {
        use solidcraft_engine::kernel::api::body_values::EdgeCurveKind;
        let b = self.pick_geometry()?;
        let mut out: Vec<Snap> = vec![];
        let pose = self.spec.component.pose;
        let center = self
            .reference(id, false)
            .or_else(|_| self.reference(id, true))
            .ok()
            .map(|r| r.world(pose));
        let n = center.map_or(normal, |r| r.n);
        let mut push = |p: V, n: V, label| {
            if !out.iter().any(|q| length(sub(q.at.p, p)) < 1e-6) {
                out.push(Snap {
                    at: Ref { p, n: unit(n) },
                    label,
                });
            }
        };
        use solidcraft_engine::kernel;
        if let Some(kernel::FaceSurface::Sphere { center, .. }) =
            kernel::face_surface(b, id as usize)
        {
            push([center.x, center.y, center.z], normal, "Центр сферы");
        }
        for (index, (faces, pts)) in b.edge_faces_and_points().into_iter().enumerate() {
            if !faces.contains(&id) || pts.len() < 2 {
                continue;
            }
            let points = pts.iter().map(|v| [v.x, v.y, v.z]).collect::<Vec<_>>();
            let a = points[0];
            let z = *points.last().unwrap();
            if let EdgeCurveKind::Circle {
                center, axis, span, ..
            } = b.edge_curve_kind(index)
            {
                let c = [center.x, center.y, center.z];
                let axis = unit([axis.x, axis.y, axis.z]);
                push(
                    c,
                    if dot(n, axis) < 0. {
                        mul(axis, -1.)
                    } else {
                        axis
                    },
                    "Центр окружности",
                );
                if span.abs() > 6.28318 {
                    let u = sub(a, c);
                    let v = cross(axis, u);
                    for v in [u, v, mul(u, -1.), mul(v, -1.)] {
                        push(add(c, v), axis, "Квадрант");
                    }
                    continue;
                }
            }
            push(a, n, "Вершина");
            push(z, n, "Вершина");
            let mut half = points
                .windows(2)
                .map(|p| length(sub(p[1], p[0])))
                .sum::<f64>()
                * 0.5;
            for e in points.windows(2) {
                let d = sub(e[1], e[0]);
                let len = length(d);
                if half <= len && len > 1e-10 {
                    push(add(e[0], mul(d, half / len)), n, "Середина ребра");
                    break;
                }
                half -= len
            }
        }
        if let Some(c) = center {
            push(c.p, n, "Центр грани");
        }
        Ok(out)
    }
}

pub(super) struct JointEdit {
    i: usize,
    k: usize,
    spin: f64,
    input: Motion,
    kind: Joint,
    axis: usize,
    reverse: bool,
    plane: planar::Selection,
}
impl JointEdit {
    pub(super) fn new(i: usize, k: usize, m: &Mate) -> Self {
        Self {
            i,
            k,
            input: Motion::new(m, false),
            spin: m.info.spin.unwrap_or_default(),
            kind: m.kind,
            axis: 0,
            reverse: false,
            plane: Default::default(),
        }
    }
}

impl Mate {
    // When a degree of freedom is removed its current displacement stays
    // in the fixed relative pose. Retained coordinates keep their own stops.
    fn retyped(&self, kind: Joint, parent: Pose) -> Self {
        let mut m = self.clone();
        if kind == m.kind {
            return m;
        }
        m.info.spin = None;
        if let Some(slot)=m.info.slot.take() && let Some(mount)=&mut m.info.mount {
            let v=if m.flip {-m.value}else{m.value};
            let delta=mul(sub(slot,mount.normal),v);
            m.relative.t=add(m.relative.t,delta);
            mount.point=add(mount.point,delta);
        }
        let Some(axis) = m.info.mount.as_mut() else {
            return m;
        };
        let signed = |v: f64| if self.flip { -v } else { v };
        let travel = matches!(self.kind, Prismatic | Cylindrical | Screw);
        // A three-axis frame may not share any axis with the new joint.
        // Capture the current pose and pivot as the new rest position.
        if matches!(self.kind, Spherical | Planar) || matches!(kind, Spherical | Planar) {
            m.relative = axis.apply(self);
            if let Some(plane) = self.info.plane {
                axis.point = add(axis.point, plane.offset(axis.normal, self.value));
            } else if travel {
                axis.point = add(axis.point, mul(axis.normal, signed(self.value)));
            }
            m.flip = false;
            m.kind = kind;
            m.value = 0.;
            m.info.limits = Limits::default();
            m.info.plane = (kind == Planar).then(|| PlaneMotion::new(parent, axis.normal));
            m.info.ball = (kind == Spherical).then(|| Ball::new(parent));
            m.info.rotation = matches!(kind, Cylindrical | Screw).then_some(Rotation {
                angle: 0.,
                limits: Limits::default(),
            });
            m.info.screw = (kind == Screw).then(Lead::default);
            return m;
        }
        let turn = match self.kind {
            Revolute => Some(Rotation {
                angle: self.value,
                limits: self.info.limits,
            }),
            _ => self.info.rotation,
        };
        // Independent coordinates need not satisfy the new screw law.
        // Set the current pose as zero, translating each stop with it.
        if kind == Screw {
            let shift = |range: Limits, v: f64| Limits {
                min: range.min.map(|x| x - v),
                max: range.max.map(|x| x - v),
            };
            m.relative = axis.apply(self);
            if travel {
                axis.point = add(axis.point, mul(axis.normal, signed(self.value)));
            }
            m.kind = kind;
            m.value = 0.;
            m.info.limits = if travel {
                shift(self.info.limits, self.value)
            } else {
                Limits::default()
            };
            m.info.rotation = Some(Rotation {
                angle: 0.,
                limits: turn.map(|t| shift(t.limits, t.angle)).unwrap_or_default(),
            });
            m.info.screw = Some(Lead::default());
            return m;
        }
        m.info.screw = None;
        if let Some(t) = turn
            && !matches!(kind, Revolute | Cylindrical)
        {
            m.relative
                .rotate(axis.normal, signed(t.angle).to_radians(), axis.point);
        }
        if travel && !matches!(kind, Prismatic | Cylindrical | Screw) {
            let offset = mul(axis.normal, signed(self.value));
            m.relative.t = add(m.relative.t, offset);
            axis.point = add(axis.point, offset);
        }
        let turn = turn.unwrap_or(Rotation {
            angle: 0.,
            limits: Limits::default(),
        });
        m.kind = kind;
        m.info.rotation = (kind == Cylindrical).then_some(turn);
        if kind == Revolute {
            m.value = turn.angle;
            m.info.limits = turn.limits;
        } else if kind == Rigid || !travel {
            m.value = 0.;
            m.info.limits = Limits::default();
        }
        m
    }
}
impl Document {
    fn revise_placed(&self, i: usize, k: usize, mut m: Mate, plan: Plan) -> Result<Document> {
        m.value = plan.values[0];
        m.info.limits = plan.limits[0];
        m.info.rotation = plan.rotation(m.kind);
        m.info.screw = plan.screw;
        m.info.plane = m.info.plane.map(|p| p.with_plan(plan));
        m.info.ball = m.info.ball.map(|b| b.with_plan(plan));
        m.check_limits()?;
        let mut doc = self.clone();
        let mut spec = doc.parts[i].spec.clone();
        spec.component.mates[k] = m;
        doc.parts[i] = Rc::new(self.parts[i].with_joint_spec(spec)?);
        doc.solve_movement(self)?;
        Ok(doc)
    }
}

#[derive(Default)]
pub(in crate::editor) struct Interaction {
    wizard: Option<Wizard>,
    drag: Option<Drag>,
    pub(in crate::editor) component: Option<components::ComponentDrag>,
    pub(in crate::editor) blocked_drag: bool,
    pub(super) edit: Option<JointEdit>,
    pub active: Option<(usize, usize)>,
    hover: Option<(usize, usize, Joint, Option<usize>)>,
}
#[derive(Default)]
struct Wizard {
    members: Vec<usize>,
    kind: Option<Joint>,
    hover: Vec<usize>,
    face: Option<(usize, u32)>,
    points: Vec<Snap>,
    snap: Option<Snap>,
    pivot: Option<Ref>,
    plane: planar::Selection,
    axis: usize,
    flip: bool,
    spin: f64,
    motion: Motion,
    error: String,
}
impl Wizard {
    fn clear_pivot(&mut self) {
        self.pivot = None;
        self.snap = None;
        self.points.clear();
        self.face = None;
    }
    fn reference(&self) -> Option<Ref> {
        let mut r = self.pivot?;
        if self.kind == Some(Planar) {
            r.n = self.plane.normal(r.n);
            return Some(r);
        }
        if self.axis > 0 {
            r.n = BASIS[self.axis - 1]
        }
        if self.flip {
            r.n = mul(r.n, -1.);
        }
        Some(r)
    }
}

impl Document {
    fn add_placed(&self, w: &Wizard) -> Result<(Document, usize, usize)> {
        let kind = w.kind.ok_or("Выберите тип соединения")?;
        self.placed_plan(w, w.motion.plan(kind, None)?)
    }
    fn placed_plan(&self, w: &Wizard, plan: Plan) -> Result<(Document, usize, usize)> {
        let &[first, second] = w.members.as_slice() else {
            return Err("Выберите два компонента".into());
        };
        let m = w.kind.ok_or("Выберите тип соединения")?;
        let axis = w.reference().ok_or("Укажите точку на поверхности")?;
        let limits = plan.limits[0];
        let rotation = plan.rotation(m);
        let moving = self.component_set(first);
        let base = self.component_set(second);
        if moving.iter().any(|i| base.contains(i)) {
            return Err("Выберите разные компоненты".into());
        }
        if moving.iter().any(|&i| self.grounded(i)) {
            return Err("Первый компонент закреплён. Поменяйте компоненты местами.".into());
        }
        let leader = |group: &[usize], hit: usize| {
            let free = |i: usize| {
                !self.parts[i]
                    .spec
                    .component
                    .mates
                    .iter()
                    .any(|m| !m.disabled && group.contains(&m.target))
            };
            if free(hit) {
                hit
            } else {
                group.iter().copied().find(|&i| free(i)).unwrap_or(hit)
            }
        };
        let i = leader(&moving, first);
        let target = leader(&base, second);
        let parent = self.parts[target].spec.component.pose;
        let local = |v: V| parent.r.map(|n| dot(n, v));
        let mount = Mount {
            point: local(sub(axis.p, parent.t)),
            normal: unit(local(axis.n)),
        };
        let mut d = self.clone();
        let k = self.parts[i].spec.component.mates.len();
        for row in moving.iter().copied() {
            let mut s = self.parts[row].spec.clone();
            let c = &mut s.component;
            let follower = row != i;
            if follower
                && c.mates
                    .iter()
                    .any(|m| !m.disabled && moving.contains(&m.target))
            {
                continue;
            }
            let t = if follower { i } else { target };
            let mut mate = Mate {
                kind: if follower { Rigid } else { m },
                target: t,
                info: JointInfo {
                    mount: (!follower).then(|| mount.clone()),
                    follower,
                    limits: if follower { Limits::default() } else { limits },
                    rotation: if follower { None } else { rotation },
                    screw: if follower { None } else { plan.screw },
                    plane: (!follower && m == Planar)
                        .then(|| PlaneMotion::new(parent, mount.normal).with_plan(plan)),
                    ball: (!follower && m == Spherical).then(|| Ball::new(parent).with_plan(plan)),
                    ..Default::default()
                },
                disabled: false,
                before: Some(c.pose),
                supports: None,
                relative: c.pose.relative(self.parts[t].spec.component.pose),
                value: if follower || !m.is_pair() {
                    0.
                } else {
                    plan.values[0]
                },
                flip: false,
                a: 0,
                b: 0,
            };
            if !follower && matches!(m, Rigid | Prismatic) {
                mate.set_spin(w.spin)?;
            }
            c.mates.push(mate);
            d.parts[row] = Rc::new(self.parts[row].with_joint_spec(s)?);
        }
        d.selected = Some(i);
        d.solve_pose(self)?;
        Ok((d, i, k))
    }
    #[cfg(test)]
    fn with_joint_value(&self, i: usize, k: usize, value: f64) -> Result<Document> {
        self.with_joint_parameters(i, k, value, None, None)
    }
    pub(super) fn with_plan(&self, i: usize, k: usize, plan: Plan) -> Result<Document> {
        let mate = self
            .parts
            .get(i)
            .and_then(|b| b.spec.component.mates.get(k))
            .ok_or("Соединение не найдено")?;
        if mate.is_spherical() || mate.is_planar() {
            if mate.disabled {
                return Err("Соединение недоступно для движения".into());
            }
            return self.revise_placed(i, k, mate.clone(), plan);
        }
        let kind = mate.kind;
        self.with_joint_parameters(
            i,
            k,
            plan.values[0],
            Some(plan.limits[0]),
            plan.rotation(kind),
        )
    }
    fn with_joint_parameters(
        &self,
        i: usize,
        k: usize,
        value: f64,
        limits: Option<Limits>,
        rotation: Option<Rotation>,
    ) -> Result<Document> {
        if !value.is_finite() {
            return Err("Проверьте значение привода".into());
        }
        let mut s = self.parts.get(i).ok_or("Компонент не найден")?.spec.clone();
        let m = s
            .component
            .mates
            .get_mut(k)
            .ok_or("Соединение не найдено")?;
        if m.disabled || m.kind.unit().is_none() {
            return Err("Соединение недоступно для движения".into());
        }
        if let Some(limits) = limits {
            m.info.limits = limits;
        }
        if let Some(turn) = rotation {
            m.info.rotation = Some(turn);
        }
        m.value = value;
        m.check_limits()?;
        if m.value.abs() > 1e6 || m.info.rotation.is_some_and(|t| t.angle.abs() > 1e6) {
            return Err("Проверьте значение привода".into());
        }
        let mut d = self.clone();
        d.parts[i] = Rc::new(self.parts[i].with_joint_spec(s)?);
        d.solve_movement(self)?;
        Ok(d)
    }
}
impl Editor {
    pub(super) fn begin_placement(&mut self) {
        if !self.begin_edit() { return; }
        self.cancel_model_tool();
        self.assembly.open = false;
        self.assembly.placement.wizard = Some(Wizard::default());
        self.nav.filter = viewport::PickFilter::Face;
        self.solo = false;
        self.clear_model_selection();
        self.message.clear();
    }
    pub(in crate::editor) fn dragging_joint(&self) -> bool {
        self.assembly.placement.drag.is_some()
    }
    pub(in crate::editor) fn position_pending(&self) -> bool {
        let placement = &self.assembly.placement;
        !self.doc.views.mechanism.position.is_empty()
            || placement.drag.as_ref().is_some_and(|drag| drag.changed)
            || placement.component.as_ref().is_some_and(|drag| drag.moved(&self.doc))
    }
    pub(in crate::editor) fn joint_interaction(&self) -> bool {
        let state = &self.assembly.placement;
        state.drag.is_some()
            || state.component.is_some()
            || state.wizard.is_some()
            || state.edit.is_some()
            || self.assembly.drive.is_some()
            || self.assembly.joint_angle.is_some()
            || self.assembly.tools.is_some()
            || self.assembly.relationship.is_some()
    }
    pub(in crate::editor) fn placement_prompt(&self) -> Option<&'static str> {
        let w = self.assembly.placement.wizard.as_ref()?;
        Some(match w.members.len() {
            0 => "Выберите подвижный компонент",
            1 => "Выберите опорный компонент",
            _ if w.kind.is_none() => "Выберите тип соединения",
            _ if w.kind == Some(Planar) && w.pivot.is_none() && w.plane.by_face() => {
                "Укажите точку на плоской грани"
            }
            _ if w.pivot.is_none() => "Укажите точку на поверхности",
            _ if w.kind == Some(Planar) => "Потяните стрелку U, V или кольцо N",
            _ if w.kind == Some(Spherical) => "Потяните кольцо X, Y или Z",
            _ if w.kind == Some(Rigid) => "Подтвердите создание связи",
            _ if matches!(w.kind, Some(Cylindrical | Screw)) => "Потяните стрелку или флажок",
            _ if w.kind == Some(Prismatic) => {
                "Потяните стрелку вдоль оси или подтвердите соединение"
            }
            _ => "Потяните флажок или подтвердите соединение",
        })
    }
    pub(in crate::editor) fn placing(&self) -> bool {
        self.assembly.placement.wizard.is_some()
    }
    pub(in crate::editor) fn choose_member(&mut self, i: usize) {
        let Some(w) = &self.assembly.placement.wizard else {
            return;
        };
        if w.members.len() >= 2 || i >= self.doc.parts.len() {
            return;
        }
        let rows = self.doc.component_set(i);
        let same = w.members.first().is_some_and(|j| rows.contains(j));
        let w = self.assembly.placement.wizard.as_mut().unwrap();
        if same {
            w.error = "Укажите другой компонент".into();
            return;
        }
        w.members.push(i);
        w.hover.clear();
        w.error.clear();
        self.doc.selected = Some(i);
        self.texture = None;
    }
    pub(in crate::editor) fn tint_joint_selection(
        &self,
        finishes: &mut Vec<view::Finish>,
        count: usize,
    ) {
        let Some(w) = &self.assembly.placement.wizard else {
            return;
        };
        finishes.resize_with(count, Default::default);
        let groups = w
            .members
            .iter()
            .map(|&i| self.doc.component_set(i))
            .collect::<Vec<_>>();
        for (j, i) in (0..self.doc.parts.len())
            .filter(|&i| self.in_scene(i))
            .enumerate()
        {
            let color = if w.hover.contains(&i) {
                [83, 185, 255, 255]
            } else if groups.first().is_some_and(|s| s.contains(&i)) {
                [46, 127, 245, 255]
            } else if groups.get(1).is_some_and(|s| s.contains(&i)) {
                [15, 175, 161, 255]
            } else {
                continue;
            };
            finishes[j] = view::Finish {
                base: Some(color),
                ..Default::default()
            };
        }
    }
    pub(in crate::editor) fn select_mate(&mut self, i: usize, k: usize, edit: bool) {
        let Some(m) = self
            .doc
            .parts
            .get(i)
            .and_then(|p| p.spec.component.mates.get(k))
        else {
            return;
        };
        let (target, a, b, kind, flip, placed, motion) = (
            m.target,
            m.a,
            m.b,
            m.kind,
            m.flip,
            m.info.mount.is_some(),
            Motion::new(m, false),
        );
        let placed_edit = (placed && edit).then(|| JointEdit::new(i, k, m));
        self.pick_group(vec![i, target]);
        self.assembly.clear();
        self.assembly.placement.active = Some((i, k));
        if edit {
            if placed {
                self.assembly.open = false;
                self.assembly.placement.edit = placed_edit;
            } else {
                self.assembly.open = true;
                self.assembly.editing = Some((i, k));
                self.assembly.kind = kind;
                self.assembly.flip = flip;
                self.assembly.motion = motion;
                self.assembly.faces = [Some((target, b)), Some((i, a))];
            }
        }
    }
    pub(super) fn placement_panel(&mut self, ctx: &Context) {
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        if let Some(mut edit) = self.assembly.placement.edit.take() {
            let (i, k) = (edit.i, edit.k);
            let Some(m) = self
                .doc
                .parts
                .get(i)
                .and_then(|p| p.spec.component.mates.get(k))
            else {
                return;
            };
            let mut apply = None;
            let mut cancel = esc;
            let mut open = true;
            let mut preview = None;
            let mut candidate = m.clone();
            motion::panel(ctx, "Параметры соединения")
                .open(&mut open)
                .show(ctx, |ui| {
                    motion::setup(ui);
                    ui.strong(m.tree_name(k));
                    motion::summary(ui, &self.doc, i, m);
                    if m.disabled {
                        ui.label("Соединение подавлено.");
                        cancel |= ui.button("Закрыть").clicked();
                        return;
                    }
                    ui.horizontal(|ui| {
                        ui.add_sized([105., 26.], eframe::egui::Label::new("Тип движения"));
                        ComboBox::from_id_salt("motion_kind")
                            .width(245.)
                            .selected_text(edit.kind.label())
                            .show_ui(ui, |ui| {
                                for k in PLACED_KINDS {
                                    if ui.selectable_value(&mut edit.kind, k, k.label()).changed() {
                                        edit.spin = if k == m.kind { m.info.spin.unwrap_or_default() } else { 0. };
                                        edit.input = Motion::new(
                                            &m.retyped(
                                                k,
                                                self.doc.parts[m.target].spec.component.pose,
                                            ),
                                            false,
                                        );
                                    }
                                }
                            });
                    });
                    candidate = m.retyped(edit.kind, self.doc.parts[m.target].spec.component.pose);
                    if matches!(edit.kind, Rigid | Prismatic) {
                        angle::installation_field(ui, &mut edit.spin);
                    }
                    if edit.kind != Rigid {
                        if edit.kind == Planar {
                            edit.plane.show(ui, &self.doc, true);
                            let parent = self.doc.parts[candidate.target].spec.component.pose;
                            if let Some(mount) = &mut candidate.info.mount {
                                let normal = edit.plane.normal(parent.dir(mount.normal));
                                mount.normal = unit(parent.r.map(|a| dot(a, normal)));
                                if !edit.plane.by_face() {
                                    candidate.info.plane =
                                        Some(PlaneMotion::new(parent, mount.normal));
                                }
                            }
                        } else if edit.kind != Spherical {
                            ui.horizontal(|ui| {
                                ui.add_sized([105., 25.], eframe::egui::Label::new("Ось"));
                                for (j, title) in ["Исходная", "X", "Y", "Z"].iter().enumerate()
                                {
                                    ui.selectable_value(&mut edit.axis, j, *title);
                                }
                            });
                            ui.checkbox(&mut edit.reverse, "Обратить направление");
                            if let Some(mount) = &mut candidate.info.mount {
                                if edit.axis != 0 {
                                    let pose = self.doc.parts[candidate.target].spec.component.pose;
                                    mount.normal =
                                        unit(pose.r.map(|n| dot(n, BASIS[edit.axis - 1])));
                                }
                                if edit.reverse {
                                    mount.normal = mul(mount.normal, -1.);
                                }
                            }
                        }
                        let m = &candidate;
                        let axis = m.world_axis(&self.doc, i).map(|r| r.n);
                        let plan = edit.input.show(ui, m.kind, Some(m), axis, false, true);
                        let (ok, close) = motion::buttons(ui, "Применить", plan.is_some());
                        cancel |= close;
                        if let Some(plan) = plan {
                            if ok {
                                apply = Some(plan);
                            } else {
                                preview = edit.input.sample(
                                    m.kind,
                                    m.coordinates(),
                                    plan,
                                    ctx.input(|i| i.time),
                                );
                            }
                        }
                    } else {
                        ui.label("Взаимное положение зафиксировано.");
                        let (ok, close) = motion::buttons(ui, "Применить", true);
                        cancel |= close;
                        if ok {
                            apply = Some(Plan {
                                screw: None,
                                values: [0.; 3],
                                limits: [Limits::default(); 3],
                            });
                        }
                    }
                });
            if open && !cancel {
                if let Some(plan) = apply.or(preview) {
                    if matches!(edit.kind, Rigid | Prismatic) && let Err(e) = candidate.set_spin(edit.spin) {
                        edit.input.fail(e);
                        self.assembly.placement.edit = Some(edit);
                        return;
                    }
                    match self.doc.revise_placed(i, k, candidate, plan) {
                        Ok(d) if apply.is_some() => {
                            self.change(d);
                            self.assembly.placement.active = Some((i, k));
                            return;
                        }
                        Ok(d) => self.show_motion_preview(ctx, d),
                        Err(e) => edit.input.fail(e),
                    }
                }
                self.assembly.placement.edit = Some(edit);
            }
        }
        let Some(mut w) = self.assembly.placement.wizard.take() else {
            return;
        };
        let mut open = true;
        let mut cancel = esc;
        let mut create = false;
        let mut valid = true;
        let mut back = None;
        let mut preview = None;
        motion::panel(ctx,"Соединение по месту").open(&mut open).show(ctx,|ui|{
            motion::setup(ui);
            for (j,label) in ["Подвижный","Опорный"].iter().enumerate(){
                if j>w.members.len(){break}
                let active=w.members.len()==j;
                let title=if let Some(&i)=w.members.get(j){self.doc.component_title(i)}else{"Выбрать в модели".to_owned()};
                ui.horizontal(|ui|{
                    ui.add_sized([105.,28.],eframe::egui::Label::new(*label));
                    if ui.add_sized([245.,29.],Button::new(RichText::new(title).color(if j==0{ACCENT}else{CYAN})).truncate().selected(active)).clicked(){back=Some(j);}
                });
            }
            if w.members.len()==2 {
                ui.horizontal(|ui|{
                    if ui.small_button("Поменять местами").clicked(){
                        w.members.swap(0,1);w.error.clear();self.texture=None;
                    }
                });
                ui.separator();
                let previous=w.kind;
                let types=PLACED_KINDS;
                if let Some(kind)=w.kind{
                    ui.horizontal(|ui|{
                        ui.add_sized([105.,26.],eframe::egui::Label::new("Тип движения"));
                        ComboBox::from_id_salt("motion_kind").width(245.).selected_text(kind.label()).show_ui(ui,|ui|{
                            for k in types {ui.selectable_value(&mut w.kind,Some(k),k.label());}
                        });
                    });
                } else {
                    ui.strong("Тип движения");
                    for pair in types.chunks(2) {ui.horizontal(|ui|{
                        for &k in pair{if ui.add_sized([176.,29.],Button::new(k.label())).clicked(){w.kind=Some(k);}}
                    });}
                }
                if previous != w.kind {
                    w.motion = Motion::default();
                    w.spin = 0.;
                    w.error.clear();
                    if matches!(w.kind, Some(Spherical | Planar)) {w.axis=0;w.flip=false;}
                    if w.kind == Some(Planar) {
                        w.plane = Default::default();
                        w.clear_pivot();
                    }
                }
                if let Some(kind)=w.kind{
                    if kind == Planar {
                        let by_face = w.plane.by_face();
                        w.plane.show(ui, &self.doc, false);
                        if by_face != w.plane.by_face() {
                            if w.plane.by_face() { w.clear_pivot(); }
                            w.face = None;
                            w.points.clear();
                            w.error.clear();
                        }
                    }
                    if let Some(r)=w.reference(){
                        ui.horizontal(|ui|{
                            ui.add_sized([105.,26.],eframe::egui::Label::new("Привязка"));
                            if ui.add_sized([245.,27.],Button::new(format!("X {:.2}   Y {:.2}   Z {:.2}",r.p[0],r.p[1],r.p[2])).truncate()).on_hover_text("Выбрать точку заново").clicked(){
                                w.clear_pivot();w.error.clear();
                            }
                        });
                        if !matches!(kind, Rigid | Spherical | Planar) {
                            ui.horizontal(|ui|{
                                ui.add_sized([105.,25.],eframe::egui::Label::new("Ось"));
                                for(j,title)in ["По грани","X","Y","Z"].iter().enumerate(){ui.selectable_value(&mut w.axis,j,*title);}
                            });
                            ui.checkbox(&mut w.flip,"Обратить направление");
                        }
                    } else {
                        ui.label(if kind == Planar {
                            if w.plane.by_face() {"Выберите точку на плоской грани. Нормаль к грани задаст ось поворота N."}
                            else {"Выберите центр поворота. Плоскость движения пройдёт через него параллельно выбранной."}
                        } else if kind==Spherical{"Выберите общий центр вращения на модели."}else if kind==Rigid{"Выберите точку соединения на модели."}else{"Выберите точку на оси. Для точной привязки используйте подсвеченные метки."});
                    }
                    if matches!(kind, Rigid | Prismatic) { angle::installation_field(ui, &mut w.spin); }
                    if kind.is_pair(){
                        let plan=w.motion.show(ui,kind,None,w.reference().map(|r|r.n),false,w.pivot.is_some());
                        valid=plan.is_some();
                        if let Some(p)=plan { preview=w.motion.sample(kind,[0.;3],p,ctx.input(|i|i.time)); }
                    }else{ui.label("Взаимное положение зафиксировано.");}
                }
            }
            if !w.error.is_empty(){ui.colored_label(Color32::from_rgb(193,51,55),&w.error);}
            let (ok,close)=motion::buttons(ui,"Создать соединение",w.pivot.is_some()&&valid);
            create=ok;
            cancel|=close;
        });
        if let Some(plan) = preview
            && !cancel
            && open
            && !create
            && back.is_none()
        {
            match self.doc.placed_plan(&w, plan) {
                Ok((d, _, _)) => self.show_motion_preview(ctx, d),
                Err(e) => w.motion.fail(e),
            }
        }
        if cancel || !open {
            self.texture = None;
            self.clear_model_selection();
            return;
        }
        if let Some(j) = back {
            w.members.truncate(j);
            w.kind = None;
            w.motion = Motion::default();
            w.clear_pivot();
            w.error.clear();
            self.texture = None;
        }
        if create && self.create_placement(&mut w) {
            return;
        }
        self.assembly.placement.wizard = Some(w);
    }
    fn create_placement(&mut self, w: &mut Wizard) -> bool {
        match self.doc.add_placed(w) {
            Ok((d, i, k)) => {
                let before = self.doc.revision;
                self.change(d);
                if self.doc.revision == before {
                    w.error = self.message.clone();
                    return false;
                }
                self.assembly.placement.active = Some((i, k));
                self.message = match w.kind {
                    Some(Planar) => {
                        "Потяните стрелку U или V для перемещения, кольцо N для поворота"
                    }
                    Some(Spherical) => "Вращайте компонент за кольца X, Y и Z",
                    Some(Screw) => {
                        "Вращайте флажком или тяните за стрелку. Ход и угол связаны шагом резьбы."
                    }
                    Some(Cylindrical) => "Перемещайте стрелкой, поворачивайте флажком",
                    Some(Prismatic) => "Потяните стрелку вдоль оси",
                    Some(Revolute) => "Потяните флажок в модели",
                    _ => "Соединение создано",
                }
                .into();
                true
            }
            Err(e) => {
                w.error = e.to_string();
                false
            }
        }
    }

    fn wizard_scene(&mut self, res: &Response, r: Rect, proj: &Projection) {
        let Some(pos) = res.hover_pos() else { return };
        let mut w = self.assembly.placement.wizard.take().unwrap();
        let hit = self
            .hits_at(r, pos)
            .ok()
            .and_then(|x| x.into_iter().find(|h| !h.is_cut()));
        if w.members.len() < 2 {
            let hover = hit
                .map(|h| self.doc.component_set(h.body))
                .unwrap_or_default();
            if w.hover != hover {
                w.hover = hover;
                self.texture = None;
            }
            self.assembly.placement.wizard = Some(w);
            if res.clicked()
                && let Some(h) = hit
            {
                self.choose_member(h.body);
            }
            return;
        }
        if w.kind.is_some() && w.pivot.is_none() {
            let allowed = |i| {
                w.members
                    .iter()
                    .any(|&j| self.doc.component_set(j).contains(&i))
            };
            let by_face = w.kind == Some(Planar) && w.plane.by_face();
            let hit = hit.filter(|h| allowed(h.body)).and_then(|mut h| {
                if by_face {
                    let part = &self.doc.parts[h.body];
                    let face = part
                        .reference(h.id, false)
                        .ok()?
                        .world(part.spec.component.pose);
                    h.normal = Some(face.n);
                }
                Some(h)
            });
            let nearest = |points: &[Snap]| {
                points
                    .iter()
                    .copied()
                    .filter_map(|s| {
                        let dist = project(r, proj, s.at.p).distance(pos);
                        (dist <= 12.).then_some((s, dist))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(s, _)| s)
            };
            // Keep the hovered face's snaps live across its rim or a central hole.
            if let Some(h) = hit
                && w.face != Some((h.body, h.id))
                && nearest(&w.points).is_none()
            {
                w.points = self.doc.parts[h.body]
                    .pivots(h.id, h.normal.unwrap_or(BASIS[2]))
                    .unwrap_or_default();
                if by_face && let Some(n) = h.normal {
                    // Circular rim axes can have the opposite sign to the face normal.
                    for s in &mut w.points {
                        s.at.n = n;
                    }
                }
                w.face = Some((h.body, h.id));
            }
            w.snap = nearest(&w.points).or_else(|| {
                hit.and_then(|h| {
                    h.normal.map(|n| Snap {
                        at: Ref {
                            p: h.point,
                            n: unit(n),
                        },
                        label: "Точка на грани",
                    })
                })
            });
            if res.clicked() {
                if let Some(s) = w.snap {
                    w.pivot = Some(s.at);
                    w.error.clear();
                } else if by_face {
                    w.error = "Укажите плоскую грань одного из двух компонентов или выберите плоскость из списка.".into();
                } else {
                    w.error = "Укажите поверхность одного из выбранных компонентов".into();
                }
            }
        }
        self.assembly.placement.wizard = Some(w);
    }
}
/// Screen direction and a short world segment define the travel coordinate.
/// The projection at press time is kept for the whole drag.
#[derive(Clone, Copy)]
struct SlideAxis {
    origin: V,
    end: V,
    span: f64,
    end_on: bool,
}
impl SlideAxis {
    fn project(axis: Ref, center: Pos2, r: Rect, proj: &Projection) -> (Self, Vec2) {
        let span = 24. / proj.scale as f64;
        let end = add(axis.p, mul(axis.n, span));
        let mut line = (project(r, proj, end) - center) / span as f32;
        // A foreshortened axis must not turn a one-pixel drag into a large step.
        let end_on = line.length() < 0.05 * proj.scale;
        if end_on {
            let (_, ray) = proj.ray(proj.origin);
            line = vec2(0., proj.scale * dot(axis.n, ray).signum() as f32);
        }
        (
            Self {
                origin: axis.p,
                end,
                span,
                end_on,
            },
            line,
        )
    }

    fn travel(self, proj: &Projection, line: Vec2, delta: Vec2) -> f64 {
        let along = delta.dot(line.normalized());
        if along.abs() < 0.0001 {
            return 0.;
        }
        let mm = along as f64 / line.length() as f64;
        if self.end_on {
            return mm;
        }
        let t = proj.world_fraction(self.origin, self.end, mm / self.span);
        self.span * t
    }
}

#[derive(Clone, Copy)]
struct Grip {
    kind: Joint,
    channel: Option<usize>,
    paired: bool,
    center: Pos2,
    tip: Pos2,
    u: Vec2,
    v: Vec2,
    line: Vec2,
    slide: Option<SlideAxis>,
    angle: f32,
}
impl Grip {
    // Use the same geometry for preview, picking and drawing. The arrow's
    // shaft starts beyond the flag so both remain reachable in projection.
    fn handles(
        axis: Ref,
        kind: Joint,
        value: f64,
        r: Rect,
        proj: &Projection,
    ) -> impl Iterator<Item = Self> {
        let paired = matches!(kind, Cylindrical | Screw);
        let mut primary = Self::new(axis, value, if paired { Prismatic } else { kind }, r, proj);
        let turn = paired.then(|| {
            primary.paired = true;
            primary.tip = primary.center + primary.line.normalized() * 96.;
            let mut flag = Self::new(axis, value, Revolute, r, proj);
            flag.paired = true;
            flag
        });
        [Some(primary), turn].into_iter().flatten()
    }
    fn reading(self, m: &Mate) -> (f64, Limits) {
        if let Some(j) = self.channel {
            return (m.coordinates()[j], m.ranges()[j]);
        }
        if let Some(lead) = m.info.screw
            && let Ok(ranges) = lead.effective([m.ranges()[0], m.ranges()[1]])
        {
            let j = usize::from(self.kind == Revolute);
            return (m.coordinates()[j], ranges[j]);
        }
        if self.kind == Revolute
            && let Some(turn) = m.info.rotation
        {
            (turn.angle, turn.limits)
        } else {
            (m.value, m.info.limits)
        }
    }
    fn shaft_start(self) -> Pos2 {
        if self.paired && self.slide.is_some() {
            self.center + self.line.normalized() * 54.
        } else {
            self.center
        }
    }
    fn new(axis: Ref, value: f64, kind: Joint, r: Rect, proj: &Projection) -> Self {
        let center = project(r, proj, axis.p);
        let delta = |v: V| (project(r, proj, add(axis.p, mul(v, 10.))) - center) / 10.;
        if kind == Prismatic {
            let (slide, line) = SlideAxis::project(axis, center, r, proj);
            return Self {
                kind,
                channel: None,
                paired: false,
                center,
                tip: center + line.normalized() * 64.,
                line,
                slide: Some(slide),
                u: Vec2::ZERO,
                v: Vec2::ZERO,
                angle: 0.,
            };
        }
        let u3 = tangent(axis.n);
        let v3 = cross(axis.n, u3);
        let (mut u, mut v) = (delta(u3), delta(v3));
        let line = delta(axis.n);
        let scale = u.length().max(v.length()).max(0.001);
        u /= scale;
        v /= scale;
        // An edge-on circle has no invertible screen projection.
        if (u.x * v.y - u.y * v.x).abs() < 0.18 {
            u = vec2(0., 1.);
            v = vec2(1., 0.);
        }
        let angle = (value as f32).to_radians();
        let dir = (u * angle.cos() + v * angle.sin()).normalized();
        Self {
            kind,
            channel: None,
            paired: false,
            center,
            tip: center + dir * 36.,
            u,
            v,
            line,
            slide: None,
            angle,
        }
    }
    fn angle_at(self, p: Pos2) -> f32 {
        let d = p - self.center;
        let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
        let sign = cross(self.u, self.v).signum();
        (cross(self.u, d) * sign).atan2(cross(d, self.v) * sign)
    }
    fn draw(self, paint: &Painter, active: bool, drag: bool) {
        if let Some(j) = self.channel {
            if self.slide.is_some() {
                self.draw_plane_arrow(paint, j, active, drag);
            } else {
                self.draw_ring(paint, j, active, drag);
            }
            return;
        }
        let kind = self.kind;
        let color = if self.paired && kind == Revolute {
            if active {
                Color32::from_rgb(225, 111, 0)
            } else {
                Color32::from_rgb(181, 94, 12)
            }
        } else if active {
            ACCENT
        } else {
            Color32::from_rgb(14, 150, 166)
        };
        let line = |a: Pos2, b: Pos2| {
            paint.line_segment([a, b], Stroke::new(3.5, Color32::WHITE));
            paint.line_segment([a, b], Stroke::new(1.7, color));
        };
        if active && kind == Revolute {
            let at = |t: f32| self.center + (self.u * t.cos() + self.v * t.sin()) * 54.;
            for j in 0..72 {
                let t = j as f32 * std::f32::consts::TAU / 72.;
                if j % 2 == 0 || drag {
                    let span = [at(t), at(t + std::f32::consts::TAU / 72.)];
                    paint.line_segment(span, Stroke::new(2.6, Color32::WHITE));
                    paint.line_segment(span, Stroke::new(1.3, color));
                }
                if j % 18 == 0 {
                    paint.circle_filled(at(t), 2.6, color);
                }
            }
            paint.circle_filled(at(self.angle), 4., color);
        }
        let normal = (self.tip - self.center).normalized();
        let side = normal.rot90();
        if kind == Prismatic {
            // Keep the entire shaft pickable, including the end of the arrow.
            if active || self.paired {
                let (extent, shaft) = if self.paired { (12, 5..=9) } else { (9, 0..=6) };
                for j in -extent..=extent {
                    if shaft.contains(&j) || (!active && !(0..5).contains(&j)) {
                        continue;
                    }
                    let a = self.center + normal * (j as f32 * 10.);
                    let dash = [a, a + normal * 5.];
                    paint.line_segment(dash, Stroke::new(3., Color32::WHITE));
                    paint.line_segment(dash, Stroke::new(1.4, color));
                }
            }
            let neck = self.tip - normal * 21.;
            let stem = [self.shaft_start(), neck + normal * 2.];
            paint.line_segment(stem, Stroke::new(10., Color32::WHITE));
            paint.line_segment(stem, Stroke::new(6., color));
            paint.add(Shape::convex_polygon(
                vec![self.tip, neck + side * 11., neck - side * 11.],
                color,
                Stroke::new(2., Color32::WHITE),
            ));
        } else {
            line(self.center, self.tip);
            let tri = vec![
                self.tip,
                self.tip - normal * 16.,
                self.tip - normal * 8. + side * 16.,
            ];
            paint.add(Shape::convex_polygon(
                tri,
                color,
                Stroke::new(1.9, Color32::WHITE),
            ));
        }
        paint.circle_filled(self.center, 5.5, Color32::WHITE);
        paint.circle_stroke(self.center, 4., Stroke::new(2., color));
        paint.circle_filled(self.center, 1.3, color);
    }
    fn distance(self, p: Pos2) -> f32 {
        if self.channel.is_some() && self.slide.is_none() {
            return self.ring_distance(p);
        }
        let start = self.shaft_start();
        let dir = self.tip - start;
        p.distance(start + dir * ((p - start).dot(dir) / dir.length_sq().max(0.1)).clamp(0., 1.))
    }
}
struct Drag {
    original: Box<Document>,
    i: usize,
    k: usize,
    grip: Grip,
    camera: Camera,
    projection: Projection,
    grab: Pos2,
    last: Pos2,
    value: f64,
    applied: f64,
    changed: bool,
}
impl Document {
    /// Compensate for automatic viewport fitting when the moving part leaves
    /// the original envelope. Keep the stationary reference in the same place.
    pub(in crate::editor) fn motion_camera(
        &self,
        camera: Camera,
        start: &Projection,
        r: Rect,
    ) -> Camera {
        let mut cam = camera;
        let Some(next) = self.body_projection(r, cam, None) else {
            return cam;
        };
        if next.center == start.center && next.scale == start.scale {
            return cam;
        }
        cam.zoom = (cam.zoom * start.scale / next.scale).clamp(0.01, 128.);
        let at = next.point(start.center);
        let short = r.width().min(r.height());
        for j in 0..2 {
            let shift = (at[j] - next.origin[j]) * (cam.zoom / camera.zoom);
            cam.pan[j] = (cam.pan[j] - shift / short).clamp(-256., 256.);
        }
        cam
    }
}
fn label(p: &Painter, pos: Pos2, text: &str) {
    let galley = p.layout_no_wrap(text.into(), FontId::proportional(14.), ACCENT);
    let at = pos + vec2(13., -29.);
    let rect = Rect::from_min_size(at, galley.size() + vec2(16., 8.));
    p.rect_filled(rect, 5., p.colors().panel);
    p.rect_stroke(rect, 5., Stroke::new(1., ACCENT), StrokeKind::Inside);
    p.galley(rect.min + vec2(8., 4.), galley, ACCENT);
}
impl Editor {
    fn markers(&self, r: Rect, proj: &Projection) -> Vec<(usize, usize, Grip)> {
        self.joint_grips(r, proj, None)
    }

    // A hidden or off-screen marker still defines how its body may move.
    fn joint_grips(&self, r: Rect, proj: &Projection, only: Option<(usize, usize)>) -> Vec<(usize, usize, Grip)> {
        let mut v = vec![];
        for (i, p) in self.doc.parts.iter().enumerate() {
            if only.map_or_else(|| !self.in_scene(i), |(j, _)| j != i) {
                continue;
            }
            for (k, m) in p.spec.component.mates.iter().enumerate() {
                if m.disabled || only.map_or_else(
                    || m.is_internal() || m.info.hidden || !self.in_scene(m.target),
                    |(_, j)| j != k,
                ) {
                    continue;
                }
                if let Some(axis) = m.world_axis(&self.doc, i) {
                    if only.is_none() && !r.contains(project(r, proj, axis.p)) {
                        continue;
                    }
                    if let Some(plane) = m.info.plane {
                        let parent = self.doc.parts[m.target].spec.component.pose;
                        let u = parent.dir(plane.u);
                        let axes = [u, cross(axis.n, u), axis.n];
                        v.extend(Grip::planar(axis.p, axes, plane.turn.angle, r, proj)
                            .map(|g| (i, k, g)));
                        continue;
                    }
                    if let Some(ball) = m.info.ball {
                        let parent = self.doc.parts[m.target].spec.component.pose;
                        let axes = ball.axes.map(|a| parent.dir(a));
                        v.extend(Grip::rings(axis.p, axes, m.coordinates(), r, proj)
                            .map(|g| (i, k, g)));
                        continue;
                    }
                    let angle = m.info.rotation.map_or(m.value, |t| t.angle);
                    for mut g in
                        Grip::handles(axis, m.kind, if m.flip { -angle } else { angle }, r, proj)
                    {
                        if g.kind==Prismatic && let Some(slot)=m.info.slot {
                            let n=self.doc.parts[m.target].spec.component.pose.dir(slot);
                            g=Grip::new(Ref{p:axis.p,n},0.,Prismatic,r,proj);
                            g.paired=true;
                            g.tip=g.center+g.line.normalized()*96.;
                        }
                        v.push((i, k, g));
                    }
                }
            }
        }
        v
    }
    fn has_gizmos(&self) -> bool {
        self.placing()
            || self.assembly.placement.drag.is_some()
            || self.doc.parts.iter().any(|p| {
                p.spec
                    .component
                    .mates
                    .iter()
                    .any(|m| !m.info.hidden && !m.is_internal() && !m.disabled)
            })
    }
    pub(in crate::editor) fn handle_joint_scene(
        &mut self,
        ui: &Ui,
        res: &Response,
        r: Rect,
    ) -> bool {
        if !self.has_gizmos()
            || self.draft.is_some()
            || self.picking_plane
            || self.pull.is_some()
            || self.controls.picking()
            || self.assembly.picking.is_some()
        {
            return false;
        }
        let Some(proj) = self.scene_projection(r) else {
            return false;
        };
        if self.assembly.placement.edit.is_some()
            || self.assembly.editing.is_some()
            || self.assembly.drive.is_some()
            || self.assembly.joint_angle.is_some()
        {
            return false;
        }
        let pos = ui.input(|s| s.pointer.interact_pos());
        let mut just_created = None;
        if let Some(w) = &self.assembly.placement.wizard {
            if let Some(axis) = w.reference()
                && let Some(kind) = w.kind
                && kind.is_pair()
                && w.motion.plan(kind, None).is_ok()
                && let Some(p) = res.hover_pos()
                && let Some(grabbed) = Grip::at_pivot(axis, kind, r, &proj)
                    .into_iter()
                    .filter(|g| g.distance(p) <= 13.)
                    .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
            {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
                if ui.input(|s| s.pointer.primary_pressed()) {
                    let mut w = self.assembly.placement.wizard.take().unwrap();
                    if !self.create_placement(&mut w) {
                        self.assembly.placement.wizard = Some(w);
                        return true;
                    }
                    // If zero is outside the interval the new marker has already
                    // moved to the first reachable position. Keep the original grab.
                    just_created = self
                        .assembly
                        .placement
                        .active
                        .map(|(i, k)| (i, k, grabbed.kind, grabbed.channel));
                }
            }
            if self.placing() {
                self.wizard_scene(res, r, &proj);
                return res.clicked() || res.secondary_clicked();
            }
        }
        if let Some(mut drag) = self.assembly.placement.drag.take() {
            let (i, k) = (drag.i, drag.k);
            let stop = ui.input(|s| !s.pointer.primary_down());
            if !stop {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
            if ui.input(|s| s.key_pressed(Key::Escape)) {
                self.doc = *drag.original;
                self.camera = drag.camera;
                self.texture = None;
                self.message.clear();
                return true;
            }
            if let Some(p) = pos
                && p.distance(drag.last) > 0.1
            {
                let m = &drag.original.parts[i].spec.component.mates[k];
                let g = drag.grip;
                let delta = if g.kind == Revolute {
                    if p.distance(g.center) < 4. {
                        0.
                    } else {
                        let a = g.angle_at(p) - g.angle_at(drag.last);
                        a.sin().atan2(a.cos()).to_degrees() as f64
                    }
                } else if let Some(axis) = g.slide {
                    let travel = |at: Pos2| axis.travel(&drag.projection, g.line, at - drag.grab);
                    travel(p) - travel(drag.last)
                } else {
                    0.
                };
                drag.last = p;
                let step = if ui.input(|s| s.modifiers.shift) {
                    0.1
                } else {
                    1.
                };
                let (initial, limits) = g.reading(m);
                // Discard overshoot so reversing the mouse leaves the stop immediately.
                drag.value =
                    limits.clamp(drag.value + delta * step * if m.flip { -1. } else { 1. });
                let value = if !limits.at_stop(drag.value) && ui.input(|s| s.modifiers.ctrl) {
                    let s = if g.kind == Revolute { 15. } else { 1. };
                    limits.clamp((drag.value / s).round() * s)
                } else {
                    drag.value
                };
                // Keep tracking the pointer beyond a limit or within a snap
                // interval, but do not solve the same position again.
                if !stop && value == drag.applied {
                    self.assembly.placement.drag = Some(drag);
                    self.message.clear();
                    return true;
                }
                let (axis, coordinate) = if let Some(j) = g.channel {
                    (j, value)
                } else if let Some(lead) = m.info.screw
                    && g.kind == Revolute
                {
                    (0, lead.travel(value))
                } else {
                    (usize::from(g.paired && g.kind == Revolute), value)
                };
                // A failed step never replaces self.doc. The next pointer
                // event must still cross the obstruction from the safe side.
                let moved = drag.original.drag_axis(&self.doc, (i, k, axis), coordinate);
                match moved {
                    Ok(doc) => {
                        // An offset hinge changes the bounding box as it turns.
                        // Keep the pivot under the original grab just as for sliders.
                        self.camera = doc.motion_camera(drag.camera, &drag.projection, r);
                        self.doc = doc;
                        self.texture = None;
                        drag.applied = g.reading(&self.doc.parts[i].spec.component.mates[k]).0;
                        if (drag.applied - value).abs() > 1e-8 {
                            drag.value = drag.applied;
                        }
                        drag.changed = (initial - drag.applied).abs() > 1e-8;
                        self.message.clear();
                    }
                    Err(e) => {
                        // A passive joint can also reach a stop. Discard
                        // overshoot so reversing the cursor works at once.
                        drag.value = drag.applied;
                        self.message = e.to_string();
                    }
                }
                ui.ctx().request_repaint();
            }
            if stop {
                if drag.changed {
                    let final_doc = std::mem::replace(&mut self.doc, *drag.original);
                    self.change(final_doc);
                    self.assembly.placement.active = Some((i, k));
                } else {
                    self.doc = *drag.original;
                    self.camera = drag.camera;
                    self.texture = None;
                }
            } else {
                self.assembly.placement.drag = Some(drag);
            }
            return true;
        }
        self.assembly.placement.hover = None;
        let Some(pos) = res.hover_pos() else {
            return false;
        };
        let nearest = self
            .markers(r, &proj)
            .into_iter()
            .filter(|(i, k, g)| {
                just_created.map_or_else(
                    || g.distance(pos) <= 13.,
                    |id| id == (*i, *k, g.kind, g.channel),
                )
            })
            .min_by(|a, b| a.2.distance(pos).total_cmp(&b.2.distance(pos)));
        if let Some((i, k, grip)) = nearest {
            self.assembly.placement.hover = Some((i, k, grip.kind, grip.channel));
            let m = &self.doc.parts[i].spec.component.mates[k];
            if m.draggable() && !self.doc.grounded(i) {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
                if ui.input(|s| s.pointer.primary_pressed()) {
                    self.begin_joint_drag(i, k, grip, proj, pos);
                    return true;
                }
            }
            if res.clicked() {
                self.select_mate(i, k, false);
                return true;
            }
        } else if res.clicked() {
            self.assembly.placement.active = None;
        }
        false
    }
    pub(in crate::editor) fn paint_joints(&self, p: &Painter, r: Rect, playing: bool) {
        if !self.has_gizmos() {
            return;
        }
        let Some(proj) = self.scene_projection(r) else {
            return;
        };
        let state = &self.assembly.placement;
        if let Some(w) = &state.wizard
            && !playing
        {
            if let Some(axis) = w.reference() {
                let kind = w.kind.unwrap_or(Rigid);
                for g in Grip::at_pivot(axis, kind, r, &proj).into_iter() {
                    if g.channel.is_none()
                        && !g.paired
                        && kind != Prismatic
                        && g.line.length() > 0.005
                    {
                        let a = g.line.normalized() * 68.;
                        p.line_segment([g.center - a, g.center + a], Stroke::new(1.5, ACCENT));
                    }
                    g.draw(p, true, false);
                }
            } else if w.kind.is_some() {
                for q in &w.points {
                    let pt = project(r, &proj, q.at.p);
                    p.circle_filled(pt, 4., Color32::WHITE);
                    p.circle_stroke(pt, 3., Stroke::new(1.5, CYAN));
                }
                if let Some(s) = w.snap {
                    let at = project(r, &proj, s.at.p);
                    p.circle_filled(at, 6., ACCENT);
                    p.circle_stroke(at, 6., Stroke::new(2., Color32::WHITE));
                    label(p, at, s.label);
                }
            }
            return;
        }
        for (i, k, g) in self.markers(r, &proj) {
            let m = &self.doc.parts[i].spec.component.mates[k];
            let hover = state.hover == Some((i, k, g.kind, g.channel));
            let drag = state.drag.as_ref().is_some_and(|d| {
                d.i == i && d.k == k && d.grip.kind == g.kind && d.grip.channel == g.channel
            });
            g.draw(p, hover || state.active == Some((i, k)), drag);
            if drag || hover {
                if let Some(j) = g.channel {
                    let (value, limits) = g.reading(m);
                    let (name, unit) = if m.is_planar() {
                        (
                            ["Ход U", "Ход V", "Поворот N"][j],
                            if j == 2 { "°" } else { " мм" },
                        )
                    } else {
                        (["Поворот X", "Поворот Y", "Поворот Z"][j], "°")
                    };
                    let title = format!("{name}   {value:.2}{unit}{}", limits.hint(value, unit))
                        .replace('.', ",");
                    label(p, g.center + vec2(-66., -104.), &title);
                    continue;
                }
                if g.paired {
                    let (value, limits) = g.reading(m);
                    let (caption, suffix) = if g.kind == Revolute {
                        ("Угол", "°")
                    } else {
                        ("Ход", " мм")
                    };
                    let number = format!("{value:.2}").replace('.', ",");
                    let stop = limits.hint(value, suffix);
                    let hint = if g.slide.is_some_and(|s| s.end_on) {
                        " · тяните вверх или вниз"
                    } else {
                        ""
                    };
                    let y = if g.line.y < 0. { 82. } else { -60. };
                    let title = if let Some(lead) = m.info.screw {
                        format!(
                            "{:.2} мм  ·  {:.2}°  ·  шаг {} мм/об{stop}{hint}",
                            m.value,
                            m.coordinates()[1],
                            lead.pitch
                        )
                        .replace('.', ",")
                    } else {
                        format!("{caption}  {number}{suffix}{stop}{hint}")
                    };
                    label(p, g.center + vec2(0., y), &title);
                    continue;
                }
                if let Some(slide) = g.slide {
                    // Leave the arrowhead and the cursor unobstructed.
                    let above = if g.line.normalized().y < -0.3 {
                        70.
                    } else {
                        -32.
                    };
                    let hint = if slide.end_on {
                        "  ·  тяните вверх или вниз"
                    } else {
                        ""
                    };
                    let mm = format!("{:.2}", m.value).replace('.', ",");
                    let stop = m.info.limits.hint(m.value, " мм");
                    label(
                        p,
                        g.center + vec2(0., above),
                        &format!("Ход  {mm} мм{stop}{hint}"),
                    );
                    continue;
                }
                let value = m
                    .kind
                    .unit()
                    .map(|u| {
                        format!(
                            "  {}{u}{}",
                            format!("{:.2}", m.value).replace('.', ","),
                            m.info.limits.hint(m.value, u)
                        )
                    })
                    .unwrap_or_default();
                label(
                    p,
                    g.center + vec2(0., -33.),
                    &format!("{}{value}", m.tree_name(k)),
                );
            }
        }
    }
}

#[cfg(test)]
impl Editor {
    pub(in crate::editor) fn test_cylinder_handles(
        &self,
        r: Rect,
        target_angle: f32,
    ) -> Option<(Pos2, Pos2, Pos2, Pos2)> {
        let proj = self.scene_projection(r)?;
        let grips = if let Some(w) = &self.assembly.placement.wizard {
            Grip::handles(w.reference()?, w.kind?, 0., r, &proj).collect::<Vec<_>>()
        } else {
            self.markers(r, &proj)
                .into_iter()
                .map(|(_, _, g)| g)
                .collect()
        };
        let arrow = grips.iter().find(|g| g.paired && g.kind == Prismatic)?;
        let flag = grips.iter().find(|g| g.paired && g.kind == Revolute)?;
        assert!(flag.center.distance(arrow.center) < 0.001);
        let t = target_angle.to_radians();
        let dir = flag.u * t.cos() + flag.v * t.sin();
        Some((
            arrow.tip,
            flag.tip,
            flag.center,
            flag.center + dir.normalized() * 66.,
        ))
    }
    pub(in crate::editor) fn test_joint_handle(&self, r: Rect) -> Option<(Pos2, Pos2)> {
        let proj = self.scene_projection(r)?;
        let g = if let Some(w) = &self.assembly.placement.wizard {
            Grip::new(w.reference()?, 0., w.kind?, r, &proj)
        } else {
            self.markers(r, &proj).into_iter().next()?.2
        };
        Some((
            g.tip,
            if g.slide.is_some() {
                g.center
            } else {
                g.center + g.v * 84.
            },
        ))
    }
}

#[cfg(test)]
#[test]
fn placed_component_moves_as_one_about_an_offset_axis() -> Result<()> {
    let d = &Editor::test_manipulator()?;
    let group = d.component_set(12);
    assert_eq!(group, vec![11, 12, 13, 14, 15]);
    let axis = Ref {
        p: [22., -18., 400.],
        n: BASIS[2],
    };
    let w = Wizard {
        members: vec![12, 0],
        kind: Some(Revolute),
        pivot: Some(axis),
        ..Default::default()
    };
    let (mut joined, i, k) = d.add_placed(&w)?;
    joined.sync_build(d);
    joined.check_build()?;
    for j in 0..d.parts.len() {
        assert!(d.parts[j].spec.component.pose == joined.parts[j].spec.component.pose);
    }
    let quarter = joined.with_joint_value(i, k, 90.)?;
    for j in 0..d.parts.len() {
        let mut p = d.parts[j].spec.component.pose;
        if group.contains(&j) {
            p.rotate(axis.n, std::f64::consts::FRAC_PI_2, axis.p);
        }
        let q = quarter.parts[j].spec.component.pose;
        assert!(length(sub(q.t, p.t)) < 1e-6 && length(sub(q.r[0], p.r[0])) < 1e-6);
    }
    let mut restored = File::restore(serde_json::from_slice(&quarter.bytes()?)?)?;
    restored.drop_tree_mates(&quarter, &[(i, k)])?;
    restored.solve()?;
    restored.check_build()?;
    assert!(
        restored
            .parts
            .iter()
            .all(|p| p.spec.component.mates.is_empty())
    );
    Ok(())
}

#[cfg(test)]
#[test]
fn placed_slide_axes_project_and_reverse_in_orthogonal_and_perspective_views() {
    let r = Rect::from_min_size(pos2(80., 70.), vec2(920., 680.));
    for lens in [view::Lens::Parallel, view::Lens::Perspective] {
        let proj = Projection::new(
            Camera {
                lens,
                ..Default::default()
            },
            r.size().into(),
            [-80.; 3],
            [80.; 3],
        );
        for n in [BASIS[0], BASIS[1], BASIS[2], unit([1., -2., 3.])] {
            let axis = Ref {
                p: [-20., 11., 22.],
                n,
            };
            let g = Grip::new(axis, 0., Prismatic, r, &proj);
            let slide = g.slide.unwrap();
            for s in [-35., 0., 30.] {
                let v = project(r, &proj, add(axis.p, mul(n, s))) - g.center;
                let travel = slide.travel(&proj, g.line, v + g.line.normalized().rot90() * 23.);
                assert!((travel - s).abs() < 1e-3, "{travel} != {s}");
            }
        }
    }
    let proj = Projection::new(
        Camera {
            yaw: 0.,
            tilt: 0.,
            ..Default::default()
        },
        r.size().into(),
        [-80.; 3],
        [80.; 3],
    );
    for sign in [1., -1.] {
        let g = Grip::new(
            Ref {
                p: [0.; 3],
                n: mul(BASIS[2], sign),
            },
            20.,
            Prismatic,
            r,
            &proj,
        );
        let slide = g.slide.unwrap();
        assert!(slide.end_on);
        let shift = slide.travel(&proj, g.line, vec2(10., -proj.scale * 3.));
        assert!((shift - 3. * sign).abs() < 1e-5);
    }
}

#[cfg(test)]
#[test]
fn joint_limits_nonzero_start_invalid_edit_and_multiple_turns() -> Result<()> {
    for kind in [Prismatic, Revolute] {
        let d = Editor::test_manipulator()?;
        let limits = Limits {
            min: Some(10.),
            max: Some(725.),
        };
        let w = Wizard {
            members: vec![12, 0],
            kind: Some(kind),
            pivot: Some(Ref {
                p: [22., -18., 400.],
                n: BASIS[2],
            }),
            motion: Motion::with_ranges([limits, Default::default()]),
            ..Default::default()
        };
        let (joined, i, k) = d.add_placed(&w)?;
        assert_eq!(joined.parts[i].spec.component.mates[k].value, 10.);
        let invalid = Limits {
            min: Some(36.),
            max: Some(35.),
        };
        assert!(
            joined
                .with_joint_parameters(i, k, 22., Some(invalid), None)
                .is_err()
        );
        assert!(joined.with_joint_value(i, k, f64::INFINITY).is_err());
        let next = joined.with_joint_value(i, k, 800.)?;
        assert_eq!(next.parts[i].spec.component.mates[k].value, 725.);
        let reset = next.with_joint_value(i, k, -100.)?;
        for j in d.component_set(12) {
            assert!(reset.parts[j].spec.component.pose == joined.parts[j].spec.component.pose);
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn placed_cylinder_handles_stay_separate() {
    let r = Rect::from_min_size(pos2(0., 0.), vec2(920., 680.));
    for lens in [view::Lens::Parallel, view::Lens::Perspective] {
        let proj = Projection::new(
            Camera {
                yaw: 0.,
                tilt: 0.,
                lens,
                ..Default::default()
            },
            r.size().into(),
            [-80.; 3],
            [80.; 3],
        );
        for n in [BASIS[0], BASIS[1], BASIS[2], unit([1., -2., 3.])] {
            for a in (0..360).step_by(5) {
                let mut handles =
                    Grip::handles(Ref { n, p: [0.; 3] }, Cylindrical, a as f64, r, &proj);
                let arrow = handles.next().unwrap();
                let flag = handles.next().unwrap();
                assert!(
                    arrow.kind == Prismatic && flag.kind == Revolute && handles.next().is_none()
                );
                assert!(arrow.distance(flag.tip) > 13. && flag.distance(arrow.shaft_start()) > 13.);
                assert!(arrow.distance(arrow.tip) < 0.001 && flag.distance(flag.tip) < 0.001);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn placed_cylinder_off_axis_group_follows_both_coordinates() -> Result<()> {
    let d = Editor::test_manipulator()?;
    let group = d.component_set(12);
    let pivot = Ref {
        p: [22., -18., 400.],
        n: unit([2., -3., 1.]),
    };
    let angular = Limits {
        min: None,
        max: Some(390.),
    };
    let wizard = Wizard {
        members: vec![12, 0],
        kind: Some(Cylindrical),
        pivot: Some(pivot),
        flip: true,
        motion: Motion::with_ranges([
            Limits {
                min: Some(5.),
                max: None,
            },
            angular,
        ]),
        ..Default::default()
    };
    let (mut joined, i, k) = d.add_placed(&wizard)?;
    joined.sync_build(&d);
    let rotated = joined.with_joint_parameters(
        i,
        k,
        5.,
        None,
        Some(Rotation {
            angle: 480.,
            limits: angular,
        }),
    )?;
    let q = rotated.with_joint_value(i, k, 19.)?;
    let restored = File::restore(serde_json::from_slice(&q.bytes()?)?)?;
    let mate = &restored.parts[i].spec.component.mates[k];
    assert_eq!(mate.info.rotation.unwrap().angle, 390.);
    assert_eq!(mate.value, 19.);
    let axis = mate.world_axis(&restored, i).unwrap();
    assert!(length(sub(axis.p, sub(pivot.p, mul(pivot.n, 19.)))) < 1e-6);
    for j in 0..d.parts.len() {
        let mut want = d.parts[j].spec.component.pose;
        if group.contains(&j) {
            want.rotate(pivot.n, (-30f64).to_radians(), pivot.p);
            want.t = sub(want.t, mul(pivot.n, 19.));
        }
        let got = restored.parts[j].spec.component.pose;
        for (a, b) in got.frame().into_iter().zip(want.frame()) {
            assert!(length(sub(a, b)) < 1e-6);
        }
    }
    let mut broken = serde_json::from_slice::<serde_json::Value>(&q.bytes()?)?;
    broken["profiles"][i]["component"]["mates"][k]["info"]["rotation"] = serde_json::Value::Null;
    assert!(File::restore(serde_json::from_value(broken)?).is_err());
    Ok(())
}

#[test]
fn drive_retyping_retains_pose_and_shared_stops() -> Result<()> {
    let d = File::load(&home::sample_path("cylindrical.sldrcad"))?;
    let m = &d.parts[1].spec.component.mates[0];
    let pose = d.parts[1].spec.component.pose;
    for kind in PLACED_KINDS {
        let candidate = m.retyped(kind, d.parts[m.target].spec.component.pose);
        if kind == Revolute {
            assert_eq!(candidate.value, 24.);
            assert_eq!(candidate.info.limits, m.info.rotation.unwrap().limits);
        } else if kind == Prismatic {
            assert_eq!(candidate.value, 3.5);
            assert_eq!(candidate.info.limits, m.info.limits);
        }
        let plan = Motion::new(&candidate, false).plan(kind, Some(&candidate))?;
        let out = d.revise_placed(1, 0, candidate, plan)?;
        let q = out.parts[1].spec.component.pose;
        assert!(length(sub(q.t, pose.t)) < 1e-6);
        for i in 0..3 {
            assert!(length(sub(q.r[i], pose.r[i])) < 1e-6);
        }
        assert_eq!(out.parts[1].spec.component.mates.len(), 1);
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn planar_follows_tilted_support_and_keeps_the_moving_pivot() -> Result<()> {
    let d = File::load(&home::sample_path("cylindrical.sldrcad"))?;
    let original = &d.parts[1].spec.component.mates[0];
    let mut support = Pose::default();
    support.rotate(unit([3., 1., -2.]), 0.9, [12., -4., 42.]);
    let mut m = original.retyped(Planar, support);
    let mount = m.info.mount.clone().unwrap();
    let rest = support.compose(m.relative);
    let [u, v, n] = planar::axes(support.dir(mount.normal));
    let point = support.point(mount.point);
    let mut want = rest;
    want.rotate(n, 54f64.to_radians(), point);
    let offset = add(mul(u, -13.), mul(v, 21.));
    want.t = add(want.t, offset);
    m.value = -13.;
    let plane = m.info.plane.as_mut().unwrap();
    plane.v = 21.;
    plane.turn.angle = 54.;
    m.check_limits()?;
    let placed = mount.apply(&m);
    let got = support.compose(placed);
    for (a, b) in want.frame().into_iter().zip(got.frame()) {
        assert!(length(sub(a, b)) < 1e-6);
    }
    let moved = add(point, offset);
    let pivot_in_body = rest.r.map(|a| dot(a, sub(point, rest.t)));
    assert!(length(sub(got.point(pivot_in_body), moved)) < 1e-6);
    assert!(dot(sub(moved, point), n).abs() < 1e-7);
    support.rotate(BASIS[1], 0.43, [7., 8., 9.]);
    for kind in PLACED_KINDS {
        let next = m.retyped(kind, support);
        let axis = next.info.mount.as_ref().unwrap();
        let relative = axis.apply(&next);
        for (a, b) in relative.frame().into_iter().zip(placed.frame()) {
            assert!(length(sub(a, b)) < 1e-6);
        }
        if kind != Planar {
            assert!(length(sub(relative.point(pivot_in_body), axis.point)) < 1e-6);
        }
    }
    m.info.plane.as_mut().unwrap().u = mount.normal;
    assert!(m.check_limits().is_err());
    Ok(())
}

#[cfg(test)]
#[test]
fn spherical_follows_support_and_retyping_preserves_current_pose() -> Result<()> {
    let d = File::load(&home::sample_path("cylindrical.sldrcad"))?;
    let old = &d.parts[1].spec.component.mates[0];
    let mut support = Pose::default();
    support.rotate(unit([1., -2., 3.]), 0.82, [21., 32., -9.]);
    let mut m = old.retyped(Spherical, support);
    let pivot = m.info.mount.as_ref().unwrap().point;
    let rest = m.relative;
    let ball = m.info.ball.unwrap();
    let world = support.point(pivot);
    for j in 0..3 {
        assert!(length(sub(support.dir(ball.axes[j]), BASIS[j])) < 1e-8);
    }
    m.value = -18.;
    m.info.ball.as_mut().unwrap().y.angle = 22.;
    m.info.ball.as_mut().unwrap().z.angle = 395.;
    m.check_limits()?;
    let mut expected = support.compose(rest);
    for (a, v) in BASIS.into_iter().zip(m.coordinates()) {
        expected.rotate(a, v.to_radians(), world);
    }
    let posed = m.info.mount.as_ref().unwrap().apply(&m);
    let got = support.compose(posed);
    for (a, b) in expected.frame().into_iter().zip(got.frame()) {
        assert!(length(sub(a, b)) < 1e-6);
    }
    for kind in PLACED_KINDS {
        let next = m.retyped(kind, support);
        let q = next.info.mount.as_ref().unwrap().apply(&next);
        for (a, b) in q.frame().into_iter().zip(posed.frame()) {
            assert!(length(sub(a, b)) < 1e-6);
        }
    }
    m.info.ball.as_mut().unwrap().axes[1] = ball.axes[0];
    assert!(m.check_limits().is_err());
    Ok(())
}

// Manual CPU timings, excluding window events and the texture upload.
// Run in release mode with --ignored joint_frame_benchmark --nocapture.
#[cfg(test)]
#[test]
#[ignore = "manual release timing"]
fn joint_frame_benchmark() -> Result<()> {
    let mut simple = Document::default();
    for x in [0., 12.] {
        let p = Profile {
            tool: Tool::Rect,
            points: vec![[x, 0.], [x + 10., 10.]],
            depth: 10.,
            model_id: simple.parts.len() as u64 + 1,
            ..Default::default()
        };
        simple.parts.push(Rc::new(p.make()?));
    }
    for (name, d, moving, pivot) in [
        ("boxes", simple, 1, [10., 5., 0.]),
        ("robot", Editor::test_manipulator()?, 12, [22., -18., 400.]),
    ] {
        let w = Wizard {
            members: vec![moving, 0],
            kind: Some(Revolute),
            pivot: Some(Ref {
                p: pivot,
                n: BASIS[2],
            }),
            ..Default::default()
        };
        let (mut joined, i, k) = d.add_placed(&w)?;
        joined.sync_build(&d);
        let mut times = Vec::with_capacity(13);
        for j in 0..15 {
            let start = std::time::Instant::now();
            let posed = joined.with_joint_value(i, k, 3. * (j + 1) as f64)?;
            let solve = start.elapsed().as_secs_f64() * 1000.;
            let parts: Vec<_> = posed
                .parts
                .iter()
                .enumerate()
                .map(|(row, p)| (&p.mesh, row == i))
                .collect();
            let cam = Camera {
                zoom: 1.14,
                ..Default::default()
            };
            let (size, cam) = motion_frame(
                Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)),
                false,
                cam,
            );
            std::hint::black_box(view::scene_finished(
                &parts,
                cam,
                size,
                None,
                None,
                None,
                &[],
            ));
            let total = start.elapsed().as_secs_f64() * 1000.;
            // Exclude the two warm-up frames.
            if j > 1 {
                times.push([solve, total - solve, total]);
            }
        }
        let median = [0, 1, 2].map(|idx| {
            times.sort_by(|a, b| a[idx].total_cmp(&b[idx]));
            times[times.len() / 2][idx]
        });
        println!(
            "BENCH {name} solve={:.3} raster={:.3} total={:.3} ms",
            median[0], median[1], median[2]
        );
    }
    Ok(())
}
