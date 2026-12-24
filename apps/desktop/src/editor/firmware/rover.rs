//! Contact geometry of a rigid CAD assembly on a horizontal track.
//! No transforms applied for playback are committed to the CAD document.
use super::*;
use assembly::Pose;
use solidarcad_firmware::{
    Chassis, FIELD, Kind, OBSTACLE_HEIGHT, Robot, SensorPose, Traction, Wheel, World,
};

#[derive(Clone)]
pub(super) struct Footprint {
    // CAD -> body, X to the right, Y forward, Z up.
    pub local: Pose,
    pub wheels: Vec<Wheel>,
    pub probes: Vec<SensorPose>,
    pub sonars: Vec<SensorPose>,
    pub length: f32,
    pub width: f32,
}
fn mm(value: f64) -> f32 {
    ((value * 100.).round() / 100.) as f32
}

/// CAD origin at the centre of the bottom face. Project the sensing surface
/// and its normal, not the PCB centre or the direction of the chassis.
pub(super) fn probes(doc: &Document, s: &Scene, local: Pose) -> (Vec<SensorPose>, Vec<SensorPose>) {
    let (mut probes, mut sonars) = (Vec::new(), Vec::new());
    let Some(link) = &s.assembly else {
        return (probes, sonars);
    };
    for part in &s.parts {
        let (target, center, normal) = match part.kind {
            Kind::LineSensor => (&mut probes, [0., 10., 0.], [0., 0., -1.]),
            Kind::HcSr04 => (&mut sonars, [0., 7.5, 10.], [0., 1., 0.]),
            _ => continue,
        };
        let Some(m) = doc.views.modules.mounts.iter().find(|m| {
            m.circuit == link.id
                && Some(m.device) == part.device
                && m.kind == bridge::key(part.kind)
        }) else {
            continue;
        };
        let pose = local.compose(m.pose());
        let [x, y, z] = pose.point(center);
        let [dx, dy, dz] = pose.dir(normal);
        target.push(SensorPose {
            device: m.device,
            forward: mm(y),
            right: mm(x),
            height: mm(z),
            ray: [dy as f32, dx as f32, dz as f32],
        });
    }
    (probes, sonars)
}

impl Footprint {
    pub fn measure(doc: &Document, s: &Scene) -> Option<Self> {
        let id = s.assembly.as_ref()?.id;
        let rack = &doc.views.modules;
        if !rack.has_drives() {
            return None;
        }
        let mut local = Pose::default();
        let mut tires: Vec<Wheel> = Vec::new();
        for d in &rack.drives {
            if d.circuit != id
                || !s
                    .parts
                    .iter()
                    .any(|p| p.device == Some(d.device) && p.kind.dc())
            {
                continue;
            }
            let Some(m) = rack.mounts.iter().find(|m| d.matches(m)) else {
                continue;
            };
            let Some(part) = doc.parts.iter().find(|p| p.spec.model_id == d.part) else {
                continue;
            };
            let Ok(a) = rack.spindle_for(m, Some(s)) else {
                continue;
            };
            let mut axis = [0.; 3];
            axis[a.axis] = 1.;
            let axis = m.pose().dir(axis);
            if axis[2].abs() > 0.01 {
                continue;
            }
            if tires.is_empty() {
                let mut yaw = axis[1].atan2(axis[0]);
                if axis[0] < -0.00001 {
                    yaw -= std::f64::consts::PI;
                }
                local = Pose::default();
                local.rotate([0., 0., 1.], -yaw, [0.; 3]);
            }
            let dx = local.dir(axis)[0];
            if dx.abs() < 0.999 {
                continue;
            }
            let [_, y, z] = local.point(m.pose().point(a.center));
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            let mut sectors = [0_f64; 12];
            for v in &part.mesh.positions {
                let [x, u, h] = local.point([v.x, v.y, v.z]);
                lo = lo.min(x);
                hi = hi.max(x);
                let theta = (h - z).atan2(u - y).rem_euclid(std::f64::consts::TAU);
                let i = (theta * 12. / std::f64::consts::TAU) as usize % 12;
                sectors[i] = sectors[i].max((u - y).hypot(h - z));
            }
            let radius = sectors.into_iter().fold(0., f64::max);
            // Reject eccentric cranks, rectangular arms and non-wheel fittings.
            if !(2.5..=125.).contains(&radius) || sectors.iter().any(|&r| r < radius * 0.96) {
                continue;
            }
            let wheel = Wheel {
                device: m.device,
                right: mm((lo + hi) * 0.5),
                forward: mm(y),
                radius: mm(radius),
                gap: mm(z - radius),
                sign: if dx > 0. { -1 } else { 1 },
            };
            if let Some(old) = tires.iter_mut().find(|w| w.device == wheel.device) {
                if old.radius < wheel.radius {
                    *old = wheel;
                }
            } else {
                tires.push(wheel);
            }
        }
        if tires.is_empty() {
            return None;
        }
        // Include housing, passive supports and electronics in the footprint.
        // Visibility controls only display; hiding a physical support cannot lift it.
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut add = |mesh: &Mesh, pose: Pose| {
            for v in &mesh.positions {
                let p = pose.point([v.x, v.y, v.z]);
                for i in 0..3 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
        };
        for p in &doc.parts {
            if !doc.join_hidden.contains(&p.spec.model_id) {
                add(&p.mesh, local);
            }
        }
        for m in &rack.mounts {
            // Sensors are measured against the rigid frame. Moving one
            // (even below the floor) must not reposition the other or lift a tyre.
            if matches!(m.kind.as_str(), "line" | "hc-sr04") {
                continue;
            }
            let pose = local.compose(m.pose());
            if let Ok(g) = rack.models[&m.model].geometry() {
                for piece in &g.pieces {
                    add(&piece.mesh, pose);
                }
            }
        }
        for stl in doc.visible_stls().flat_map(|src| src.display()) {
            add(stl, local);
        }
        for w in &tires {
            lo[2] = lo[2].min(w.gap as f64);
        }
        let length = mm(hi[1] - lo[1]).max(10.);
        let width = mm(hi[0] - lo[0]).max(10.);
        local.t = [-(hi[0] + lo[0]) * 0.5, -(hi[1] + lo[1]) * 0.5, -lo[2]];
        for w in &mut tires {
            w.right = mm(w.right as f64 + local.t[0]);
            w.forward = mm(w.forward as f64 + local.t[1]);
            w.gap = mm(w.gap as f64 + local.t[2]).max(0.);
        }
        let (probes, sonars) = probes(doc, s, local);
        Some(Self {
            local,
            probes,
            sonars,
            wheels: tires,
            length,
            width,
        })
    }

    pub fn configure_sensors(&self, w: &mut World) {
        w.line_sensors.clone_from(&self.probes);
        w.sonars.clone_from(&self.sonars);
    }

    pub fn configure(&self, world: &mut World) -> bool {
        let mut w = world.clone();
        self.configure_sensors(&mut w);
        let c = w.chassis.get_or_insert_with(Chassis::default);
        c.length = self.length;
        c.width = self.width;
        c.tracks = false;
        let l = self
            .wheels
            .iter()
            .map(|q| q.right)
            .fold(f32::INFINITY, f32::min);
        let r = self
            .wheels
            .iter()
            .map(|q| q.right)
            .fold(f32::NEG_INFINITY, f32::max);
        if r - l >= 30. {
            w.gauge = (r - l).min(300.);
        }
        c.diameter = self.wheels.iter().map(|q| 2. * q.radius).fold(0., f32::max);
        c.traction
            .get_or_insert_with(|| Traction {
                mass_kg: 0.6,
                friction: 0.65,
                wheels: vec![],
            })
            .wheels = self.wheels.clone();
        if world.chassis.is_none() && !c.clear(w.start, w.degrees.to_radians()) {
            w.start = FIELD.map(|size| size * 0.5);
        }
        if !w.valid() {
            return false;
        }
        *world = w;
        true
    }

    pub fn pose(&self, robot: &Robot) -> Pose {
        let mut pose = Pose::default();
        pose.rotate(
            [0., 0., 1.],
            -std::f64::consts::FRAC_PI_2 - robot.angle as f64,
            [0.; 3],
        );
        pose.t = [robot.pos[0] as f64, -(robot.pos[1] as f64), 0.];
        pose.compose(self.local)
    }
}

pub(super) fn barriers(w: &World) -> Option<Mesh> {
    let c = w.chassis.as_ref()?;
    if c.blocks.is_empty() {
        return None;
    }
    let mut m = Mesh::default();
    for &[x, y, width, height] in &c.blocks {
        let n = m.positions.len() as u32;
        for z in [0., f64::from(OBSTACLE_HEIGHT)] {
            for (dx, dy) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                m.positions
                    .push([(x + dx * width) as f64, (-y + dy * height) as f64, z].into());
            }
        }
        for [a, b, c, d] in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ] {
            let face = m.tri_face.len() as u32 / 2;
            m.triangles
                .extend([[n + a, n + b, n + c], [n + a, n + c, n + d]]);
            m.tri_face.extend([face, face]);
        }
    }
    Some(m)
}

pub(super) struct Road {
    pub active: bool,
    follow: bool,
    camera: Camera,
    texture: Option<(Camera, [usize; 2], Option<u64>, TextureHandle)>,
    last_time: u64,
}
impl Default for Road {
    fn default() -> Self {
        Self {
            active: false,
            follow: false,
            camera: Camera::default().turned(-0.16, 0.8),
            texture: None,
            last_time: 0,
        }
    }
}
impl Road {
    pub fn invalidate(&mut self) {
        self.texture = None;
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        foot: &Footprint,
        s: &Scene,
        sim: Option<&solidarcad_firmware::Simulation>,
        trail: &mut Vec<[f32; 2]>,
    ) {
        let world = &s.world;
        let start = Robot::at_start(world);
        let bot = sim.map_or(&start, |sim| &sim.robot);
        let millis = sim.map(|sim| sim.millis);
        let (sn, cs) = bot.angle.sin_cos();
        let [vx, vy, rate] = bot.motion;
        let speed = cs * vx + sn * vy;
        let (name, color) = if bot.blocked {
            ("Контакт с преградой", Color32::from_rgb(195, 70, 25))
        } else if rate.abs() > 0.12 {
            (
                if rate > 0. {
                    "Поворот направо"
                } else {
                    "Поворот налево"
                },
                BLUE,
            )
        } else if speed.abs() > 1. {
            (
                if speed > 0. {
                    "Вперёд"
                } else {
                    "Назад"
                },
                ui.colors().good,
            )
        } else {
            ("Остановка", ui.colors().muted)
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong("Полигон 3D");
            ui.separator();
            ui.colored_label(color, RichText::new(name).strong());
            ui.monospace(format!(
                "{speed:.0} мм/с   X {:.0}   Y {:.0}   Курс {:.1}°",
                bot.pos[0],
                bot.pos[1],
                bot.angle.to_degrees().rem_euclid(360.)
            ));
            ui.separator();
            if ui.button("Вписать").clicked() {
                self.camera = Self::default().camera;
                self.follow = false;
                self.invalidate();
            }
            if ui.button("Сверху").clicked() {
                self.camera.look([0., 0., 1.]);
            }
            if ui
                .toggle_value(&mut self.follow, "Следить за роботом")
                .changed()
            {
                self.camera.pan = [0.; 2];
                self.camera.zoom = 1.;
                self.invalidate();
            }
        });
        let (r, res) = ui.allocate_exact_size(ui.available_size().max(vec2(2., 2.)), Sense::drag());
        let delta = res.drag_delta();
        if res.dragged_by(PointerButton::Secondary) {
            self.camera.pan[0] += delta.x / r.width().min(r.height());
            self.camera.pan[1] += delta.y / r.width().min(r.height());
        } else if res.dragged() {
            self.camera.rotate(delta.x, delta.y);
            self.camera.tilt = self.camera.tilt.clamp(0., 1.46);
        }
        if res.hovered() {
            self.camera
                .scale((ui.input(|i| i.smooth_scroll_delta.y) * 0.002).exp());
        }
        let (size, cam) = simulation::assembly_frame(r, res.dragged(), self.camera);
        let [w, h] = size.map(|x| x as f32);
        let [x, y] = bot.pos;
        let bounds = if self.follow {
            ([x - 210., -y - 140., 0.], [x + 210., -y + 140., 80.])
        } else {
            ([0., -FIELD[1], 0.], [FIELD[0], 0., 70.])
        };
        let projection = view::Projection::new(
            simulation::fitted(cam, [w, h], bounds),
            [w, h],
            bounds.0,
            bounds.1,
        );
        let map = |[x, y]: [f32; 2]| {
            let [u, v, _] = projection.point([x, -y, 0.]);
            r.min + vec2(u * r.width() / w, v * r.height() / h)
        };
        let paint = ui.painter_at(r);
        let plane = |x, y, a, b| {
            vec![
                map([x, y]),
                map([x + a, y]),
                map([x + a, y + b]),
                map([x, y + b]),
            ]
        };
        let [a, b] = FIELD;
        paint.add(Shape::convex_polygon(
            plane(0., 0., a, b),
            ui.colors().canvas,
            Stroke::new(1.7, Color32::from_rgb(119, 153, 181)),
        ));
        for i in 1..20 {
            let q = i as f32 * 50.;
            let color = if i % 2 == 0 {
                ui.colors().major
            } else {
                ui.colors().grid
            };
            paint.line_segment([map([q, 0.]), map([q, b])], Stroke::new(1., color));
            if q < b {
                paint.line_segment([map([0., q]), map([a, q])], Stroke::new(1., color));
            }
        }
        let ink = ui.colors().pair(Color32::from_rgb(22, 25, 30), Color32::from_rgb(206, 221, 240));
        for line in &world.lines {
            // Reflectance uses distance to finite segments, including round ends.
            // Project the caps in field coordinates so joins stay closed at any tilt.
            for &[x, y] in line {
                let rim = (0..20)
                    .map(|i| {
                        let (sin, cos) = (std::f32::consts::TAU * i as f32 / 20.).sin_cos();
                        map([x + world.width * 0.5 * cos, y + world.width * 0.5 * sin])
                    })
                    .collect();
                paint.add(Shape::convex_polygon(rim, ink, Stroke::NONE));
            }
            for pair in line.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                let d = vec2(b[0] - a[0], b[1] - a[1]);
                if d.length_sq() < 1e-6 {
                    continue;
                }
                let n = d.normalized().rot90() * world.width * 0.5;
                let shift = |[x, y]: [f32; 2], t: f32| map([x + n.x * t, y + n.y * t]);
                paint.add(Shape::convex_polygon(
                    vec![shift(a, -1.), shift(b, -1.), shift(b, 1.), shift(a, 1.)],
                    ink,
                    Stroke::NONE,
                ));
            }
        }
        if millis.unwrap_or(0) < self.last_time || sim.is_none() {
            trail.clear();
        }
        self.last_time = millis.unwrap_or(0);
        if trail
            .last()
            .is_none_or(|&q| map(q).distance(map(bot.pos)) > 2.)
        {
            if trail.len() >= 2000 {
                trail.drain(..500);
            }
            trail.push(bot.pos);
        }
        if trail.len() > 1 {
            paint.add(Shape::line(
                trail.iter().copied().map(map).collect(),
                Stroke::new(2.6, Color32::from_rgb(25, 190, 154)),
            ));
        }
        paint.circle_filled(map(world.start), 5., ui.colors().good);
        paint.text(
            map(world.start) + vec2(0., -12.),
            Align2::CENTER_BOTTOM,
            "СТАРТ",
            FontId::proportional(12.),
            ui.colors().good,
        );
        for i in 0..5 {
            let dx = foot.length * 0.45 + i as f32 * 1.6;
            let dy = foot.width * 0.42 + i as f32 * 1.6;
            let p = |u, v| map(bot.local(u, v));
            paint.add(Shape::convex_polygon(
                vec![p(-dx, -dy), p(dx, -dy), p(dx, dy), p(-dx, dy)],
                Color32::from_black_alpha(9),
                Stroke::NONE,
            ));
        }
        if self
            .texture
            .as_ref()
            .is_none_or(|(c, sz, t, _)| *c != cam || *sz != size || *t != millis)
        {
            let (image, _, _, _) = simulation::draw_at(
                doc,
                cam,
                size,
                sim.map(|sim| (s, sim)),
                None,
                Some(bounds),
                Some((foot.pose(bot), world)),
            );
            let mut handle = self.texture.take().map(|(_, _, _, t)| t);
            if let Some(t) = &mut handle {
                t.set(image, TextureOptions::LINEAR);
            } else {
                handle = Some(ui.ctx().load_texture(
                    "moving-chassis",
                    image,
                    TextureOptions::LINEAR,
                ));
            }
            self.texture = handle.map(|t| (cam, size, millis, t));
        }
        if let Some((_, _, _, tex)) = &self.texture {
            paint.image(
                tex.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                WHITE,
            );
        }
        draw_probes(&paint, world, bot, map);
        draw_sonars(&paint, world, bot, |[x, y, z]| {
            let [u, v, _] = projection.point([x, -y, z]);
            r.min + vec2(u * r.width() / w, v * r.height() / h)
        });
        paint.text(
            r.left_bottom() - vec2(0., 4.),
            Align2::LEFT_BOTTOM,
            "Сетка 50 мм   ·   ЛКМ вращает вид   ·   ПКМ сдвигает   ·   Колесо меняет масштаб",
            FontId::proportional(12.),
            ui.colors().muted,
        );
    }
}

pub(super) fn draw_sonars(paint: &Painter, w: &World, bot: &Robot, map: impl Fn([f32; 3]) -> Pos2) {
    for p in &w.sonars {
        let beam = p.scan(w, bot);
        let a = map(beam.origin);
        let [x, y, z] = beam.axis;
        let r = beam.mm.unwrap_or(200.);
        let b = map(std::array::from_fn(|i| beam.origin[i] + beam.axis[i] * r));
        let tip = beam.hit.map(&map).unwrap_or(b);
        let color = if beam.mm.is_some() {
            Color32::from_rgb(0, 146, 209)
        } else {
            MUTED
        };
        let spread = r * 7.5_f32.to_radians().tan();
        let n = x.hypot(y).max(0.001);
        let side = |sign: f32| {
            map([
                beam.origin[0] + x * r - y / n * spread * sign,
                beam.origin[1] + y * r + x / n * spread * sign,
                beam.origin[2] + z * r,
            ])
        };
        if n > 0.01 {
            paint.add(Shape::convex_polygon(
                vec![a, side(1.), side(-1.)],
                color.gamma_multiply(0.15),
                Stroke::new(1., color.gamma_multiply(0.55)),
            ));
        }
        paint.line_segment([a, tip], Stroke::new(1.8, color));
        paint.circle(a, 3., color, Stroke::new(1., WHITE));
        if let Some(mm) = beam.mm {
            paint.circle(tip, 4.5, WHITE, Stroke::new(2., color));
            let text = format!("{:.1} см", mm / 10.);
            let label = paint.layout_no_wrap(text, FontId::proportional(13.), WHITE);
            let rect = Rect::from_center_size(
                a.lerp(tip, 0.55) - vec2(0., 18.),
                label.size() + vec2(14., 6.),
            );
            paint.rect_filled(rect, 5., Color32::from_rgb(0, 96, 156));
            paint.galley(rect.min + vec2(7., 3.), label, WHITE);
        }
    }
}

pub(super) fn draw_probes(paint: &Painter, w: &World, bot: &Robot, map: impl Fn([f32; 2]) -> Pos2) {
    for probe in &w.line_sensors {
        if let Some(p) = probe.spot(bot) {
            let v = bot.line_reading(w, Some(probe.device));
            let center = map(p);
            paint.circle_filled(center, 5.5, Color32::from_rgb(9, 43, 55));
            paint.circle(
                center,
                3.8,
                Color32::from_gray(255 - (v / 4) as u8),
                Stroke::new(1.7, Color32::from_rgb(35, 235, 209)),
            );
        }
    }
}
