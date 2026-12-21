//! Deterministic top-down test track. Distances are millimetres, y points down.
use serde::{Deserialize, Serialize};
pub type Point = [f32; 2];
pub const FIELD: Point = [1000., 600.];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct World {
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
    pub pos: Point,
    pub angle: f32,
    pub velocity: Point,
    pub sensors: [u16; 2],
    pub travel: f32,
}
impl Robot {
    pub fn at_start(world: &World) -> Self {
        let mut robot = Self {
            pos: world.start,
            angle: world.degrees.to_radians(),
            velocity: [0.; 2],
            sensors: [0; 2],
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
