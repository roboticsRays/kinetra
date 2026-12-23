//! Sample a periodic field in model space and clip it to the selected solid.
//! Consistent tetrahedra on every grid cell keep adjacent STL triangles stitched.
use super::*;
use modify::{Point, add, cross, dot, unit};
use std::f64::consts::TAU;
mod panel;
pub(super) use panel::State;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Recipe {
    source: u64,
    // Existing documents sampled in the assembly frame. New cells should
    // retain their orientation and phase when a joint moves their source.
    #[serde(default)]
    local_axes: bool,
    shape: usize,
    pitch: f64,
    rotation: Point,
    shift: Point,
    density: f64,
    end: f64,
    gradient: bool,
    along: Point,
    shell: f64,
    faces: Vec<u32>,
    depth: f64,
    blend: f64,
    local: f64,
    resolution: usize,
}
impl Default for Recipe {
    fn default() -> Self {
        Self {
            source: 0,
            local_axes: true,
            shape: 0,
            pitch: 8.,
            rotation: [0.; 3],
            shift: [0.; 3],
            density: 38.,
            end: 65.,
            gradient: false,
            along: [0., 0., 1.],
            shell: 0.,
            faces: vec![],
            depth: 1.,
            blend: 2.,
            local: 80.,
            resolution: 12,
        }
    }
}

struct Grid {
    size: [usize; 3],
    start: Point,
    step: f64,
    stride: [usize; 3],
    values: Vec<f64>,
}

fn coord(m: &Mesh, i: u32) -> Point {
    let p = m.positions[i as usize];
    [p.x, p.y, p.z]
}

impl Grid {
    fn new((lo, hi): BodyBox, r: &Recipe) -> Result<Self> {
        if !(0.001..=1e6).contains(&r.pitch)
            || !(6..=24).contains(&r.resolution)
            || !(1.0..=100.).contains(&r.density)
            || !(1.0..=100.).contains(&r.end)
            || !(1.0..=100.).contains(&r.local)
            || r.shape > 2
            || r.faces.len() > 128
        {
            return Err("Проверьте параметры ячейки".into());
        }
        let step = r.pitch / r.resolution as f64;
        let mut size = [0; 3];
        let mut start = [0.; 3];
        for i in 0..3 {
            let span = (hi[i] - lo[i]) / step;
            if !span.is_finite() || span > 4090. {
                return Err("Увеличьте размер ячейки".into());
            }
            if span < 1. {
                return Err(
                    "Уменьшите размер ячейки или повысьте разрешение для тонкой стенки".into(),
                );
            }
            size[i] = span.ceil() as usize + 4;
            // Keep grid vertices off planar faces and aligned edges.
            start[i] = lo[i] - step * (1.37127 + i as f64 * 0.03759);
        }
        let count = size.iter().product::<usize>();
        if count > 750000 {
            return Err(format!(
                "Слишком мелкая сетка ({count} узлов). Увеличьте шаг или понизьте разрешение"
            )
            .into());
        }
        Ok(Self {
            size,
            start,
            step,
            stride: [1, size[0], size[0] * size[1]],
            values: vec![0.; count],
        })
    }
    fn point(&self, i: usize) -> Point {
        std::array::from_fn(|j| {
            self.start[j] + self.step * ((i / self.stride[j]) % self.size[j]) as f64
        })
    }

    // Rasterise triangle intersections on three orthogonal stacks of rays.
    // Majority parity handles one stack grazing a seam. Keeping the closest
    // crossings also gives a local estimate of the distance to the boundary.
    fn distances(&self, m: &Mesh, faces: &[u32]) -> Result<Vec<(i8, f64, f64)>> {
        let mut out = vec![(0, f64::INFINITY, f64::INFINITY); self.values.len()];
        let mut work = 0usize;
        for axis in 0..3 {
            let u = (axis + 1) % 3;
            let v = (axis + 2) % 3;
            let mut rows = vec![Vec::<(f64, bool)>::new(); self.size[u] * self.size[v]];
            for (ti, t) in m.triangles.iter().enumerate() {
                let [a, b, c] = t.map(|i| coord(m, i));
                let ab = add(b, a, -1.);
                let ac = add(c, a, -1.);
                let det = ab[u] * ac[v] - ab[v] * ac[u];
                if det.abs() < 1e-14 {
                    continue;
                }
                let special =
                    !faces.is_empty() && m.tri_face.get(ti).is_some_and(|id| faces.contains(id));
                let range = |j: usize| {
                    let first =
                        ((a[j].min(b[j]).min(c[j]) - self.start[j]) / self.step).ceil() as usize;
                    let last =
                        ((a[j].max(b[j]).max(c[j]) - self.start[j]) / self.step).floor() as usize;
                    first..=last.min(self.size[j] - 1)
                };
                for y in range(v) {
                    let dy = self.start[v] + y as f64 * self.step - a[v];
                    for x in range(u) {
                        work += 1;
                        if work > 12000000 {
                            return Err("Слишком сложная поверхность. Понизьте разрешение".into());
                        }
                        let dx = self.start[u] + x as f64 * self.step - a[u];
                        let s = (dx * ac[v] - dy * ac[u]) / det;
                        let t = (ab[u] * dy - ab[v] * dx) / det;
                        if s >= -1e-10 && t >= -1e-10 && s + t <= 1. + 1e-10 {
                            rows[y * self.size[u] + x]
                                .push((a[axis] + s * ab[axis] + t * ac[axis], special));
                        }
                    }
                }
            }
            for (i, row) in rows.iter_mut().enumerate() {
                if row.is_empty() {
                    continue;
                }
                row.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                row.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-8 * self.step);
                if row.len() % 2 != 0 {
                    continue;
                }
                let mut k = 0;
                let start =
                    (i % self.size[u]) * self.stride[u] + (i / self.size[u]) * self.stride[v];
                for j in 0..self.size[axis] {
                    let p = self.start[axis] + j as f64 * self.step;
                    while k < row.len() && row[k].0 < p {
                        k += 1;
                    }
                    let (votes, dist, local) = &mut out[start + j * self.stride[axis]];
                    *votes += (k % 2) as i8;
                    for &(where_, special) in &row[k.saturating_sub(1)..(k + 1).min(row.len())] {
                        let d = (p - where_).abs();
                        *dist = dist.min(d);
                        if special {
                            *local = local.min(d);
                        }
                    }
                }
            }
        }
        Ok(out)
    }
    fn fill(&mut self, mesh: &Mesh, center: Point, r: &Recipe) -> Result<()> {
        let distances = self.distances(mesh, &r.faces)?;
        let dir = unit(r.along).ok_or("Задайте направление градиента")?;
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &mesh.positions {
            let t = dot([p.x, p.y, p.z], dir);
            lo = lo.min(t);
            hi = hi.max(t);
        }
        let angles = r.rotation.map(|a| (-a.to_radians()).sin_cos());
        let origin = add(center, r.shift, 1.);
        let table = thresholds(r.shape);
        for (i, (votes, d, local)) in distances.into_iter().enumerate() {
            let p = self.point(i);
            let mut q = add(p, origin, -1.);
            for j in (0..3).rev() {
                let (s, c) = angles[j];
                let (a, b) = ((j + 1) % 3, (j + 2) % 3);
                (q[a], q[b]) = (q[a] * c - q[b] * s, q[a] * s + q[b] * c);
            }
            let mut percent = r.density;
            if r.gradient {
                percent +=
                    (r.end - r.density) * ((dot(p, dir) - lo) / (hi - lo).max(1e-10)).clamp(0., 1.);
            }
            if local.is_finite() {
                let weight = (1. - (local - r.depth).max(0.) / r.blend.max(1e-8)).clamp(0., 1.);
                percent += (r.local - percent) * weight;
            }
            let a = (percent * 10.).round().clamp(0., 1000.) as usize;
            let f = field(q.map(|v| v * TAU / r.pitch), r.shape);
            let material = if a == 1000 {
                r.pitch
            } else {
                (table[a] - f) * r.pitch / TAU
            };
            let dist = if votes >= 2 { d } else { -d };
            let value = if r.shell > 0. {
                material.max(r.shell - dist)
            } else {
                material
            }
            .min(dist);
            // Bound outside values, keep exact isovalues off the grid nodes.
            self.values[i] = if value.abs() < self.step * 0.001 {
                self.step * 0.001
            } else {
                value.max(-self.step * 2.)
            };
        }
        Ok(())
    }

    fn triangulate(&self) -> Result<Mesh> {
        let mut mesh = Mesh::default();
        let [_, sy, sz] = self.stride;
        let offsets = [0, 1, sy, sy + 1, sz, sz + 1, sz + sy, sz + sy + 1];
        for z in 0..self.size[2] - 1 {
            for y in 0..self.size[1] - 1 {
                for x in 0..self.size[0] - 1 {
                    let start = x + y * sy + z * sz;
                    let cell = offsets.map(|i| start + i);
                    if cell
                        .iter()
                        .all(|i| (self.values[*i] > 0.) == (self.values[start] > 0.))
                    {
                        continue;
                    }
                    for (a, b) in [(1, 3), (3, 2), (2, 6), (6, 4), (4, 5), (5, 1)] {
                        self.tetra(&mut mesh, [cell[0], cell[a], cell[b], cell[7]]);
                    }
                    if mesh.triangles.len() > 950000 {
                        return Err(
                            "Свыше 950 000 треугольников. Увеличьте шаг или понизьте разрешение"
                                .into(),
                        );
                    }
                }
            }
        }
        if mesh.triangles.is_empty() {
            return Err("Заполнение пусто. Увеличьте плотность или разрешение".into());
        }
        Ok(mesh)
    }
    fn tetra(&self, mesh: &mut Mesh, ids: [usize; 4]) {
        let mut inside = [0; 4];
        let mut outside = [0; 4];
        let (mut n, mut m) = (0, 0);
        for id in ids {
            if self.values[id] > 0. {
                inside[n] = id;
                n += 1;
            } else {
                outside[m] = id;
                m += 1;
            }
        }
        if n == 0 || m == 0 {
            return;
        }
        let direction = add(self.point(outside[0]), self.point(inside[0]), -1.);
        let cut = |i: usize, j: usize| {
            let (a, b) = (inside[i], outside[j]);
            let p = self.point(a);
            add(
                p,
                add(self.point(b), p, -1.),
                self.values[a] / (self.values[a] - self.values[b]),
            )
        };
        let mut emit = |a: Point, mut b: Point, mut c: Point| {
            if dot(cross(add(b, a, -1.), add(c, a, -1.)), direction) < 0. {
                std::mem::swap(&mut b, &mut c);
            }
            let k = mesh.positions.len() as u32;
            for p in [a, b, c] {
                mesh.positions.push(p.into());
            }
            mesh.triangles.push([k, k + 1, k + 2]);
            mesh.tri_face.push(k / 3);
        };
        match n {
            1 => emit(cut(0, 0), cut(0, 1), cut(0, 2)),
            2 => {
                let (a, b, c, d) = (cut(0, 0), cut(0, 1), cut(1, 1), cut(1, 0));
                emit(a, b, c);
                emit(a, c, d);
            }
            _ => emit(cut(0, 0), cut(1, 0), cut(2, 0)),
        }
    }
}

fn field([x, y, z]: Point, shape: usize) -> f64 {
    if shape == 1 {
        let [a, b, c] = [x, y, z].map(|v| (v - TAU * (v / TAU).round()).abs());
        return (a * a + b * b).min(b * b + c * c).min(a * a + c * c).sqrt();
    }
    let ((a, b), (c, d), (e, f)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
    if shape == 2 {
        (a * c * e + a * d * f + b * c * f + b * d * e).abs()
    } else {
        (a * d + c * f + e * b).abs()
    }
}

// A quantile of a periodic cell corresponds to the requested volume fraction.
fn thresholds(shape: usize) -> &'static [f64; 1001] {
    use std::sync::OnceLock;
    static LUT: [OnceLock<[f64; 1001]>; 3] = [const { OnceLock::new() }; 3];
    LUT[shape].get_or_init(|| {
        let mut samples = Vec::new();
        for i in 0..32768 {
            let q = std::array::from_fn(|j| {
                (((i >> (5 * j)) & 31) as f64 + 0.173 * (1 + j) as f64) * TAU / 32.
            });
            samples.push(field(q, shape));
        }
        samples.sort_unstable_by(f64::total_cmp);
        std::array::from_fn(|i| samples[i * (samples.len() - 1) / 1000])
    })
}
fn generate(part: &Part, r: &Recipe) -> Result<Mesh> {
    let (mesh, bounds) = if r.local_axes {
        (part.local(), part.local_box)
    } else {
        (&part.mesh, part.world_box())
    };
    let bounds = bounds.ok_or("Нет габаритов")?;
    let mut grid = Grid::new(bounds, r)?;
    grid.fill(mesh, bounds.0, r)?;
    let mut cells = grid.triangulate()?;
    let pose = part.spec.component.pose;
    if r.local_axes && pose != assembly::Pose::default() {
        for p in &mut cells.positions {
            *p = pose.point([p.x, p.y, p.z]).into();
        }
        for n in &mut cells.normals {
            *n = pose.dir([n.x, n.y, n.z]).into();
        }
    }
    Ok(cells)
}
fn binary(m: &Mesh) -> Result<Vec<u8>> {
    let mut out = vec![0; 80];
    out.extend((m.triangles.len() as u32).to_le_bytes());
    for t in &m.triangles {
        let [a, b, c] = t.map(|i| coord(m, i).map(|p| p as f32 as f64));
        let normal = cross(add(b, a, -1.), add(c, a, -1.));
        let len = dot(normal, normal).sqrt();
        if len == 0. || !len.is_finite() {
            return Err("Вырожденная ячейка STL. Переместите тело ближе к началу координат или измените шаг".into());
        }
        let n = normal.map(|v| v / len);
        for p in [n, a, b, c] {
            for x in p {
                out.extend((x as f32).to_le_bytes());
            }
        }
        out.extend([0, 0]);
    }
    Ok(out)
}

mod rebuild;
#[cfg(test)]
mod tests {
    use super::*;
    fn check(m: &Mesh) -> f64 {
        let mut edges = std::collections::HashMap::new();
        let mut volume = 0.;
        for t in &m.triangles {
            let [a, b, c] = t.map(|i| coord(m, i).map(|p| p as f32 as f64));
            volume += dot(a, cross(b, c)) / 6.;
            for (p, q) in [(a, b), (b, c), (c, a)] {
                let (p, q) = (p.map(f64::to_bits), q.map(f64::to_bits));
                let e = edges.entry((p.min(q), p.max(q))).or_insert((0, 0));
                e.0 += 1;
                e.1 += if p < q { 1 } else { -1 };
            }
        }
        assert!(
            edges.values().all(|e| *e == (2, 0)),
            "{} open or inverted edges",
            edges.values().filter(|e| **e != (2, 0)).count()
        );
        volume
    }
    #[test]
    fn periodic_solids_are_closed() -> Result<()> {
        for (shape, key) in [(0, "box"), (1, "cylinder"), (2, "box")] {
            let p = Profile {
                base: Some(model3::Op::new(key, None)),
                model_id: 1,
                ..Default::default()
            }
            .make()?;
            let mut r = Recipe {
                shape,
                pitch: 10.,
                resolution: 10,
                density: 45.,
                ..Default::default()
            };
            let m = generate(&p, &r)?;
            let v = check(&m);
            let f = v / p.volume;
            assert!(f > 0.24 && f < 0.6, "{shape} {f}");
            let mesh = exchange::Stl::generated(1, "Решётка".into(), &binary(&m)?, r.clone())?;
            let saved = serde_json::to_string(&mesh)?;
            let loaded: exchange::Stl = serde_json::from_str(&saved)?;
            assert!(loaded == mesh);
            exchange::validate(std::slice::from_ref(&loaded))?;
            assert_eq!(
                loaded.display().next().unwrap().triangles.len(),
                m.triangles.len()
            );
            r.rotation = [7., 0., 12.];
            r.shift = [0.1, 0., 0.];
            r.gradient = true;
            r.end = 75.;
            r.faces = vec![0];
            r.shell = 1.5;
            let v2 = check(&generate(&p, &r)?);
            assert!(v2 > v && v2 < p.volume);
        }
        Ok(())
    }
}
