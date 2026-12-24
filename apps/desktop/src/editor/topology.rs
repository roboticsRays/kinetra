//! Geometric tests for persistent references. No mesh/STEP ordinals.
use super::Mesh;

pub(super) const EPS: f64 = 1e-5;
pub(super) type Bounds = [[f64; 3]; 2];

pub(super) fn same<const N: usize>(a: [f64; N], b: [f64; N]) -> bool {
    a.iter().zip(b).all(|(&x, y)| (x - y).abs() < EPS)
}

// Project a collinear candidate onto the original directed segment.
// A corner contact has no overlap. Keep the order to preserve start/end.
pub(super) fn overlap<const N: usize>(
    [a, b]: [[f64; N]; 2],
    next: [[f64; N]; 2],
) -> Option<[f64; 2]> {
    let d: [f64; N] = std::array::from_fn(|j| b[j] - a[j]);
    let len2 = d.iter().map(|x| x * x).sum::<f64>();
    if len2 <= EPS * EPS {
        return None;
    }
    let mut t = [0.; 2];
    for (i, p) in next.into_iter().enumerate() {
        t[i] = (0..N).map(|j| (p[j] - a[j]) * d[j]).sum::<f64>() / len2;
        if !same(p, std::array::from_fn(|j| a[j] + t[i] * d[j])) {
            return None;
        }
    }
    let span = t[0].max(t[1]).min(1.) - t[0].min(t[1]).max(0.);
    (span * len2.sqrt() > EPS).then_some(t)
}

pub(super) fn carries_middle(t: [f64; 2]) -> bool {
    t[0].min(t[1]) < 0.5 - EPS && t[0].max(t[1]) > 0.5 + EPS
}

pub(super) fn bounds(mesh: &Mesh) -> Bounds {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &mesh.positions {
        for (i, x) in [p.x, p.y, p.z].into_iter().enumerate() {
            lo[i] = lo[i].min(x);
            hi[i] = hi[i].max(x);
        }
    }
    [lo, hi]
}

pub(super) fn remap(q: [f64; 3], old: Bounds, new: Bounds) -> [f64; 3] {
    std::array::from_fn(|i| {
        let span = old[1][i] - old[0][i];
        if span <= EPS {
            q[i]
        } else {
            new[0][i] + (q[i] - old[0][i]) * (new[1][i] - new[0][i]) / span
        }
    })
}
