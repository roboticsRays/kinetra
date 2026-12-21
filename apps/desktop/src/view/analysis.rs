//! Display-only analysis of a visible set. Triangle interpolation uses the same
//! perspective weights as the depth buffer and never changes the pick buffer.
use super::*;
use solidcraft_engine::SurfaceAnalysis as Mode;
use std::sync::Arc;
type Vec3 = [f32; 3];

#[derive(Clone)]
pub struct Layer {
    pub mode: Mode,
    pub field: Arc<[f32]>,
    pub floor: f32,
    pub visibility: Option<Arc<Visibility>>,
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: Vec3) -> Vec3 {
    let l = dot(v, v).sqrt().max(1e-12);
    v.map(|c| c / l)
}
fn ramp(t: f32) -> Color32 {
    let v = (1. - t.clamp(0., 1.)) * 4.;
    Color32::from_rgb(
        (255. * (2. - v).clamp(0., 1.)) as u8,
        (255. * (2. - (v - 2.).abs()).clamp(0., 1.)) as u8,
        (255. * (v - 2.).clamp(0., 1.)) as u8,
    )
}
const SIDE: usize = 768;
// Orthographic tool visibility, independent of the current view direction.
pub struct Visibility {
    depth: Box<[f32]>,
    axis: usize,
    sign: f32,
    first: Vec3,
    scale: f32,
}
impl Visibility {
    fn project(&self, p: Vec3) -> Vec3 {
        let q = |i: usize| (p[i % 3] - self.first[i % 3]) * self.scale;
        [q(self.axis + 1), q(self.axis + 2), q(self.axis) * self.sign]
    }
    pub fn new<'a>(meshes: impl Iterator<Item = &'a Mesh> + Clone, axis: usize, sign: f32) -> Self {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in meshes.clone().flat_map(|m| &m.positions) {
            for (j, a) in [p.x as f32, p.y as f32, p.z as f32].into_iter().enumerate() {
                lo[j] = lo[j].min(a);
                hi[j] = hi[j].max(a)
            }
        }
        let span = (0..3)
            .filter(|&j| j != axis)
            .map(|j| hi[j] - lo[j])
            .fold(1e-8, f32::max);
        let mut v = Self {
            depth: vec![f32::NEG_INFINITY; SIDE * SIDE].into_boxed_slice(),
            axis,
            sign,
            first: lo,
            scale: (SIDE - 1) as f32 / span,
        };
        for mesh in meshes {
            for tri in &mesh.triangles {
                let [a, b, c] = tri.map(|i| {
                    let p = mesh.positions[i as usize];
                    v.project([p.x as f32, p.y as f32, p.z as f32])
                });
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let (ex, ey) = (c[0] - a[0], c[1] - a[1]);
                let det = dx * ey - dy * ex;
                if det.abs() < 1e-8 {
                    continue;
                }
                let range = |i: usize| {
                    a[i].min(b[i]).min(c[i]) as usize
                        ..=(a[i].max(b[i]).max(c[i]).ceil() as usize).min(SIDE - 1)
                };
                for y in range(1) {
                    for x in range(0) {
                        let (u, w) = (x as f32 - a[0], y as f32 - a[1]);
                        let (s, t) = ((u * ey - w * ex) / det, (dx * w - dy * u) / det);
                        if s >= 0. && t >= 0. && s + t <= 1. {
                            let z = a[2] + s * (b[2] - a[2]) + t * (c[2] - a[2]);
                            v.depth[y * SIDE + x] = v.depth[y * SIDE + x].max(z);
                        }
                    }
                }
            }
        }
        v
    }
    fn visible(&self, p: Vec3, n: Vec3) -> bool {
        let facing = n[self.axis] * self.sign;
        if facing <= 1e-5 {
            return false;
        }
        let [x, y, z] = self.project(p);
        let idx = |v: f32| (v.round() as usize).min(SIDE - 1);
        z + 0.9 / facing >= self.depth[idx(y) * SIDE + idx(x)]
    }
}
#[derive(Clone, Copy)]
struct Sample {
    normal: Vec3,
    point: Vec3,
    weight: f32,
    value: f32,
}
pub(super) struct Triangle<'a> {
    layer: &'a Layer,
    samples: [Sample; 3],
    axes: [Vec3; 3],
}
impl Layer {
    pub(super) fn triangle<'a>(&'a self, m: &Mesh, tri: [u32; 3], p: &Projection) -> Triangle<'a> {
        let axes = p.camera.project_axes();
        let samples = tri.map(|i| {
            let i = i as usize;
            let v = m.positions[i];
            let point = [v.x as f32, v.y as f32, v.z as f32];
            let normal = m
                .normals
                .get(i)
                .map_or([0.; 3], |n| [n.x as f32, n.y as f32, n.z as f32]);
            let z = dot(
                std::array::from_fn(|j| point[j] - p.center[j]),
                axes.map(|v| v[2]),
            );
            Sample {
                point,
                normal,
                weight: 1. / (1. - z * p.inv_eye).max(0.01),
                value: self.field.get(i).copied().unwrap_or(f32::NAN),
            }
        });
        Triangle {
            layer: self,
            samples,
            axes,
        }
    }
}
// Thickness is stored as f32. Use the same threshold precision in
// the report and the renderer, with a small allowance for interpolation.
pub(crate) fn below(v: f32, limit: f32) -> bool {
    limit - v > 4. * f32::EPSILON * v.abs().max(limit.abs())
}
impl Triangle<'_> {
    pub(super) fn shade(&self, s: f32, t: f32, x: usize, y: usize) -> Option<Color32> {
        let [a, b, c] = self.samples;
        let w = [(1. - s - t) * a.weight, s * b.weight, t * c.weight];
        let sum = w[0] + w[1] + w[2];
        let w = w.map(|u| u / sum);
        let interp =
            |a: Vec3, b: Vec3, c: Vec3| std::array::from_fn(|j| dot(w, [a[j], b[j], c[j]]));
        let n = unit(interp(a.normal, b.normal, c.normal));
        let point = || interp(a.point, b.point, c.point);
        let green = Color32::from_rgb(44, 179, 93);
        let red = Color32::from_rgb(220, 56, 51);
        // Preserve constant fields exactly. Rounding the sum of three f32
        // barycentric weights can turn an on-limit wall into a false defect.
        let val = || a.value + w[1] * (b.value - a.value) + w[2] * (c.value - a.value);
        Some(match self.layer.mode {
            Mode::Draft { pull, angle } => {
                let d = dot(n, [pull.x as f32, pull.y as f32, pull.z as f32]);
                let limit = (angle as f32).to_radians().sin();
                if d > limit {
                    green
                } else if d < -limit {
                    red
                } else {
                    Color32::from_rgb(251, 204, 62)
                }
            }
            Mode::Overhang {
                direction,
                angle,
                angle_tolerance_deg,
            } => {
                let axis = [direction.x as f32, direction.y as f32, direction.z as f32];
                if dot(point(), axis) <= self.layer.floor
                    || dot(n, axis)
                        >= -((angle + angle_tolerance_deg).min(90.) as f32)
                            .to_radians()
                            .sin()
                {
                    return None;
                }
                red
            }
            Mode::Access { .. } => {
                if self.layer.visibility.as_ref()?.visible(point(), n) {
                    green
                } else {
                    red
                }
            }
            Mode::Zebra { stripes } => {
                let eye = self.axes.map(|a| a[2]);
                let reflected = 2. * dot(n, eye) * n[0] - eye[0];
                if (reflected * std::f32::consts::PI * stripes as f32).sin() > 0. {
                    Color32::from_gray(240)
                } else {
                    Color32::from_gray(32)
                }
            }
            Mode::Environment => {
                let q: Vec3 = std::array::from_fn(|j| dot(n, self.axes.map(|a| a[j])));
                let r = [
                    2. * q[2] * q[0],
                    2. * q[2] * q[1] - 0.18,
                    2. * q[2] * q[2] - 1.,
                ];
                let l = if r[1] < 0. {
                    [148., 180., 219.]
                } else {
                    [88., 80., 74.]
                };
                let light = (1. - (r[0].abs() - 0.58).abs() * 10.).max(0.) * r[2].max(0.);
                let [r, g, b] = l.map(|v| {
                    (v * (0.6 + 0.42 * r[1].abs())
                        + light * 155.
                        + 75. * (1. - r[1].abs() * 14.).max(0.)) as u8
                });
                Color32::from_rgb(r, g, b)
            }
            Mode::Curvature { radius } => {
                let v = val();
                if !v.is_finite() {
                    return None;
                }
                ramp(v * radius as f32)
            }
            Mode::Thickness {
                min, max, focus, ..
            } => {
                let d = val() as f64;
                if !d.is_finite() {
                    return None;
                }
                let hatch = (x + y) % 8 < 2;
                if below(d as f32, min as f32) {
                    Color32::from_gray(if hatch { 128 } else { 0 })
                } else if max.is_some_and(|m| below(m as f32, d as f32)) {
                    Color32::from_gray(if hatch { 150 } else { 255 })
                } else if focus {
                    return None;
                } else {
                    ramp((1. - (d - min) / (max.unwrap_or(2. * min) - min).max(1e-10)) as f32)
                }
            }
        })
    }
}
