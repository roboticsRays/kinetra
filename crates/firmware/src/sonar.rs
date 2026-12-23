//! HC-SR04 on the virtual workbench. Positions are in field mm, Z up.
use super::{FIELD, Pin, Res, Robot, Scene, SensorPose, Simulation, World};

pub const OBSTACLE_HEIGHT: f32 = 48.;
const HALF_ANGLE: f32 = 7.5_f32.to_radians();
const MAX_RANGE: f32 = 4000.;
type V = [f32; 3];

#[derive(Clone, Copy, Debug)]
pub struct Beam {
    pub origin: V,
    pub axis: V,
    pub hit: Option<V>,
    pub mm: Option<f32>,
}
fn offset(p: V, dir: V, t: f32) -> V {
    std::array::from_fn(|i| p[i] + dir[i] * t)
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

// Slab intersection with the extruded rectangular blocks used by the chassis.
fn block(p: V, d: V, [x, y, w, h]: [f32; 4]) -> f32 {
    let (mut near, mut far) = (0f32, MAX_RANGE);
    for (i, (lo, hi)) in [
        (x - w / 2., x + w / 2.),
        (y - h / 2., y + h / 2.),
        (0., OBSTACLE_HEIGHT),
    ]
    .into_iter()
    .enumerate()
    {
        if d[i].abs() < 1e-6 {
            if p[i] < lo || p[i] > hi {
                return f32::INFINITY;
            }
        } else {
            let (a, b) = ((lo - p[i]) / d[i], (hi - p[i]) / d[i]);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return f32::INFINITY;
            }
        }
    }
    near
}

fn trace(world: &World, p: V, d: V, floor: bool) -> f32 {
    let mut best = f32::INFINITY;
    // The four arena edges are low walls of the same height as the blocks.
    for i in 0..2 {
        if d[i].abs() < 1e-6 {
            continue;
        }
        let t = ((if d[i] > 0. { FIELD[i] } else { 0. }) - p[i]) / d[i];
        let q = offset(p, d, t);
        if t >= 0.
            && (0.0..=OBSTACLE_HEIGHT).contains(&q[2])
            && (0.0..=FIELD[1 - i]).contains(&q[1 - i])
        {
            best = best.min(t);
        }
    }
    if floor && d[2] < -1e-6 {
        let t = -p[2] / d[2];
        let q = offset(p, d, t);
        if (0.0..=FIELD[0]).contains(&q[0]) && (0.0..=FIELD[1]).contains(&q[1]) {
            best = best.min(t);
        }
    }
    if let Some(chassis) = &world.chassis {
        for &b in &chassis.blocks {
            best = best.min(block(p, d, b));
        }
    }
    best
}

impl SensorPose {
    pub fn scan(&self, w: &World, bot: &Robot) -> Beam {
        let [x, y] = bot.local(self.forward, self.right);
        let (s, c) = bot.angle.sin_cos();
        let [u, v, z] = self.ray;
        let axis = [c * u - s * v, s * u + c * v, z];
        let origin = [x, y, self.height];
        let mut beam = Beam {
            origin,
            axis,
            hit: None,
            mm: None,
        };
        if self.height < 0. || !(0.0..=FIELD[0]).contains(&x) || !(0.0..=FIELD[1]).contains(&y) {
            return beam;
        }
        // Sample concentric rings in a cone. Ignore grazing returns from the
        // floor when the transducers point horizontally along it.
        let mut tangent = cross(
            axis,
            if z.abs() < 0.9 {
                [0., 0., 1.]
            } else {
                [0., 1., 0.]
            },
        );
        let length = tangent[0].hypot(tangent[1]).hypot(tangent[2]);
        tangent = tangent.map(|t| t / length);
        let up = cross(axis, tangent);
        let mut best = f32::INFINITY;
        for ring in 0..=3 {
            let (r, h) = (HALF_ANGLE * ring as f32 / 3.).sin_cos();
            let n = (ring * 12).max(1);
            for j in 0..n {
                let (a, b) = (std::f32::consts::TAU * j as f32 / n as f32).sin_cos();
                let d = std::array::from_fn(|i| axis[i] * h + r * (a * up[i] + b * tangent[i]));
                let distance = trace(w, origin, d, z < -HALF_ANGLE.sin());
                if distance < best && distance <= MAX_RANGE {
                    best = distance;
                    beam.hit = Some(offset(origin, d, distance));
                }
            }
        }
        beam.mm = (20.0..=MAX_RANGE).contains(&best).then_some(best);
        beam
    }
}

pub(super) struct Channel {
    part: usize,
    trigger: Option<u64>,
    start: u64,
    end: u64,
    last: Option<Beam>,
}
impl Channel {
    pub(super) fn new(part: usize) -> Self {
        Self {
            part,
            trigger: None,
            start: 0,
            end: 0,
            last: None,
        }
    }
}

impl Simulation {
    pub fn sonar(&self, part: usize) -> Option<Beam> {
        self.sonars.iter().find(|c| c.part == part)?.last
    }
    pub(super) fn echo_levels(&mut self, now: u64) {
        for c in &self.sonars {
            let level = (c.start..c.end).contains(&now);
            let echo = &mut self.board.echo[c.part];
            self.dirty_io |= *echo != level;
            *echo = level;
        }
    }
    pub(super) fn sample_triggers(&mut self, s: &Scene) {
        let now = self.wake_us;
        for c in &mut self.sonars {
            if self.signals.unpowered[c.part] {
                *c = Channel::new(c.part);
                continue;
            }
            if self.signals.at(Pin(c.part + 1, 1)).unwrap_or(0) >= 512 {
                c.trigger.get_or_insert(now);
            } else if let Some(t) = c.trigger.take()
                && now - t >= 10
                && now >= c.end
            {
                let device = s.parts[c.part].device;
                c.last = s
                    .world
                    .sonars
                    .iter()
                    .find(|p| Some(p.device) == device)
                    .map(|p| p.scan(&s.world, &self.robot));
                // 8 cycles of 40 kHz before ECHO, then 58 us per cm.
                c.start = now + 200;
                c.end = c.start
                    + c.last
                        .and_then(|m| m.mm)
                        .map_or(0, |mm| (mm * 5.8).round() as u64);
            }
        }
    }

    pub(super) fn pulse_in(&mut self, s: &Scene) -> Res<i32> {
        let timeout = self.pop().max(0) as u64;
        let high = self.pop() != 0;
        let pin = self.pop();
        if !(0..20).contains(&pin) {
            return Err(format!("Нет контакта {pin} для pulseIn()"));
        }
        self.sync(s)?;
        // Wait for a complete future pulse, never reuse a stale one. Advancing
        // the sketch clock leaves the motor and physics clocks running.
        if high
            && let Some(part) = self.signals.echo_pins[pin as usize]
            && let Some(c) = self.sonars.iter().find(|c| c.part == part)
            && self.wake_us < c.start
            && c.end > c.start
            && c.end - self.wake_us <= timeout
        {
            self.wake_us = c.end;
            return Ok((c.end - c.start) as i32);
        }
        self.wake_us += timeout;
        Ok(0)
    }
}
