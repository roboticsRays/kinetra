//! Section overlay. Intersect the actual scene triangles, then fill alternate
//! intervals in each screen scanline. Concavities and through holes stay open.
use super::*;

pub const CAP: u32 = u32::MAX;

#[allow(clippy::too_many_arguments)]
pub(super) fn fill(
    mesh: &Mesh,
    projection: &Projection,
    index: usize,
    selected: bool,
    finish: &Finish,
    image: &mut ColorImage,
    depth: &mut [f32],
    hits: &mut [(u32, u32)],
    mut under: Option<&mut (Vec<f32>, Vec<Color32>)>,
    eps: f32,
) {
    let Some((axis, level, reverse)) = projection.clip else {
        return;
    };
    let [w, h] = image.size;
    let sign = if reverse { -1.0 } else { 1.0 };
    let dist = |q: [f64; 3]| sign * (q[axis] - level);
    let at = |i: usize| {
        let p = mesh.positions[i];
        [p.x, p.y, p.z]
    };
    // A tangent plane on the outer face leaves no interior to cap.
    if !mesh.positions.iter().any(|q| dist([q.x, q.y, q.z]) < -1e-8)
        || !mesh.positions.iter().any(|q| dist([q.x, q.y, q.z]) > 1e-8)
    {
        return;
    }
    let mut rows = vec![Vec::<(f32, f32)>::new(); h];
    for tri in &mesh.triangles {
        let q = tri.map(|i| at(i as usize));
        let d = q.map(dist);
        let mut segment = [[0.; 3]; 2];
        let mut n = 0;
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            if (d[i] > 0.) == (d[j] > 0.) {
                continue;
            }
            let t = d[i] / (d[i] - d[j]);
            let pt = std::array::from_fn(|k| (q[i][k] + t * (q[j][k] - q[i][k])) as f32);
            segment[n] = projection.point(pt);
            n += 1;
        }
        if n != 2 {
            continue;
        }
        let [mut a, mut b] = segment;
        if a[1] > b[1] {
            std::mem::swap(&mut a, &mut b);
        }
        // Lower endpoint inclusive, upper endpoint exclusive. A shared
        // vertex on a pixel centre must count exactly once per crossing.
        let first = (a[1] - 0.5).ceil() as usize;
        let last = (b[1] - 0.5).ceil() as usize;
        for (y, r) in rows.iter_mut().enumerate().take(last).skip(first) {
            let t = (y as f32 + 0.5 - a[1]) / (b[1] - a[1]);
            r.push((a[0] + t * (b[0] - a[0]), a[2] + t * (b[2] - a[2])));
        }
    }
    let [r, g, b, a] = finish.base.unwrap_or(if selected {
        [86, 157, 247, 255]
    } else {
        [190, 205, 224, 255]
    });
    let alpha = finish.opacity.unwrap_or(a);
    let base = Color32::from_rgba_unmultiplied(r, g, b, alpha);
    let hatch = Color32::from_rgba_unmultiplied(r / 2, g / 2, b / 2, alpha);
    for (y, mut row) in rows.into_iter().enumerate() {
        row.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        if row.len() % 2 != 0 {
            continue;
        }
        for pair in row.chunks_exact(2) {
            let [(x0, z0), (x1, z1)] = [pair[0], pair[1]];
            let first = (x0 - 0.5).ceil() as usize;
            let last = (x1 - 0.5).ceil() as usize;
            for x in first..last.min(w) {
                let t = (x as f32 + 0.5 - x0) / (x1 - x0);
                let z = z0 + t * (z1 - z0);
                let k = y * w + x;
                let paint = if ((if index % 2 == 0 { x + y } else { x + h - y }) % 10) < 2 {
                    hatch
                } else {
                    base
                };
                if alpha == 255
                    && let Some((d, c)) = under.as_mut()
                    && z > d[k] + eps
                {
                    d[k] = z;
                    c[k] = paint;
                }
                if z > depth[k] + eps
                    || (selected && (depth[k] - z).abs() <= eps && hits[k].0 != index as u32)
                {
                    hits[k] = (index as u32, CAP);
                    image.pixels[k] = paint;
                    depth[k] = z;
                }
            }
        }
    }
}
