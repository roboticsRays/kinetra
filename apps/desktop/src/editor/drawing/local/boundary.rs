//! All clipping uses the same closed, sampled wave as the pen on paper.
//! This also handles concave loops and several crossings of a single edge.
use super::*;
use dimensions::distance;
use interaction::segment_distance;
use placed::offset;

const EPS: f64 = 1e-7;
fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Pt, b: Pt) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn lerp(a: Pt, b: Pt, t: f64) -> Pt {
    offset(a, sub(b, a), t)
}
fn overlaps(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    (0..2).all(|j| a[j].min(b[j]) <= c[j].max(d[j]) + EPS && c[j].min(d[j]) <= a[j].max(b[j]) + EPS)
}
fn crossing(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<f64> {
    if !overlaps(a, b, c, d) {
        return None;
    }
    let v = sub(b, a);
    let w = sub(d, c);
    let den = cross(v, w);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = cross(sub(c, a), w) / den;
    let u = cross(sub(c, a), v) / den;
    ((-EPS..=1. + EPS).contains(&t) && (-EPS..=1. + EPS).contains(&u)).then(|| t.clamp(0., 1.))
}
fn touches(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    overlaps(a, b, c, d)
        && (crossing(a, b, c, d).is_some()
            || segment_distance(a, c, d) < EPS
            || segment_distance(b, c, d) < EPS
            || segment_distance(c, a, b) < EPS
            || segment_distance(d, a, b) < EPS)
}
fn simple(path: &[Pt]) -> bool {
    let n = path.len() - 1;
    let mut order: Vec<usize> = (0..n).collect();
    let left = |i: usize| path[i][0].min(path[i + 1][0]);
    order.sort_unstable_by(|&i, &j| left(i).total_cmp(&left(j)));
    for (k, &i) in order.iter().enumerate() {
        let (a, b) = (path[i], path[i + 1]);
        if distance(a, b) < EPS {
            return false;
        }
        for &j in &order[k + 1..] {
            if left(j) > a[0].max(b[0]) + EPS {
                break;
            }
            if i.abs_diff(j) != 1 && i.abs_diff(j) != n - 1 && touches(a, b, path[j], path[j + 1]) {
                return false;
            }
        }
    }
    true
}

pub(super) fn contains(path: &[Pt], [x, y]: Pt) -> bool {
    path.windows(2)
        .filter(|edge| {
            let [a, b] = edge[0];
            let [u, v] = edge[1];
            (b > y) != (v > y) && x < a + (u - a) * (y - b) / (v - b)
        })
        .count()
        % 2
        == 1
}

// Classify intervals, not input vertices. For example, both ends of a
// generator can lie outside the window while its middle crosses a bore.
pub(super) fn pieces(path: &[Pt], edges: &[[Pt; 2]], keep: impl Fn(Pt) -> bool) -> Vec<Vec<Pt>> {
    let mut result: Vec<Vec<Pt>> = vec![];
    let mut run = vec![];
    let mut cuts = vec![];
    for pair in path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if distance(a, b) < EPS {
            continue;
        }
        cuts.clear();
        cuts.extend([0., 1.]);
        for &[p, q] in edges {
            if let Some(t) = crossing(a, b, p, q) {
                cuts.push(t);
            }
        }
        cuts.sort_unstable_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < EPS);
        for span in cuts.windows(2) {
            if keep(lerp(a, b, (span[0] + span[1]) / 2.)) {
                if run.is_empty() {
                    run.push(lerp(a, b, span[0]));
                }
                run.push(lerp(a, b, span[1]));
            } else if !run.is_empty() {
                result.push(std::mem::take(&mut run));
            }
        }
    }
    if !run.is_empty() {
        result.push(run);
    }
    result
}

pub(in super::super) struct Boundary {
    pub anchors: Vec<Pt>,
    pub wave: Vec<Pt>,
    links: Vec<usize>,
    edges: Vec<[Pt; 2]>,
    bounds: [Pt; 2],
}
impl Boundary {
    pub fn new(anchors: Vec<Pt>, amplitude: f64) -> Result<Self> {
        let n = anchors.len();
        if n < 3
            || anchors.iter().flatten().any(|q| !q.is_finite())
            || !(0.1..=2.).contains(&amplitude)
        {
            return Err("Проверьте точки границы и высоту волны.".into());
        }
        let mut closed = anchors.clone();
        closed.push(anchors[0]);
        if !simple(&closed) {
            return Err("Уберите повторные точки и пересечения границы.".into());
        }
        let area = closed
            .windows(2)
            .map(|p| cross(p[0], p[1]))
            .sum::<f64>()
            .abs()
            * 0.5;
        if area < 0.25 {
            return Err("Обведите участок большей площади.".into());
        }
        // Periodic cubic Hermite curve. Limit the handle of a short span
        // independently of the adjacent long spans.
        let tangent = |i: usize| {
            let a = anchors[(i + n - 1) % n];
            let b = anchors[i];
            let c = anchors[(i + 1) % n];
            let k = (distance(a, b).min(distance(b, c)) / distance(a, c).max(EPS)).min(0.5);
            sub(c, a).map(|x| x * k)
        };
        let mut base = vec![];
        let mut links = vec![];
        let mut lengths = vec![];
        let mut length = 0.;
        let mut prev = anchors[0];
        for i in 0..n {
            let (a, b) = (closed[i], closed[i + 1]);
            let (u, v) = (tangent(i), tangent((i + 1) % n));
            let steps = (distance(a, b) / 0.42).ceil().clamp(4., 3000.) as usize;
            for k in 0..steps {
                let t = k as f64 / steps as f64;
                let p = lerp(a, b, t * t * (3. - 2. * t));
                let p = offset(offset(p, u, t * (1. - t).powi(2)), v, t * t * (t - 1.));
                length += distance(prev, p);
                lengths.push(length);
                base.push(p);
                links.push(i);
                prev = p;
            }
        }
        length += distance(prev, base[0]);
        let cycles = (length / 8.).round().max(2.);
        let phase = std::f64::consts::TAU * cycles / length;
        // Reduce the ripple at tight turns instead of generating tiny loops.
        let mut height = amplitude.min(length / cycles * 0.12);
        for _ in 0..6 {
            let m = base.len();
            let mut wave = Vec::with_capacity(m + 1);
            for (i, &p) in base.iter().enumerate() {
                let a = base[(i + m - 1) % m];
                let b = base[(i + 1) % m];
                let [x, y] = sub(b, a);
                wave.push(offset(
                    p,
                    [-y, x],
                    height * (phase * lengths[i]).sin() / distance(a, b).max(EPS),
                ));
            }
            wave.push(wave[0]);
            if simple(&wave) {
                let mut bounds = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
                for p in &wave {
                    for j in 0..2 {
                        bounds[0][j] = bounds[0][j].min(p[j]);
                        bounds[1][j] = bounds[1][j].max(p[j]);
                    }
                }
                let edges = wave.windows(2).map(|q| [q[0], q[1]]).collect();
                return Ok(Self {
                    anchors,
                    wave,
                    links,
                    edges,
                    bounds,
                });
            }
            height *= 0.5;
        }
        Err("Сглаженная граница пересекает себя. Раздвиньте соседние точки.".into())
    }
    pub fn contains(&self, p: Pt) -> bool {
        overlaps(self.bounds[0], self.bounds[1], p, p) && contains(&self.wave, p)
    }
    pub fn hit(&self, p: Pt, tol: f64) -> Option<usize> {
        self.edges
            .iter()
            .zip(&self.links)
            .map(|(&[a, b], &k)| (k, segment_distance(p, a, b)))
            .filter(|&(_, d)| d <= tol)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k)
    }
    pub fn overlaps(&self, other: &Self) -> bool {
        overlaps(
            self.bounds[0],
            self.bounds[1],
            other.bounds[0],
            other.bounds[1],
        ) && (self.contains(other.wave[0])
            || other.contains(self.wave[0])
            || self
                .edges
                .iter()
                .any(|&[a, b]| other.edges.iter().any(|&[c, d]| touches(a, b, c, d))))
    }
    pub fn clip(&self, path: &[Pt], inside: bool) -> Vec<Vec<Pt>> {
        if !path
            .windows(2)
            .any(|p| overlaps(self.bounds[0], self.bounds[1], p[0], p[1]))
        {
            return if inside { vec![] } else { vec![path.to_vec()] };
        }
        pieces(path, &self.edges, |p| self.contains(p) == inside)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_and_concave_clips() {
        let path = [
            [0., 0.],
            [8., 0.],
            [8., 8.],
            [6., 8.],
            [6., 2.],
            [2., 2.],
            [2., 8.],
            [0., 8.],
            [0., 0.],
        ];
        let edges: Vec<_> = path.windows(2).map(|ab| [ab[0], ab[1]]).collect();
        let runs = pieces(&[[-1., 4.], [9., 4.]], &edges, |p| contains(&path, p));
        assert_eq!(
            runs,
            vec![vec![[0., 4.], [2., 4.]], vec![[6., 4.], [8., 4.]]]
        );
        assert!(Boundary::new(vec![[0., 0.], [3., 5.], [0., 5.], [3., 0.]], 0.5).is_err());
    }
}
