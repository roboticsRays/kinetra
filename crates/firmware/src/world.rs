//! Deterministic top-down test track. Distances are millimetres, y points down.
use serde::{Deserialize, Serialize};
pub type Point = [f32; 2];
pub const FIELD: Point = [1000., 600.];

/// Measured in mm from the footprint centre, with CAD +Z pointing upwards.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wheel {
    pub device: u64,
    pub forward: f32,
    pub right: f32,
    pub radius: f32,
    pub gap: f32,
    /// Project the shaft's positive rotation onto the forward rolling direction.
    pub sign: i8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Traction {
    pub mass_kg: f32,
    pub friction: f32,
    pub wheels: Vec<Wheel>,
}

impl Traction {
    fn valid(&self) -> bool {
        let mut devices = std::collections::BTreeSet::new();
        (0.05..=100.).contains(&self.mass_kg)
            && (0.0..=2.).contains(&self.friction)
            && self.wheels.len() <= crate::MAX_PARTS
            && self.wheels.iter().all(|w| {
                w.device != 0
                    && devices.insert(w.device)
                    && matches!(w.sign, -1 | 1)
                    && (2.5..=125.).contains(&w.radius)
                    && (0.0..=500.).contains(&w.gap)
                    && w.right.abs() <= 250.
                    && w.forward.abs() <= 250.
            })
    }
}

impl Wheel {
    pub fn touches(&self) -> bool {
        self.gap <= 0.25
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Chassis {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traction: Option<Traction>,
    pub tracks: bool,
    /// Wheel or drive sprocket diameter, in millimetres.
    pub diameter: f32,
    pub length: f32,
    pub width: f32,
    /// Fraction of differential motion lost to lateral track scrub.
    pub slip: f32,
    /// Axis-aligned blocks [centre x, centre y, size x, size y].
    pub blocks: Vec<[f32; 4]>,
}

impl Default for Chassis {
    fn default() -> Self {
        Self {
            traction: None,
            tracks: false,
            diameter: 65.,
            length: 140.,
            width: 110.,
            slip: 0.22,
            blocks: vec![],
        }
    }
}

impl Chassis {
    pub fn clear(&self, [x, y]: Point, angle: f32) -> bool {
        // Separating axes of the moving footprint and of each obstacle.
        let (s, c) = angle.sin_cos();
        let (a, b) = (self.length * 0.5, self.width * 0.5);
        let w = a * c.abs() + b * s.abs();
        let h = a * s.abs() + b * c.abs();
        x >= w
            && y >= h
            && x <= FIELD[0] - w
            && y <= FIELD[1] - h
            && self.blocks.iter().all(|&[bx, by, dx, dy]| {
                let (u, v) = (bx - x, by - y);
                let (p, q) = (dx * 0.5, dy * 0.5);
                u.abs() >= w + p
                    || v.abs() >= h + q
                    || (u * c + v * s).abs() >= a + p * c.abs() + q * s.abs()
                    || (v * c - u * s).abs() >= b + p * s.abs() + q * c.abs()
            })
    }
    fn valid(&self, w: &World) -> bool {
        self.traction.as_ref().is_none_or(Traction::valid)
            && (5.0..=250.).contains(&self.diameter)
            && (10.0..=500.).contains(&self.length)
            && (10.0..=500.).contains(&self.width)
            && (0.0..=0.95).contains(&self.slip)
            && self.blocks.len() <= 64
            && self.blocks.iter().all(|&[x, y, a, b]| {
                (5.0..=FIELD[0]).contains(&a)
                    && (5.0..=FIELD[1]).contains(&b)
                    && (a / 2.0..=FIELD[0] - a / 2.).contains(&x)
                    && (b / 2.0..=FIELD[1] - b / 2.).contains(&y)
            })
            && self.clear(w.start, w.degrees.to_radians())
    }
}

/// Optical centre (mm) and unit viewing direction in the chassis frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorPose {
    pub device: u64,
    pub forward: f32,
    pub right: f32,
    pub height: f32,
    pub ray: [f32; 3],
}

pub type LineProbe = SensorPose;

impl SensorPose {
    pub const RANGE: f32 = 15.;

    pub fn spot(&self, robot: &Robot) -> Option<Point> {
        let [dx, dy, dz] = self.ray;
        if dz >= -0.001 {
            return None;
        }
        let t = -self.height / dz;
        (0.0..=Self::RANGE)
            .contains(&t)
            .then(|| robot.local(self.forward + dx * t, self.right + dy * t))
    }

    fn valid(&self) -> bool {
        self.device != 0
            && [self.forward, self.right, self.height]
                .iter()
                .all(|v| v.is_finite())
            && (self.ray.iter().map(|v| v * v).sum::<f32>() - 1.).abs() < 0.001
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct World {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line_sensors: Vec<LineProbe>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sonars: Vec<SensorPose>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chassis: Option<Chassis>,
    pub lines: Vec<Vec<Point>>,
    pub width: f32,
    pub start: Point,
    pub degrees: f32,
    pub gauge: f32,
    pub speed: f32,
    pub forward: f32,
    pub spacing: f32,
}

impl Default for World {
    fn default() -> Self {
        let mut path = vec![[300., 100.]];
        for (x, offset) in [(700., -90.), (300., 90.)] {
            for i in 0..=48 {
                let t = (offset + i as f32 * 3.75).to_radians();
                path.push([x + 200. * t.cos(), 300. + 200. * t.sin()]);
            }
        }
        Self {
            line_sensors: vec![],
            sonars: vec![],
            chassis: None,
            lines: vec![path],
            width: 24.,
            start: [340., 100.],
            degrees: 0.,
            gauge: 82.,
            speed: 300.,
            forward: 38.,
            spacing: 22.,
        }
    }
}

pub fn distance(p: Point, [x, y]: Point, end: Point) -> f32 {
    let (a, b) = (end[0] - x, end[1] - y);
    let t = (((p[0] - x) * a + (p[1] - y) * b) / (a * a + b * b).max(0.0001)).clamp(0., 1.);
    ((p[0] - x - a * t).powi(2) + (p[1] - y - b * t).powi(2)).sqrt()
}

impl World {
    pub fn valid(&self) -> bool {
        let inside = |[x, y]: Point| (0.0..=FIELD[0]).contains(&x) && (0.0..=FIELD[1]).contains(&y);
        self.lines.len() <= 128
            && self.sonars.len() <= crate::MAX_PARTS
            && self.sonars.iter().enumerate().all(|(i, probe)| {
                probe.valid()
                    && !self.sonars[..i]
                        .iter()
                        .any(|other| other.device == probe.device)
            })
            && self.line_sensors.len() <= crate::MAX_PARTS
            && self.line_sensors.iter().enumerate().all(|(i, probe)| {
                probe.valid()
                    && !self.line_sensors[..i]
                        .iter()
                        .any(|other| other.device == probe.device)
            })
            && self
                .chassis
                .as_ref()
                .is_none_or(|chassis| chassis.valid(self))
            && self.lines.iter().map(Vec::len).sum::<usize>() <= 4096
            && self
                .lines
                .iter()
                .all(|l| l.len() >= 2 && l.iter().copied().all(inside))
            && inside(self.start)
            && (-360.0..=360.0).contains(&self.degrees)
            && (4.0..=80.0).contains(&self.width)
            && (30.0..=300.0).contains(&self.gauge)
            && (10.0..=1000.0).contains(&self.speed)
            && (0.0..=150.0).contains(&self.forward)
            && (2.0..=150.0).contains(&self.spacing)
    }
    pub fn reflectance(&self, p: Point) -> u16 {
        let d = self
            .lines
            .iter()
            .flat_map(|l| l.windows(2))
            .map(|l| distance(p, l[0], l[1]))
            .fold(f32::INFINITY, f32::min);
        // A 12 mm transition lets a controller follow either edge proportionally.
        (1023. * (0.5 + (self.width * 0.5 - d) / 12.).clamp(0., 1.)).round() as u16
    }
}

#[derive(Clone, Debug)]
pub struct Robot {
    /// Velocity of the mass centre in the field frame (mm/s) and yaw rate (rad/s).
    pub motion: [f32; 3],
    pub blocked: bool,
    pub pos: Point,
    pub angle: f32,
    pub velocity: Point,
    pub sensors: [u16; 2],
    pub(crate) readings: [u16; crate::MAX_PARTS],
    pub travel: f32,
}
impl Robot {
    pub fn at_start(world: &World) -> Self {
        let mut robot = Self {
            motion: [0.; 3],
            blocked: false,
            pos: world.start,
            angle: world.degrees.to_radians(),
            velocity: [0.; 2],
            sensors: [0; 2],
            readings: [0; crate::MAX_PARTS],
            travel: 0.,
        };
        robot.sample(world);
        robot
    }
    pub fn local(&self, x: f32, y: f32) -> Point {
        let (s, c) = self.angle.sin_cos();
        [self.pos[0] + x * c - y * s, self.pos[1] + x * s + y * c]
    }
    pub fn probes(&self, w: &World) -> [Point; 2] {
        [-0.5, 0.5].map(|side| self.local(w.forward, w.spacing * side))
    }
    fn sample(&mut self, w: &World) {
        self.sensors = self.probes(w).map(|p| w.reflectance(p));
        for (i, probe) in w.line_sensors.iter().take(crate::MAX_PARTS).enumerate() {
            self.readings[i] = probe.spot(self).map_or(0, |p| w.reflectance(p));
        }
    }
    pub fn line_reading(&self, w: &World, device: Option<u64>) -> u16 {
        w.line_sensors
            .iter()
            .position(|p| Some(p.device) == device)
            .and_then(|i| self.readings.get(i))
            .copied()
            .unwrap_or(0)
    }
    /// Flat support plane. Wheel speeds come from the electrical model. Resolve
    /// longitudinal and lateral slip together inside a Coulomb friction circle.
    /// Forces are in N, torque in N mm, distance in mm and dt is one ms.
    pub(crate) fn step_contact(
        &mut self,
        scene: &crate::Scene,
        chassis: &Chassis,
        contact: &Traction,
        motors: &[crate::Motor],
    ) {
        let (s, c) = self.angle.sin_cos();
        let [vx, vy, omega] = self.motion;
        let (u, v) = (c * vx + s * vy, c * vy - s * vx);
        let mass = contact.mass_kg;
        let inertia = mass * (chassis.length.powi(2) + chassis.width.powi(2)) / 12.;
        let n = contact.wheels.iter().filter(|w| w.touches()).count().max(1) as f32;
        let load = mass * 9.81 / n;
        let max_force = contact.friction * load;
        let mut force = [0_f32; 3];
        for tire in contact.wheels.iter().filter(|w| w.touches()) {
            let Some(i) = scene
                .parts
                .iter()
                .position(|p| p.device == Some(tire.device) && p.kind.dc())
            else {
                continue;
            };
            let rim =
                motors[i].rpm * (std::f32::consts::TAU / 60.) * tire.radius * f32::from(tire.sign);
            let slip = rim - (u - omega * tire.right);
            let sideways = v + omega * tire.forward;
            // Compliant tread with a 10 ms relaxation time. Limit drive force
            // by an approximate 60 N mm output torque as well as adhesion.
            let stiffness = mass / (10. * n);
            let limit = 60. / tire.radius;
            let fx = (stiffness * slip).clamp(-limit, limit);
            let fy = -stiffness * sideways;
            let factor = (max_force / fx.hypot(fy).max(1e-8)).min(1.);
            force[0] += fx * factor;
            force[1] += fy * factor;
            force[2] += (fy * tire.forward - fx * tire.right) * factor;
        }
        let mut forward = u + force[0] / mass;
        let mut right = v + force[1] / mass;
        let mut rate = omega + force[2] / inertia;
        if forward.hypot(right) < 0.001 {
            forward = 0.;
            right = 0.;
        }
        if rate.abs() < 1e-5 {
            rate = 0.;
        }
        self.motion = [c * forward - s * right, s * forward + c * right, rate];
        let half = scene.world.gauge * 0.5;
        self.integrate(
            &scene.world,
            chassis,
            [forward + rate * half, forward - rate * half],
            forward * 0.001,
            right * 0.001,
            rate * 0.001,
        );
        if self.blocked {
            self.motion = [0.; 3];
        }
    }
    /// One virtual millisecond. Motor acceleration and braking are already
    /// integrated at the terminals. Contact stops the chassis, not the shafts.
    pub(crate) fn step_chassis(&mut self, w: &World, chassis: &Chassis, rpm: Point) {
        let speeds = rpm.map(|n| n * std::f32::consts::PI * chassis.diameter / 60.);
        let [left, right] = speeds;
        let turn = if chassis.tracks {
            1. - chassis.slip
        } else {
            1.
        };
        let da = (left - right) * 0.001 * turn / w.gauge;
        let ds = (left + right) * 0.0005;
        self.integrate(w, chassis, speeds, ds, 0., da);
    }

    fn integrate(
        &mut self,
        w: &World,
        chassis: &Chassis,
        speeds: Point,
        ds: f32,
        lateral: f32,
        da: f32,
    ) {
        // Bound travel of a corner even for very fast gearboxes and tight spins.
        let distance = ds.hypot(lateral) + da.abs() * chassis.length.hypot(chassis.width) * 0.5;
        // Extreme, unphysical nominal RPM / voltage combinations could otherwise
        // require millions of collision checks per tick. Stop at this pose.
        if !distance.is_finite() || distance > 1024. {
            self.blocked = true;
            self.velocity = [0.; 2];
            return;
        }
        let steps = distance.ceil().max(1.) as usize;
        let (ds, lateral, da) = (ds / steps as f32, lateral / steps as f32, da / steps as f32);
        self.blocked = false;
        self.velocity = speeds;
        for _ in 0..steps {
            let (s, c) = (self.angle + da * 0.5).sin_cos();
            let pos = [
                self.pos[0] + ds * c - lateral * s,
                self.pos[1] + ds * s + lateral * c,
            ];
            let angle = self.angle + da;
            if !chassis.clear(pos, angle) {
                self.blocked = true;
                self.velocity = [0.; 2];
                break;
            }
            self.angle = angle;
            self.pos = pos;
            self.travel += ds;
        }
        self.sample(w);
    }
    /// One millisecond. First-order wheel response, then differential-drive kinematics.
    pub fn step(&mut self, w: &World, drive: [u8; 2]) {
        for (v, pwm) in self.velocity.iter_mut().zip(drive) {
            *v += (w.speed * pwm as f32 / 255. - *v) / 50.;
        }
        let [left, right] = self.velocity;
        let da = (left - right) * 0.001 / w.gauge;
        let ds = (left + right) * 0.0005;
        self.angle += da * 0.5;
        self.pos = self.local(ds, 0.);
        self.angle += da * 0.5;
        self.travel += ds;
        self.sample(w);
    }
}
