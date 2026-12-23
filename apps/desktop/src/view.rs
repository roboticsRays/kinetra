pub mod analysis;
mod caps;
pub use caps::CAP;
use eframe::egui::{Color32, ColorImage};
use solidarcad_contracts::Plate;
use solidcore_tess::Mesh;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Edges,
    Shaded,
    Wire,
    Hidden,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ground {
    #[default]
    Off,
    Ellipse,
    Projected,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lens {
    #[default]
    Parallel,
    Perspective,
    Hybrid,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Camera {
    pub yaw: f32,
    pub tilt: f32,
    pub zoom: f32,
    pub roll: f32,
    // Pan in fractions of the shorter viewport side, independent of DPI and render resolution.
    pub pan: [f32; 2],
    pub lens: Lens,
    /// Focal length on the viewport's virtual 24 mm short edge at 1x.
    pub focal_mm: f32,
    pub style: Style,
    pub occlusion: bool,
    pub ground: Ground,
    pub section: Option<(usize, f32, bool)>,
}
// The standard viewport has a 1.14 framing factor. Preserve the previous
// eye distance of d/0.62 for every camera saved without a focal length.
const DEFAULT_FOCAL: f32 = 0.78 * 1.14 * 24. / 0.62;
impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: -std::f32::consts::FRAC_PI_4,
            tilt: (1_f32 / 3_f32.sqrt()).acos(),
            zoom: 1.0,
            roll: 0.,
            pan: [0.; 2],
            lens: Lens::Parallel,
            focal_mm: DEFAULT_FOCAL,
            style: Style::Edges,
            occlusion: true,
            ground: Ground::Off,
            section: None,
        }
    }
}
impl Camera {
    pub fn rotate(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.009;
        self.tilt += dy * 0.009;
    }
    pub fn scale(&mut self, f: f32) {
        self.zoom_at(f, [0.; 2]);
    }
    pub fn zoom_at(&mut self, f: f32, at: [f32; 2]) {
        let next = (self.zoom * f).clamp(0.01, 128.);
        self.pan = std::array::from_fn(|i| {
            (at[i] + (self.pan[i] - at[i]) * next / self.zoom).clamp(-256., 256.)
        });
        self.zoom = next;
    }
    pub fn fit(&mut self) {
        self.pan = [0.; 2];
        self.zoom = 1.;
    }
    pub fn look(&mut self, [x, y, z]: [f32; 3]) {
        let len = x.hypot(y).hypot(z);
        if len < 1e-6 {
            return;
        }
        self.tilt = (z / len).clamp(-1., 1.).acos();
        self.yaw = if x.hypot(y) < 1e-6 {
            0.
        } else {
            (-x).atan2(-y)
        };
        self.roll = 0.;
    }
    pub fn perspective(self) -> bool {
        self.lens == Lens::Perspective
            || self.lens == Lens::Hybrid && self.project_axes().iter().all(|v| v[2].abs() < 0.99999)
    }
    pub fn project_axes(self) -> [[f32; 3]; 3] {
        [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|dir| self.project(dir))
    }
    pub fn valid(self) -> bool {
        (0.01..=128.).contains(&self.zoom)
            && (18.0..=300.).contains(&self.focal_mm)
            && self.pan.iter().all(|v| v.abs() <= 256.)
            && [self.tilt, self.yaw, self.roll]
                .iter()
                .all(|v| v.is_finite())
            && self
                .section
                .is_none_or(|(a, t, _)| a < 3 && (0.0..=1.0).contains(&t))
    }
    pub fn turned(mut self, yaw: f32, tilt: f32) -> Self {
        self.yaw = yaw;
        self.tilt = tilt;
        self.roll = 0.;
        self
    }
    pub fn project(&self, point: [f32; 3]) -> [f32; 3] {
        Rotation::new(*self).project(point)
    }
}

// Keep the arithmetic order identical for drawing and picking. A scene can
// project hundreds of thousands of positions and normals at the same angles.
#[derive(Clone, Copy)]
struct Rotation([(f32, f32); 3]);
impl Rotation {
    fn new(camera: Camera) -> Self {
        Self([camera.yaw, camera.tilt, camera.roll].map(f32::sin_cos))
    }
    #[inline]
    fn project(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let [(s, c), (a, b), (sr, cr)] = self.0;
        let v = s * x + c * y;
        let (u, w) = (c * x - s * y, -b * v - a * z);
        [cr * u - sr * w, sr * u + cr * w, b * z - a * v]
    }
}

/// A shared transform for shaded triangles, edge hits, sketches and extrude picks.
/// Depth uses the same perspective divisor so screen interpolation stays linear.
#[derive(Clone, Copy)]
pub struct Projection {
    pub center: [f32; 3],
    pub scale: f32,
    pub origin: [f32; 2],
    camera: Camera,
    rotation: Rotation,
    pub(crate) inv_eye: f32,
    pub(crate) diameter: f32,
    pub clip: Option<(usize, f64, bool)>,
}
impl Projection {
    pub fn new(cam: Camera, [w, h]: [f32; 2], lo: [f32; 3], hi: [f32; 3]) -> Self {
        let d = (hi[0] - lo[0])
            .hypot(hi[1] - lo[1])
            .hypot(hi[2] - lo[2])
            .max(0.001);
        let m = w.min(h);
        Self {
            center: std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5),
            scale: cam.zoom * 0.78 * m / d,
            origin: [w * 0.5 + cam.pan[0] * m, h * 0.5 + cam.pan[1] * m],
            camera: cam,
            rotation: Rotation::new(cam),
            diameter: d,
            clip: cam
                .section
                .filter(|x| x.0 < 3)
                .map(|(i, f, b)| (i, (lo[i] + (hi[i] - lo[i]) * f) as f64, b)),
            inv_eye: if cam.perspective() {
                0.62 / d * (DEFAULT_FOCAL / cam.focal_mm)
            } else {
                0.
            },
        }
    }
    /// Ray starts in front of the scene bounding sphere, even with an orthographic lens.
    pub fn ray(&self, xy: [f32; 2]) -> ([f64; 3], [f64; 3]) {
        let [u, v] =
            std::array::from_fn(|i| (xy[i] as f64 - self.origin[i] as f64) / self.scale as f64);
        let axes = self.camera.project_axes();
        let base: [f64; 3] = std::array::from_fn(|i| axes[i][0] as f64 * u + axes[i][1] as f64 * v);
        let d: [f64; 3] =
            std::array::from_fn(|i| base[i] * self.inv_eye as f64 - axes[i][2] as f64);
        let z = if self.inv_eye > 0. {
            1. / self.inv_eye as f64
        } else {
            self.diameter as f64
        };
        let point = std::array::from_fn(|i| self.center[i] as f64 + base[i] - d[i] * z);
        let l = d[0].hypot(d[1]).hypot(d[2]);
        (point, d.map(|a| a / l))
    }
    /// Undo perspective foreshortening for a screen-space segment parameter.
    pub fn world_fraction(&self, a: [f64; 3], b: [f64; 3], t: f64) -> f64 {
        if self.inv_eye == 0. {
            return t;
        }
        let divisor = |q: [f64; 3]| {
            let z = self
                .rotation
                .project(std::array::from_fn(|i| q[i] as f32 - self.center[i]))[2];
            (1. - z * self.inv_eye).max(0.01) as f64
        };
        let w = t * divisor(a);
        w / (w + (1. - t) * divisor(b))
    }
    #[inline]
    pub fn point(&self, point: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = self
            .rotation
            .project(std::array::from_fn(|i| point[i] - self.center[i]));
        let k = self.scale / (1. - z * self.inv_eye).max(0.01);
        [self.origin[0] + x * k, self.origin[1] + y * k, z * k]
    }
}

// Depth-tested software rendering. Cache until camera or model changes.
pub fn render(mesh: &Mesh, p: Plate, cam: Camera, [w, h]: [usize; 2]) -> ColorImage {
    let _ = p;
    scene(&[(mesh, true)], cam, [w, h], None).0
}
pub fn scene(
    parts: &[(&Mesh, bool)],
    cam: Camera,
    [w, h]: [usize; 2],
    highlight: Option<(usize, u32)>,
) -> (ColorImage, Vec<(u32, u32)>) {
    scene_edges(parts, cam, [w, h], highlight, None)
}
pub fn scene_edges(
    parts: &[(&Mesh, bool)],
    cam: Camera,
    [w, h]: [usize; 2],
    highlight: Option<(usize, u32)>,
    pick: Option<(&[usize], &mut Vec<(usize, usize)>)>,
) -> (ColorImage, Vec<(u32, u32)>) {
    scene_framed(parts, cam, [w, h], highlight, pick, None)
}

#[derive(Default, Clone)]
pub struct Finish {
    pub analysis: Option<analysis::Layer>,
    pub base: Option<[u8; 4]>,
    pub faces: std::collections::BTreeMap<u32, [u8; 4]>,
    pub no_edges: bool,
    pub triangles: bool,
    pub opacity: Option<u8>,
}
pub fn scene_framed(
    parts: &[(&Mesh, bool)],
    cam: Camera,
    [w, h]: [usize; 2],
    highlight: Option<(usize, u32)>,
    pick: Option<(&[usize], &mut Vec<(usize, usize)>)>,
    frame: Option<([f32; 3], [f32; 3])>,
) -> (ColorImage, Vec<(u32, u32)>) {
    scene_finished(parts, cam, [w, h], highlight, pick, frame, &[])
}

// Long, thin triangles occur on caps and cylindrical walls. Clip each
// scanline before entering the depth / shading loop. The original barycentric
// test still owns coverage (including boundary pixels and picking).
struct RowSpans {
    first: usize,
    end: usize,
    edges: Option<[[f64; 4]; 3]>,
}
impl RowSpans {
    fn new([a, b, c]: [[f32; 3]; 3], w: usize) -> Self {
        let first = a[0].min(b[0]).min(c[0]) as usize;
        let end = (a[0].max(b[0]).max(c[0]).ceil() as usize).min(w);
        let mut spans = Self {
            first,
            end,
            edges: None,
        };
        if end.saturating_sub(first) <= 16 {
            return spans;
        }
        let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
        let [ex, ey] = [c[0] - a[0], c[1] - a[1]];
        let det = (dx * ey - dy * ex).abs();
        // Expand enough to cover the renderer's edge tolerance and floating
        // point cancellation. Fall back to the full row for degenerate cases.
        let error =
            0.00002 + 16. * f32::EPSILON * (dx.abs() + ex.abs()) * (dy.abs() + ey.abs()) / det;
        if !(error < 0.01) {
            return spans;
        }
        let mut pts = [a, b, c].map(|p| [p[0] as f64, p[1] as f64]);
        for i in 0..2 {
            let sum = pts[0][i] + pts[1][i] + pts[2][i];
            for v in &mut pts {
                v[i] += (3. * v[i] - sum) * error as f64;
            }
        }
        pts.sort_by(|p, q| p[1].total_cmp(&q[1]));
        let edge = |p: [f64; 2], q: [f64; 2]| [p[0], p[1], q[1], (q[0] - p[0]) / (q[1] - p[1])];
        spans.edges = Some([
            edge(pts[0], pts[2]),
            edge(pts[0], pts[1]),
            edge(pts[1], pts[2]),
        ]);
        spans
    }
    #[inline]
    fn row(&self, y: usize) -> std::ops::Range<usize> {
        let Some([full, top, bottom]) = &self.edges else {
            return self.first..self.end;
        };
        let y = y as f64 + 0.5;
        let short = if y < top[2] { top } else { bottom };
        if y <= full[1] || y >= full[2] || short[2] <= short[1] {
            return self.first..self.end;
        }
        let x = |e: &[f64; 4]| e[0] + (y - e[1]) * e[3];
        let (p, q) = (x(full), x(short));
        self.first.max((p.min(q) - 1.) as usize)..self.end.min((p.max(q) + 1.5) as usize)
    }
}

#[test]
fn scanline_clipping_preserves_covered_pixels() {
    // Include pixel-centred horizontal edges, reversed winding, offscreen
    // vertices, and nearly degenerate fans at different zoom factors.
    let mut random = 17u32;
    let mut number = || {
        random = random.wrapping_mul(1664525).wrapping_add(1013904223);
        (random >> 16) as f32 / 256. - 80.
    };
    for i in 0..512 {
        let [a, mut b, mut c] = std::array::from_fn(|_| [number(), number(), 0.]);
        match i % 4 {
            0 => {
                b[1] = 18.5;
                c[1] = 18.5;
            }
            1 => {
                c[0] = b[0] + 0.03;
                c[1] = b[1] - 0.04;
            }
            2 => {
                c[0] *= 90.;
                c[1] *= 90.;
            }
            _ => {}
        }
        let spans = RowSpans::new([a, b, c], 100);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let (ex, ey) = (c[0] - a[0], c[1] - a[1]);
        let det = dx * ey - dy * ex;
        if det.abs() < 1e-5 {
            continue;
        }
        for y in 0..80 {
            let row = spans.row(y);
            for x in spans.first..spans.end {
                let u = x as f32 + 0.5 - a[0];
                let v = y as f32 + 0.5 - a[1];
                let s = (u * ey - v * ex) / det;
                let t = (dx * v - dy * u) / det;
                if s >= -0.00001 && t >= -0.00001 && s + t <= 1.00001 {
                    assert!(row.contains(&x), "missed {x},{y} at {i}");
                }
            }
        }
    }
}

pub fn scene_finished(
    parts: &[(&Mesh, bool)],
    cam: Camera,
    [w, h]: [usize; 2],
    highlight: Option<(usize, u32)>,
    pick: Option<(&[usize], &mut Vec<(usize, usize)>)>,
    frame: Option<([f32; 3], [f32; 3])>,
    finishes: &[Finish],
) -> (ColorImage, Vec<(u32, u32)>) {
    let (lo, hi) = frame.unwrap_or_else(|| scene_bounds(parts));
    let projection = Projection::new(cam, [w as f32, h as f32], lo, hi);
    rasterize(
        parts,
        projection,
        [w, h],
        highlight,
        pick,
        (lo, hi),
        finishes,
    )
}

pub(crate) fn scene_bounds(parts: &[(&Mesh, bool)]) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for (m, _) in parts {
        for q in &m.positions {
            for (i, v) in [q.x as f32, q.y as f32, q.z as f32].into_iter().enumerate() {
                lo[i] = lo[i].min(v);
                hi[i] = hi[i].max(v);
            }
        }
    }
    (lo, hi)
}

/// Render in the sketch's own orthographic coordinates, bypassing camera auto-fit.
pub fn sketch_model(
    parts: &[(&Mesh, bool)],
    size: [usize; 2],
    [u, _, normal, center]: [[f64; 3]; 4],
    origin: [f32; 2],
    scale: f32,
) -> (ColorImage, Vec<(u32, u32)>) {
    let mut camera = Camera {
        occlusion: false,
        ..Default::default()
    };
    camera.look(normal.map(|n| n as f32));
    let [x, y, _] = camera.project(u.map(|v| v as f32));
    camera.roll = -y.atan2(x);
    let (lo, hi) = scene_bounds(parts);
    let mut projection = Projection::new(camera, size.map(|n| n as f32), lo, hi);
    projection.center = center.map(|v| v as f32);
    projection.origin = origin;
    projection.scale = scale;
    let neutral = Finish {
        base: Some([166, 178, 181, 255]),
        ..Default::default()
    };
    rasterize(
        parts,
        projection,
        size,
        None,
        None,
        (lo, hi),
        &vec![neutral; parts.len()],
    )
}

fn rasterize(
    parts: &[(&Mesh, bool)],
    projection: Projection,
    [w, h]: [usize; 2],
    highlight: Option<(usize, u32)>,
    mut pick: Option<(&[usize], &mut Vec<(usize, usize)>)>,
    (lo, hi): ([f32; 3], [f32; 3]),
    finishes: &[Finish],
) -> (ColorImage, Vec<(u32, u32)>) {
    let mut hits = vec![(u32::MAX, 0); w * h];
    let mut image = ColorImage::new([w, h], Color32::TRANSPARENT);
    let mut depth = vec![f32::NEG_INFINITY; w * h];
    if parts.is_empty() || w < 3 || h < 3 {
        return (image, hits);
    }
    let cam = projection.camera;
    let section = cam
        .section
        .filter(|(axis, _, _)| *axis < 3)
        .map(|(axis, t, reverse)| {
            let p = lo[axis] + (hi[axis] - lo[axis]) * t;
            (axis, p, if reverse { -1. } else { 1. })
        });
    if cam.ground != Ground::Off
        && cam.tilt.cos() > 0.01
        && section.is_none()
        && cam.style != Style::Wire
    {
        // Rasterize directly into the background. Shadows never enter the depth or pick buffers.
        let mut fill = |[a, b, c]: [[f32; 3]; 3]| {
            let [u, v] = [b[0] - a[0], b[1] - a[1]];
            let [s, t] = [c[0] - a[0], c[1] - a[1]];
            let det = u * t - v * s;
            if det.abs() < 1e-5 {
                return;
            }
            let bounds = |i: usize, n: usize| {
                a[i].min(b[i]).min(c[i]) as usize..(a[i].max(b[i]).max(c[i]).ceil() as usize).min(n)
            };
            let spans = RowSpans::new([a,b,c],w);
            for y in bounds(1, h) {
                for x in spans.row(y) {
                    let dx = x as f32 + 0.5 - a[0];
                    let dy = y as f32 + 0.5 - a[1];
                    let k = (dx * t - dy * s) / det;
                    let l = (u * dy - v * dx) / det;
                    if k >= -0.00001 && l >= -0.00001 && k + l <= 1.00001 {
                        let opacity=if cam.ground==Ground::Ellipse{
                            (72.*(1.-(k+l).powi(2)).max(0.).powi(2)) as u8
                        }else{42};
                        image.pixels[y * w + x] = Color32::from_rgba_unmultiplied(35, 51, 68, opacity);
                    }
                }
            }
        };
        if cam.ground == Ground::Ellipse {
            let [x, y, _] = projection.center;
            let edge = |i| {
                let a = i as f32 * std::f32::consts::TAU / 64.;
                projection.point([
                    x + 0.65 * (hi[0] - lo[0]) * a.cos(),
                    y + 0.65 * (hi[1] - lo[1]) * a.sin(),
                    lo[2],
                ])
            };
            for i in 0..64 {
                fill([projection.point([x, y, lo[2]]), edge(i), edge(i + 1)]);
            }
        } else {
            for (m, _) in parts {
                let shadows: Vec<_> = m
                    .positions
                    .iter()
                    .map(|q| {
                        let dz = q.z as f32 - lo[2];
                        projection.point([q.x as f32 + 0.48 * dz, q.y as f32 + 0.29 * dz, lo[2]])
                    })
                    .collect();
                for face in &m.triangles {
                    fill(face.map(|i| shadows[i as usize]));
                }
            }
        }
    }
    // Keep an opaque depth buffer under the frontmost translucent surface.
    // Allocate the extra layer only for documents containing transparency.
    let transparent = finishes.iter().any(|f| {
        f.opacity.is_some_and(|x| x < 255)
            || f.base.iter().chain(f.faces.values()).any(|c| c[3] < 255)
    });
    // Z is measured in projected pixels. Two independently triangulated
    // copies of a plane can differ by a few f32 ulps after projection.
    // Resolve only the tie band by selection, never by tessellation order.
    let z_eps = 8.0 * f32::EPSILON * (projection.diameter * projection.scale).max(w.max(h) as f32);
    let mut under = transparent.then(|| (depth.clone(), image.pixels.clone()));
    let plain = Finish::default();
    for (idx, &(mesh, selected)) in parts.iter().enumerate() {
        let finish = finishes.get(idx).unwrap_or(&plain);
        let vertices: Vec<_> = mesh
            .positions
            .iter()
            .map(|q| projection.point([q.x as f32, q.y as f32, q.z as f32]))
            .collect();
        // Interpolate the lighting across each smooth B-rep face. The tessellator
        // keeps separate normals for vertices on opposite sides of a sharp edge.
        let lights: Vec<f32> = mesh
            .normals
            .iter()
            .map(|q| {
                let [x, y, z] = projection.rotation.project([q.x as f32, q.y as f32, q.z as f32]);
                let diffuse = (-0.36 * x - 0.64 * y + 0.69 * z).max(0.);
                let sheen = (-0.5 * x + 0.41 * y + 0.76 * z).max(0.).powi(24);
                (0.50 + 0.53 * diffuse + 0.36 * sheen).min(1.14)
            })
            .collect();
        for (tid, tri) in mesh.triangles.iter().enumerate() {
            let face = mesh.tri_face[tid];
            let cut = section.map(|(axis, plane, sign)| {
                tri.map(|i| {
                    let q = mesh.positions[i as usize];
                    let p = [q.x as f32, q.y as f32, q.z as f32];
                    let z = projection.rotation.project(std::array::from_fn(|k| p[k] - projection.center[k]))[2];
                    sign * (p[axis] - plane) / (1. - z * projection.inv_eye).max(0.01)
                })
            });
            if cut.is_some_and(|samples| samples.into_iter().all(|v| v > 0.)) {
                continue;
            }
            let [a, b, c] = tri.map(|i| vertices[i as usize]);
            let y0 = a[1].min(b[1]).min(c[1]) as usize;
            let y1 = (a[1].max(b[1]).max(c[1]).ceil() as usize).min(h);
            if y0 >= y1 || a[0].min(b[0]).min(c[0]) >= w as f32 || a[0].max(b[0]).max(c[0]) <= 0. {
                continue;
            }
            let [dx, dy, dz] = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let [ex, ey, ez] = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let det = dx * ey - dy * ex;
            if det.abs() < 1e-6 {
                continue;
            }
            let [la, lb, lc] = if lights.len() == vertices.len() {
                tri.map(|i| lights[i as usize])
            } else {
                let nx = dy * ez - dz * ey;
                let ny = dz * ex - dx * ez;
                let n = nx.hypot(ny).hypot(det);
                let flat = (0.55 + 0.52 * det.signum() * (-0.25 * nx - 0.60 * ny + 0.76 * det) / n)
                    .clamp(0.32, 1.05);
                tri.map(|i| lights.get(i as usize).copied().unwrap_or(flat))
            };
            let analysis = finish
                .analysis
                .as_ref()
                .map(|layer| layer.triangle(mesh, tri.map(|i| i as u32), &projection));
            let paint = finish.faces.get(&face).copied().or(finish.base);
            let alpha = finish
                .opacity
                .unwrap_or_else(|| paint.map_or(255, |c| c[3]));
            let line = if finish.triangles {
                Some(
                    [ex.hypot(ey), dx.hypot(dy), (ex - dx).hypot(ey - dy)]
                        .map(|v| 0.62 * v / det.abs()),
                )
            } else {
                None
            };
            let [red, green, blue] = if let Some([r, g, b, _]) = paint {
                [r, g, b].map(|c| c as f32)
            } else if !selected {
                [177., 192., 214.]
            } else if parts.len() > 1 {
                [64., 137., 243.]
            } else {
                [190., 210., 231.]
            };
            let spans = RowSpans::new([a,b,c],w);
            for y in y0..y1 {
                for x in spans.row(y) {
                    let u = x as f32 + 0.5 - a[0];
                    let v = y as f32 + 0.5 - a[1];
                    let s = (u * ey - v * ex) / det;
                    let t = (dx * v - dy * u) / det;
                    if s < -0.00001 || t < -0.00001 || s + t > 1.00001 {
                        continue;
                    }
                    if cut.is_some_and(|[a, b, c]| a + s * (b - a) + t * (c - a) > 0.) {
                        continue;
                    }
                    let z = a[2] + s * dz + t * ez;
                    let k = y * w + x;
                    let dz_front = z - depth[k];
                    let front = if !depth[k].is_finite() || dz_front.abs() > z_eps {
                        dz_front > 0.
                    } else {
                        let (old, old_face) = hits[k];
                        let prev = old as usize;
                        // Retain original indices for picking, including through glass.
                        (highlight == Some((idx, face)), selected)
                            > (highlight == Some((prev, old_face)), parts[prev].1)
                    };
                    let opaque = alpha == 255
                        && under
                            .as_ref()
                            .is_some_and(|(d, _)| z > d[k] + z_eps || (front && z >= d[k] - z_eps));
                    if !front && !opaque {
                        continue;
                    }
                    let light = la + s * (lb - la) + t * (lc - la);
                    let color = if line
                        .is_some_and(|[ds, dt, du]| s < ds || t < dt || 1. - s - t < du)
                    {
                        Color32::from_rgb(27, 52, 68)
                    } else if let Some(color) = analysis.as_ref().and_then(|a| a.shade(s, t, x, y))
                    {
                        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
                    } else if highlight == Some((idx, face)) && paint.is_some() {
                        Color32::from_rgb(
                            (red * light * 0.72 + 16.) as u8,
                            (green * light * 0.72 + 38.) as u8,
                            (blue * light * 0.72 + 70.) as u8,
                        )
                    } else if highlight == Some((idx, face)) {
                        Color32::from_rgb(55, 134, 250)
                    } else {
                        Color32::from_rgba_unmultiplied(
                            (red * light) as u8,
                            (green * light) as u8,
                            (blue * light) as u8,
                            alpha,
                        )
                    };
                    if let Some((d, pixels)) = &mut under
                        && opaque
                    {
                        d[k] = z;
                        pixels[k] = color;
                    }
                    if front {
                        depth[k] = z;
                        hits[k] = (idx as u32, face);
                        image.pixels[k] = color;
                    }
                }
            }
        }
        if section.is_some() && cam.style != Style::Wire {
            caps::fill(
                mesh,
                &projection,
                idx,
                selected,
                finish,
                &mut image,
                &mut depth,
                &mut hits,
                under.as_mut(),
                z_eps,
            );
        }
    }
    if let Some((_, pixels)) = under {
        for (i, c) in image.pixels.iter_mut().enumerate() {
            if hits[i].0 != u32::MAX && c.a() < 255 {
                *c = pixels[i].blend(*c);
            }
        }
    }
    if cam.style != Style::Shaded {
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let k = y * w + x;
                if depth[k].is_finite()
                    && !finishes.get(hits[k].0 as usize).is_some_and(|f| f.no_edges)
                    && image.pixels[k].a() > 0
                    && [k - 1, k + 1, k - w, k + w]
                        .iter()
                        .any(|&i| hits[k] != hits[i] && depth[k] - depth[i] > 3.0)
                {
                    image.pixels[k] = if parts[hits[k].0 as usize].1
                        && finishes
                            .get(hits[k].0 as usize)
                            .is_some_and(|f| f.base.is_some() || !f.faces.is_empty())
                    {
                        Color32::from_rgb(0, 104, 235)
                    } else {
                        Color32::from_rgb(59, 85, 121)
                    };
                }
            }
        }
    }
    // Short-range depth sampling darkens recessed surfaces without modifying hit IDs.
    let radius = (w.min(h) / 90).clamp(2, 14);
    if cam.occlusion && w > radius * 2 && h > radius * 2 {
        for y in radius..h - radius {
            for x in radius..w - radius {
                let k = y * w + x;
                if !depth[k].is_finite() {
                    continue;
                }
                let mut blocked = 0.;
                for d in [radius, radius * w, radius * (w - 1), radius * (w + 1)] {
                    for j in [k + d, k - d] {
                        if hits[j] != hits[k] && depth[j] - depth[k] > radius as f32 * 0.9 {
                            blocked += 0.044;
                        }
                    }
                }
                if blocked > 0. && image.pixels[k].a() == 255 {
                    let [r, g, b, _] = image.pixels[k].to_array();
                    let f = 1. - blocked;
                    image.pixels[k] = Color32::from_rgb(
                        (r as f32 * f) as u8,
                        (g as f32 * f) as u8,
                        (b as f32 * f) as u8,
                    );
                }
            }
        }
    }
    if cam.style == Style::Wire {
        image.pixels.fill(Color32::TRANSPARENT);
    }
    let editing = pick.is_some();
    let mut unused = Vec::new();
    if editing || cam.style != Style::Shaded {
        let (picked, visible) = pick.take().unwrap_or((&[], &mut unused));
        visible.clear();
        for (idx, &(mesh, selected)) in parts.iter().enumerate() {
            let style = finishes.get(idx).unwrap_or(&plain);
            if style.no_edges && !(editing && selected) {
                continue;
            }
            if !selected && cam.style == Style::Shaded {
                continue;
            }
            for (id, line) in mesh.edges.iter().enumerate() {
                if mesh.seams.get(id) == Some(&true) || mesh.smooth_edges.get(id) == Some(&true) {
                    continue;
                }
                let active = selected && picked.contains(&id);
                for pair in line.windows(2) {
                    let mut pair = [pair[0], pair[1]];
                    if let Some((axis, plane, sign)) = section {
                        let [a, b] = pair.map(|q| sign * ([q.x, q.y, q.z][axis] as f32 - plane));
                        if a > 0. && b > 0. {
                            continue;
                        }
                        if (a > 0.) != (b > 0.) {
                            let t = (a / (a - b)) as f64;
                            let (a0, b0) = (pair[0], pair[1]);
                            let i = usize::from(b > 0.);
                            pair[i].x = a0.x + (b0.x - a0.x) * t;
                            pair[i].y = a0.y + (b0.y - a0.y) * t;
                            pair[i].z = a0.z + (b0.z - a0.z) * t;
                        }
                    }
                    let [a, b] = [0, 1].map(|j| {
                        let q = pair[j];
                        projection.point([q.x as f32, q.y as f32, q.z as f32])
                    });
                    if (0..2).any(|axis| {
                        a[axis].max(b[axis]) < 0. || a[axis].min(b[axis]) >= [w, h][axis] as f32
                    }) {
                        continue;
                    }
                    let steps = (a[0] - b[0]).hypot(a[1] - b[1]).ceil().max(1.) as usize;
                    for j in 0..=steps {
                        let t = j as f32 / steps as f32;
                        let [x, y, z]: [f32; 3] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
                        let (x, y) = (x.floor() as i32, y.floor() as i32);
                        if x < 1 || y < 1 || x >= w as i32 - 1 || y >= h as i32 - 1 {
                            continue;
                        }
                        let k = y as usize * w + x as usize;
                        let seen = depth[k] <= z + 3.
                            && [k, k - 1, k + 1, k - w, k + w]
                                .iter()
                                .any(|&p| hits[p].0 == idx as u32 && (depth[p] - z).abs() < 2.5);
                        if !seen
                            && !(cam.style == Style::Wire
                                || cam.style == Style::Hidden && (x + y).rem_euclid(10) < 5)
                        {
                            continue;
                        }
                        if editing && selected && seen && !mesh.display_only_edges {
                            visible.push((k, id));
                        }
                        let active = active && seen;
                        let radius: i32 = if active {
                            4
                        } else if editing && selected {
                            1
                        } else {
                            0
                        };
                        for dy in -radius..=radius {
                            for dx in -radius..=radius {
                                if dx * dx + dy * dy > radius * radius
                                    || x + dx < 0
                                    || y + dy < 0
                                    || x + dx >= w as i32
                                    || y + dy >= h as i32
                                {
                                    continue;
                                }
                                image.pixels[(y + dy) as usize * w + (x + dx) as usize] = if active
                                {
                                    Color32::from_rgb(255, 154, 25)
                                } else {
                                    if !seen && cam.style == Style::Hidden {
                                        Color32::from_rgb(127, 149, 173)
                                    } else {
                                        if selected
                                            && (style.base.is_some() || !style.faces.is_empty())
                                        {
                                            Color32::from_rgb(0, 104, 235)
                                        } else {
                                            Color32::from_rgb(25, 65, 99)
                                        }
                                    }
                                };
                            }
                        }
                    }
                }
            }
        }
    }
    (image, hits)
}

/// Composite isolated geometry over its surroundings. Both passes share the
/// same bounds. Picking through a faded face must retain the inner face ID.
pub fn isolate(
    parts: &[(&Mesh, bool)],
    active: usize,
    cam: Camera,
    size: [usize; 2],
    wire: bool,
    pick_other: bool,
    face: Option<u32>,
    finishes: &[Finish],
    edges: Option<(&[usize], &mut Vec<(usize, usize)>)>,
) -> (ColorImage, Vec<(u32, u32)>) {
    let frame = Some(scene_bounds(parts));
    let (others, full) = scene_finished(
        parts,
        Camera {
            style: if wire { Style::Wire } else { cam.style },
            ground: Ground::Off,
            ..cam
        },
        size,
        None,
        None,
        frame,
        finishes,
    );
    let (mut front, mut hits) = scene_finished(
        &[(parts[active].0, true)],
        cam,
        size,
        face.map(|id| (0, id)),
        edges,
        frame,
        finishes.get(active..=active).unwrap_or_default(),
    );
    for (i, &hit) in full.iter().enumerate() {
        if hits[i].0 != u32::MAX {
            hits[i].0 = active as u32;
        }
        if hit.0 != active as u32 {
            let col = others.pixels[i].linear_multiply(if wire { 0.75 } else { 0.24 });
            front.pixels[i] = front.pixels[i].blend(col);
        }
    }
    (front, if pick_other { full } else { hits })
}
