//! A signed angular sweep uses the same profile references, result selection,
//! preview and history as a linear sweep. Axis coordinates precede Book::placed.
use super::*;
use kernel::api::record::{Plane, Region2, Vec3};
use solidcraft_engine::kernel;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Revolution {
    angle: f64,
    axis: Option<Axis>,
}
impl Default for Revolution {
    fn default() -> Self {
        Self {
            angle: 90.,
            axis: None,
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Axis {
    label: String,
    ends: [Pt; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    line: Option<String>,
}

impl Params {
    pub(in crate::editor) fn angle(&self) -> Option<f64> {
        self.revolution.as_ref().map(|t| t.angle)
    }
    pub(in crate::editor) fn is_revolve(&self) -> bool {
        self.revolution.is_some()
    }
}

impl Profile {
    pub(in crate::editor) fn has_revolution(&self) -> bool {
        self.pull.as_ref().is_some_and(Params::is_revolve)
            || self
                .features
                .iter()
                .any(|f| f.pull.as_ref().is_some_and(Params::is_revolve))
    }
}

impl Revolution {
    pub(super) fn validate(&self) -> Result<()> {
        if self.axis.is_none() {
            return Err("Выберите ось вращения".into());
        }
        if !self.angle.is_finite()
            || self.angle.abs().to_radians() < 1e-6
            || self.angle.abs() > 360.
        {
            return Err("Задайте ненулевой угол от −360° до 360°".into());
        }
        Ok(())
    }

    pub(in crate::editor) fn build(
        &self,
        plane: &str,
        regions: &[Region2],
        sk: &sketch::Sketch,
    ) -> Result<(solidarcad_step::Body, f64)> {
        self.validate()?;
        let axis = self.axis.as_ref().unwrap();
        let [a, b] = if let Some(id) = &axis.line {
            let curve = sk
                .curves
                .iter()
                .find(|c| &c.id == id)
                .ok_or("Ребро оси удалено из эскиза")?;
            let sketch::CurveKind::Line { a, b } = curve.kind else {
                return Err("Выберите прямое ребро эскиза".into());
            };
            let (a, b) = (
                sk.point(a).ok_or("Нет начала оси")?,
                sk.point(b).ok_or("Нет конца оси")?,
            );
            [[a.x, a.y], [b.x, b.y]]
        } else {
            axis.ends
        };
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let length = x.hypot(y);
        if !length.is_finite() || length < 1e-8 || !a.iter().all(|v| v.is_finite()) {
            return Err("Невозможно определить направление оси".into());
        }
        let plane = match plane {
            "XY" => Plane::XY,
            "YZ" => Plane::YZ,
            "XZ" => Plane {
                origin: Vec3::ZERO,
                x: Vec3::X,
                y: Vec3::Z,
            },
            _ => return Err("Неизвестная плоскость эскиза".into()),
        };
        // The kernel takes a signed angle towards the sketch normal,
        // irrespective of the selected line direction. Convert the right-hand
        // angle used by the 3D handle to that convention.
        let [region] = regions else {
            return Err("Выберите один связный профиль вращения".into());
        };
        let side = region
            .outer
            .segs
            .iter()
            .flat_map(|s| s.polyline(0.01))
            .map(|p| x * (p.y - a[1]) - y * (p.x - a[0]))
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .ok_or("Пустой профиль")?;
        let sign = if side < 0. { -1. } else { 1. };
        let bodies = kernel::revolve_whole(
            &plane,
            regions,
            cad_values::Vec2::new(a[0], a[1]),
            cad_values::Vec2::new(x / length, y / length),
            sign * self.angle.to_radians(),
        )
        .map_err(|_| "Проверьте контур. Ось не должна пересекать его внутреннюю область")?;
        let [body] = bodies.as_slice() else {
            return Err("Выберите один связный профиль вращения".into());
        };
        let (body, _) = solidarcad_step::Body::from_record(body.try_record()?, true)?;
        let volume = body.volume(1e-9)?;
        if !volume.is_finite() || volume <= 0. {
            return Err("У тела вращения нет объёма".into());
        }
        Ok((body, volume))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Sketch,
    Datum,
    Body,
    Local,
}
struct Candidate {
    axis: Axis,
    world: [V3; 2],
    kind: Kind,
}

#[derive(Default)]
pub(super) struct Interaction {
    axes: Vec<Candidate>,
    ready: bool,
    pub(super) grip: Option<Drag>,
    #[cfg(test)]
    pub(super) sample: Option<Pos2>,
}

fn length(v: V3) -> f64 {
    dot(v, v).sqrt()
}
fn along(o: V3, d: V3, t: f64) -> V3 {
    std::array::from_fn(|i| o[i] + t * d[i])
}
fn unit(v: V3) -> V3 {
    let n = length(v);
    v.map(|x| x / n)
}

impl Command {
    pub(in crate::editor) fn is_revolve(&self) -> bool {
        self.input.params.is_revolve()
    }
    pub(super) fn needs_axis(&self) -> bool {
        self.input
            .params
            .revolution
            .as_ref()
            .is_some_and(|t| t.axis.is_none())
    }
    pub(super) fn after_contours(&mut self) {
        if self.is_revolve() {
            self.pick = if !self.input.selected.is_empty() && self.needs_axis() {
                Pick::Axis
            } else {
                Pick::Contours
            };
        }
    }

    fn project_axis(&self, ends: [Pt; 2]) -> [V3; 2] {
        let book = self.source.book.as_ref().unwrap();
        ends.map(|q| {
            let [x, y] = book.placed(q);
            point(self.frame, x, y, 0.)
        })
    }

    // Only accept lines contained in the profile plane. Projecting an arbitrary
    // skew edge onto it would silently build a different part.
    fn local_axis(&self, world: [V3; 2]) -> Option<[Pt; 2]> {
        let b = self.source.book.as_ref()?;
        let [o, u, v] = [[0., 0.], [1., 0.], [0., 1.]].map(|q| b.placed(q));
        let ds = world.map(|q| minus(q, self.frame[3]));
        if ds.iter().any(|&d| dot(d, self.frame[2]).abs() > 1e-6)
            || length(minus(world[1], world[0])) < 1e-8
        {
            return None;
        }
        Some(ds.map(|d| {
            let x = dot(d, self.frame[0]) - o[0];
            let y = dot(d, self.frame[1]) - o[1];
            [
                x * (u[0] - o[0]) + y * (u[1] - o[1]),
                x * (v[0] - o[0]) + y * (v[1] - o[1]),
            ]
        }))
    }

    pub(super) fn ensure_axes(&mut self, doc: &Document) {
        if !self.is_revolve() || self.spin.ready {
            return;
        }
        self.spin.ready = true;
        let b = self.source.book.as_ref().unwrap();
        for (i, (id, a, b)) in b
            .straight_edges()
            .unwrap_or_default()
            .into_iter()
            .enumerate()
        {
            let world = self.project_axis([a, b]);
            if length(minus(world[1], world[0])) < 1e-8 {
                continue;
            }
            let axis = Axis {
                label: format!("Ребро эскиза {}", i + 1),
                ends: [a, b],
                line: Some(id),
            };
            self.spin.axes.push(Candidate {
                axis,
                world,
                kind: Kind::Sketch,
            });
        }
        let (lo, hi) = self.bounds;
        let center = std::array::from_fn(|i| (lo[i] + hi[i]) as f64 * 0.5);
        let span = length(std::array::from_fn(|i| (hi[i] - lo[i]) as f64)).max(1.);
        for (name, o, d) in doc.datum_axes() {
            if length(d) < 1e-8 {
                continue;
            }
            let d = unit(d);
            let mid = along(o, d, dot(minus(center, o), d));
            let world = [-0.65, 0.65].map(|f| along(mid, d, span * f));
            if let Some(ends) = self.local_axis(world) {
                let axis = Axis {
                    label: name.to_owned(),
                    ends,
                    line: None,
                };
                self.spin.axes.push(Candidate {
                    axis,
                    world,
                    kind: Kind::Datum,
                });
            }
        }
        for (k, part) in doc.finished_parts() {
            if doc.user_hidden(k) {
                continue;
            }
            for (i, edge) in part.mesh.edges.iter().enumerate() {
                if edge.len() < 2 || !part.mesh.edge_pickable(i) {
                    continue;
                }
                let world = [edge[0], edge[edge.len() - 1]].map(|p| [p.x, p.y, p.z]);
                let Some(ends) = self.local_axis(world) else {
                    continue;
                };
                let d = unit(minus(world[1], world[0]));
                if edge.iter().any(|q| {
                    let v = minus([q.x, q.y, q.z], world[0]);
                    length(along(v, d, -dot(v, d))) > 1e-6
                }) {
                    continue;
                }
                let axis = Axis {
                    label: format!("{} · ребро {}", doc.name(k), i + 1),
                    ends,
                    line: None,
                };
                self.spin.axes.push(Candidate {
                    axis,
                    world,
                    kind: Kind::Body,
                });
            }
        }
        for (name, d) in [("Ось X эскиза", [span, 0.]), ("Ось Y эскиза", [0., span])]
        {
            let ends = [[-d[0], -d[1]], d];
            let axis = Axis {
                label: name.into(),
                ends,
                line: None,
            };
            self.spin.axes.push(Candidate {
                axis,
                world: self.project_axis(ends),
                kind: Kind::Local,
            });
        }
    }
    fn choose_axis(&mut self, i: Option<usize>) {
        self.input.params.revolution.as_mut().unwrap().axis =
            i.map(|i| self.spin.axes[i].axis.clone());
        self.after_contours();
        self.spin.grip = None;
    }
}

impl Command {
    pub(super) fn turn_settings(&mut self, ui: &mut Ui) {
        use crate::editor::settings::{field, measure};
        let h = ui.spacing().interact_size.y;
        let t = self.input.params.revolution.as_mut().unwrap();
        field(ui, "Угол", |ui| {
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width() - h - 6., h), Sense::hover());
            let (button, response) = ui.allocate_exact_size(Vec2::splat(h), Sense::click());
            let hot = response.hovered() || t.angle < 0.;
            let color = if hot { BLUE } else { ui.colors().ink };
            ui.painter().rect(
                button,
                5.,
                if hot { ui.colors().active } else { ui.colors().panel },
                Stroke::new(1., if hot { BLUE } else { ui.colors().line }),
                StrokeKind::Inside,
            );
            for s in [-1., 1.] {
                let v = vec2(0., s * 7.);
                ui.painter().arrow(
                    button.center() + vec2(-3.5 * s, 0.) - v,
                    2. * v,
                    Stroke::new(1.4, color),
                );
            }
            if response
                .on_hover_text("Сменить направление вращения")
                .clicked()
            {
                t.angle = -t.angle;
            }
            measure(ui, r, &mut t.angle, true, "°", 1., -360. ..=360.);
        });
        field(ui, "Поворот", |ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let w = (ui.available_width() - 9.) / 4.;
            for a in [90., 180., 270., 360.] {
                if ui
                    .add_sized(
                        [w, h - 3.],
                        Button::new(format!("{a}°")).selected(t.angle.abs() == a),
                    )
                    .clicked()
                {
                    t.angle = a.copysign(t.angle);
                }
            }
        });
    }

    pub(super) fn axis_picker(&mut self, ui: &mut Ui) {
        use crate::editor::settings::field;
        let h = ui.spacing().interact_size.y;
        let selected = self.input.params.revolution.as_ref().unwrap().axis.as_ref();
        let mut pick = None;
        let ready = !self.input.selected.is_empty();
        field(ui, "Ось", |ui| {
            ui.add_enabled_ui(ready, |ui| {
                let w = ui.available_width() - if selected.is_some() { h + 6. } else { 0. };
                let title = selected.map_or("Выбрать ось", |a| &a.label);
                let menu = ComboBox::from_id_salt("revolve-axis")
                    .width(w)
                    .truncate()
                    .selected_text(RichText::new(title).color(ui.colors().accent))
                    .show_ui(ui, |ui| {
                        let mut prev = None;
                        for (i, c) in self.spin.axes.iter().enumerate() {
                            if prev != Some(c.kind) {
                                prev = Some(c.kind);
                                ui.weak(match c.kind {
                                    Kind::Sketch => "Эскиз",
                                    Kind::Datum => "Вспомогательные оси",
                                    Kind::Body => "Тела и компоненты",
                                    Kind::Local => "Координаты эскиза",
                                });
                            }
                            if ui
                                .selectable_label(selected == Some(&c.axis), &c.axis.label)
                                .clicked()
                            {
                                pick = Some(Some(i))
                            }
                        }
                    });
                if menu.response.clicked() {
                    self.pick = Pick::Axis
                }
                if selected.is_some()
                    && ui
                        .add_sized([h, h], Button::new("×"))
                        .on_hover_text("Снять выбор оси")
                        .clicked()
                {
                    pick = Some(None)
                }
            });
        });
        if let Some(i) = pick {
            self.choose_axis(i)
        }
        if self.pick == Pick::Axis {
            ui.label(
                RichText::new("Укажите прямое ребро или ось в плоскости эскиза.").color(ui.colors().muted),
            );
        }
    }

    pub(super) fn pick_axis(
        &mut self,
        ui: &Ui,
        p: &Painter,
        res: &Response,
        screen: impl Fn(V3) -> Pos2,
    ) {
        let mut best = None;
        let mut dist = 10.;
        for (i, c) in self.spin.axes.iter().enumerate() {
            if c.kind == Kind::Local {
                continue;
            }
            let [a, b] = c.world.map(&screen);
            let d = b - a;
            if d.length_sq() < 1. {
                continue;
            }
            if let Some(pos) = res.hover_pos() {
                let t = ((pos - a).dot(d) / d.length_sq()).clamp(0., 1.);
                let distance = (a + t * d).distance(pos);
                if distance < dist {
                    best = Some(i);
                    dist = distance
                }
            }
            match c.kind {
                Kind::Datum => p.extend(Shape::dashed_line(
                    &[a, b],
                    (2., Color32::from_rgb(225, 133, 18)),
                    9.,
                    4.,
                )),
                Kind::Sketch => {
                    p.line_segment([a, b], (2.4, BLUE));
                }
                _ => {
                    p.line_segment([a, b], (1.6, BLUE.linear_multiply(0.7)));
                }
            }
            #[cfg(test)]
            if i == 0 {
                self.spin.sample = Some(a + d * 0.5)
            }
        }
        if let Some(i) = best {
            let segment = self.spin.axes[i].world.map(screen);
            p.line_segment(segment, (4., Color32::from_rgb(246, 140, 20)));
            for q in segment {
                p.circle(q, 4., WHITE, (2., BLUE));
            }
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if res.clicked() {
                self.choose_axis(Some(i));
                ui.ctx().request_repaint();
            }
        }
    }
}

pub(super) struct Drag {
    last: f64,
    angle: f64,
}
pub(super) struct Orbit {
    center: V3,
    radial: V3,
    tangent: V3,
    axis: [V3; 2],
}
impl Orbit {
    pub(super) fn turn_pose(&self, degrees: f64) -> Pose {
        let mut pose = Pose::default();
        pose.rotate(
            unit(minus(self.axis[1], self.axis[0])),
            degrees.to_radians(),
            self.center,
        );
        pose
    }
    fn at(&self, degrees: f64) -> V3 {
        let (s, c) = degrees.to_radians().sin_cos();
        along(along(self.center, self.radial, c), self.tangent, s)
    }
    pub(super) fn extend(&self, lo: &mut [f32; 3], hi: &mut [f32; 3]) {
        // Fit the whole turn once. A varying bounding box makes the handle
        // move under the pointer as the preview grows.
        for i in 0..3 {
            let r = self.radial[i].hypot(self.tangent[i]);
            lo[i] = lo[i].min((self.axis[0][i].min(self.axis[1][i]) - r) as f32);
            hi[i] = hi[i].max((self.axis[0][i].max(self.axis[1][i]) + r) as f32);
        }
    }
}

impl Command {
    pub(super) fn orbit(&self) -> Option<Orbit> {
        let axis = self.input.params.revolution.as_ref()?.axis.as_ref()?;
        let [a, b] = self
            .spin
            .axes
            .iter()
            .find(|c| axis.line.is_some() && axis.line == c.axis.line)
            .map_or_else(|| self.project_axis(axis.ends), |c| c.world);
        if length(minus(b, a)) < 1e-8 {
            return None;
        }
        let dir = unit(minus(b, a));
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut radial = [0.; 3];
        for &idx in &self.input.selected {
            for &[x, y] in self.paths[idx].iter().flatten() {
                let q = minus(point(self.frame, x, y, 0.), a);
                let h = dot(dir, q);
                low = low.min(h);
                high = high.max(h);
                let v = along(q, dir, -h);
                if dot(v, v) > dot(radial, radial) {
                    radial = v
                }
            }
        }
        let radius = length(radial);
        if radius < 1e-8 {
            return None;
        }
        let radial = radial.map(|x| x * 1.12);
        let tangent = std::array::from_fn(|i| {
            let j = (i + 1) % 3;
            let k = (i + 2) % 3;
            dir[j] * radial[k] - dir[k] * radial[j]
        });
        let pad = (high - low).max(radius) * 0.16;
        Some(Orbit {
            center: along(a, dir, (high + low) * 0.5),
            radial,
            tangent,
            axis: [along(a, dir, low - pad), along(a, dir, high + pad)],
        })
    }

    pub(super) fn turn_handle(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        r: Rect,
        proj: view::Projection,
        orbit: &Orbit,
    ) {
        let project = |q: V3| {
            let [x, y, _] = proj.point(q.map(|v| v as f32));
            r.min + vec2(x, y)
        };
        let axis = orbit.axis.map(project);
        let orange = Color32::from_rgb(240, 139, 17);
        p.line_segment(axis, (3.5, WHITE));
        p.extend(Shape::dashed_line(&axis, Stroke::new(2., orange), 10., 4.));
        for q in axis {
            p.circle(q, 3., orange, (1.5, WHITE));
        }
        let center = project(orbit.center);
        let u = project(orbit.at(0.)) - center;
        let v = project(orbit.at(90.)) - center;
        let det = u.x * v.y - u.y * v.x;
        let size = u.length().max(v.length());
        let flat = det.abs() < size * size * 0.16 || size < 35.;
        // In a view normal to the sketch the orbit projects to a line.
        // Fall back to a circular screen dial rather than losing all leverage.
        let radius = size.clamp(48., (r.height().min(r.width()) * 0.31).max(48.));
        let at = |deg: f64| {
            if flat {
                let (s, c) = deg.to_radians().sin_cos();
                center + vec2(c as f32, -s as f32) * radius
            } else {
                project(orbit.at(deg))
            }
        };
        let polar = |pos: Pos2| -> Option<f64> {
            if pos.distance(center) < 4. {
                return None;
            }
            if flat {
                let d = pos - center;
                return Some((-d.y).atan2(d.x).to_degrees() as f64);
            }
            let (eye, ray) = proj.ray((pos - r.min).into());
            let n = unit(minus(orbit.axis[1], orbit.axis[0]));
            let denom = dot(ray, n);
            if denom.abs() < 1e-8 {
                return None;
            }
            let q = along(
                minus(eye, orbit.center),
                ray,
                dot(minus(orbit.center, eye), n) / denom,
            );
            Some(
                dot(q, orbit.tangent)
                    .atan2(dot(q, orbit.radial))
                    .to_degrees(),
            )
        };
        let t = self.input.params.revolution.as_mut().unwrap();
        let end = at(t.angle);
        let arc = |a: f64| -> Vec<Pos2> {
            let n = (a.abs() / 3.).ceil().max(1.) as usize;
            (0..=n).map(|k| at(a * k as f64 / n as f64)).collect()
        };
        p.extend(Shape::dashed_line(
            &arc(360.),
            Stroke::new(1.5, Color32::from_rgb(114, 157, 221)),
            6.,
            4.,
        ));
        p.add(Shape::line(arc(t.angle), Stroke::new(4.5, WHITE)));
        p.add(Shape::line(arc(t.angle), Stroke::new(2.4, BLUE)));
        p.circle(at(0.), 4., WHITE, (2., BLUE));
        p.extend(Shape::dashed_line(
            &[center, end],
            Stroke::new(1.3, BLUE),
            6.,
            4.,
        ));
        p.circle(center, 4., BLUE, (1.6, WHITE));
        let tangent = (at(t.angle + 1.) - at(t.angle - 1.)).normalized() * t.angle.signum() as f32;
        let handle = ui.interact(
            Rect::from_center_size(end, Vec2::splat(44.)),
            ui.id().with("turn-grip"),
            Sense::click_and_drag(),
        );
        let hot = handle.hovered() || self.spin.grip.is_some();
        if hot {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        scene::arrow(p, end - tangent * 18., tangent, 36., hot);
        #[cfg(test)]
        {
            self.handle_positions[0] = Some(end);
        }
        if handle.drag_started_by(PointerButton::Primary)
            && let Some(last) = ui.input(|s| s.pointer.press_origin()).and_then(polar)
        {
            self.spin.grip = Some(Drag {
                last,
                angle: t.angle,
            });
        }
        if let Some(drag) = &mut self.spin.grip
            && let Some(angle) = ui.input(|s| s.pointer.interact_pos()).and_then(polar)
        {
            // Unwrap across ±180° and retain sub-step motion between events.
            let delta = (angle - drag.last + 180.).rem_euclid(360.) - 180.;
            drag.last = angle;
            drag.angle = (drag.angle + delta).clamp(-360., 360.);
            let step = if ui.input(|s| s.modifiers.shift) {
                0.1
            } else {
                1.
            };
            t.angle = (drag.angle / step).round() * step;
            ui.ctx().request_repaint();
        }
        if !ui.input(|s| s.pointer.primary_down()) {
            self.spin.grip = None
        }
        if r.width() > 170. && r.height() > 80. {
            let dx = if end.x + 166. < r.right() && (end.x >= center.x || end.x - 166. < r.left()) {
                100.
            } else {
                -100.
            };
            let mid = (end + vec2(dx, -26.)).clamp(r.min + vec2(68., 22.), r.max - vec2(68., 22.));
            p.line_segment([end, mid], (1., BLUE));
            crate::editor::settings::measure(
                ui,
                Rect::from_center_size(mid, vec2(124., 35.)),
                &mut t.angle,
                true,
                "°",
                1.,
                -360. ..=360.,
            );
        }
    }
}

#[cfg(test)]
impl Command {
    pub(in crate::editor) fn sample_axis(&self) -> Option<Pos2> {
        self.spin.sample
    }
    pub(in crate::editor) fn spin_angle(&self) -> f64 {
        self.input.params.revolution.as_ref().unwrap().angle
    }
    pub(super) fn set_turn(&mut self, doc: &Document, name: &str, angle: f64) {
        self.input.params.revolution = Some(Default::default());
        self.ensure_axes(doc);
        let k = self
            .spin
            .axes
            .iter()
            .position(|c| c.axis.label == name)
            .unwrap_or_else(|| panic!("Ось {name} не найдена"));
        self.choose_axis(Some(k));
        self.input.params.revolution.as_mut().unwrap().angle = angle;
    }
    pub(super) fn body_axes(&self) -> Vec<(String, [V3; 2])> {
        self.spin
            .axes
            .iter()
            .filter(|c| c.kind == Kind::Body)
            .map(|c| (c.axis.label.clone(), c.world))
            .collect()
    }
}
