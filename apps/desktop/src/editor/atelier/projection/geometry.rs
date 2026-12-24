//! Keep one sketch primitive per projected curve whenever the geometry permits it.
use super::*;

const EPS: f64 = 1e-6;
type Key = [i64; 2];
fn key(p: Pt) -> Key {
    p.map(|x| (x / EPS).round() as i64)
}

fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Pt, b: Pt) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

// Samples are not necessarily equidistant in angle. Use a well-conditioned
// triangle and check *all* the samples, including the direction of travel.
fn circle(path: &[Pt]) -> Option<(Pt, f64)> {
    if path.len() < 3 {
        return None;
    }
    let a = path[0];
    let b = *path
        .iter()
        .max_by(|&&p, &&q| dist(a, p).total_cmp(&dist(a, q)))?;
    let u = sub(b, a);
    let v = path
        .iter()
        .map(|&p| sub(p, a))
        .max_by(|&p, &q| cross(u, p).abs().total_cmp(&cross(u, q).abs()))?;
    let det = 2. * cross(u, v);
    let norm = |p: Pt| p[0] * p[0] + p[1] * p[1];
    if det.abs() < 1e-9 * norm(u) || det == 0. {
        return None;
    }
    let center = [
        a[0] + (norm(u) * v[1] - norm(v) * u[1]) / det,
        a[1] + (norm(v) * u[0] - norm(u) * v[0]) / det,
    ];
    let r = dist(center, a);
    if !r.is_finite()
        || r < EPS
        || path
            .iter()
            .any(|&p| (dist(center, p) - r).abs() > EPS.max(1e-8 * r))
    {
        return None;
    }
    let mut sweep = 0.;
    for segment in path.windows(2) {
        let [u, v] = [segment[0], segment[1]].map(|p| sub(p, center));
        let angle = cross(u, v).atan2(u[0] * v[0] + u[1] * v[1]);
        if angle * sweep < -1e-8 {
            return None;
        }
        sweep += angle;
    }
    if dist(a, *path.last()?) < EPS && (sweep.abs() - std::f64::consts::TAU).abs() > 1e-5 {
        return None;
    }
    Some((center, r))
}

// A circular rim seen obliquely becomes an ellipse. Solve its implicit
// equation in a normalized box, then verify every sample before using it.
fn ellipse(p: &[Pt], guide: bool) -> Option<Op> {
    if p.len() < 9 {
        return None;
    }
    let bounds = |i: usize| {
        p.iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| {
                (a.min(q[i]), b.max(q[i]))
            })
    };
    let [(x0, x1), (y0, y1)] = [0, 1].map(bounds);
    let o = [(x0 + x1) * 0.5, (y0 + y1) * 0.5];
    let scale = (x1 - x0).max(y1 - y0) * 0.5;
    if scale < EPS {
        return None;
    }
    let mut m = [[0.; 6]; 5];
    for q in p {
        let [x, y] = sub(*q, o).map(|d| d / scale);
        let row = [x * x, 2. * x * y, y * y, x, y, 1.];
        for i in 0..5 {
            for j in 0..6 {
                m[i][j] += row[i] * row[j];
            }
        }
    }
    for i in 0..5 {
        let j = (i..5).max_by(|&j, &k| m[j][i].abs().total_cmp(&m[k][i].abs()))?;
        m.swap(i, j);
        let pivot = m[i][i];
        if pivot.abs() < 1e-12 {
            return None;
        }
        m[i] = m[i].map(|x| x / pivot);
        for j in 0..5 {
            if i == j {
                continue;
            }
            let mul = m[j][i];
            for k in i..6 {
                m[j][k] -= mul * m[i][k];
            }
        }
    }
    let [a, b, c, d, e] = m.map(|r| r[5]);
    let det = a * c - b * b;
    if det <= 0. || a <= 0. {
        return None;
    }
    let (x, y) = ((b * e - c * d) / (2. * det), (b * d - a * e) / (2. * det));
    let center = [o[0] + x * scale, o[1] + y * scale];
    let level = 1. - (x * d + y * e) * 0.5;
    let delta = (a - c).hypot(2. * b);
    let major = scale * (2. * level / (a + c - delta)).sqrt();
    let minor = scale * (2. * level / (a + c + delta)).sqrt();
    if !(major.is_finite() && minor > EPS && major <= scale * 1.6) {
        return None;
    }
    let (sin, cos) = (0.5 * (-2. * b).atan2(c - a)).sin_cos();
    if p.iter().any(|q| {
        let [u, v] = sub(*q, center);
        (((u * cos + v * sin) / major).hypot((v * cos - u * sin) / minor) - 1.).abs() * major > EPS
    }) {
        return None;
    }
    Some((
        "ellipse".into(),
        json!({"center":center,
        "major":[center[0]+major*cos,center[1]+major*sin],
        "minor":[center[0]-minor*sin,center[1]+minor*cos],"construction":guide}),
    ))
}

pub(super) fn primitive(p: &[Pt], guide: bool) -> Option<Op> {
    if p.len() < 3 {
        return None;
    }
    let start = p[0];
    let end = *p.last()?;
    let closed = dist(start, end) < EPS;
    if let Some((center, radius)) = circle(p) {
        if closed {
            return Some((
                "circle.center".into(),
                json!({"center":center,"radius":radius,"construction":guide}),
            ));
        }
        return Some((
            "arc.three_point".into(),
            json!({"start":start,"end":end,"through":p[p.len()/2],"construction":guide}),
        ));
    }
    if closed {
        return ellipse(p, guide);
    }
    None
}

// Reduce only non-analytic paths. The bound is in model millimetres and
// independent of zoom, so rebuilding a saved sketch yields the same vertices.
fn simplify(p: &[Pt]) -> Vec<Pt> {
    let mut keep = vec![false; p.len()];
    let last = p.len() - 1;
    keep[0] = true;
    keep[last] = true;
    let mut stack = vec![(0, last)];
    while let Some((i, j)) = stack.pop() {
        let mut largest = 0.005;
        let mut split = None;
        for k in i + 1..j {
            let error = nearest(&[p[i], p[j]], p[k]);
            if error > largest {
                largest = error;
                split = Some(k);
            }
        }
        if let Some(k) = split {
            keep[k] = true;
            stack.extend([(i, k), (k, j)]);
        }
    }
    p.iter()
        .zip(keep)
        .filter_map(|(&pt, k)| k.then_some(pt))
        .collect()
}

pub(super) struct Curve {
    pub path: Vec<Pt>,
    pub faces: Vec<u32>,
}

fn segment(p: &[Pt]) -> Option<[Pt; 2]> {
    let anchor = p[0];
    let farthest = |a: Pt| {
        *p.iter()
            .max_by(|&&u, &&v| dist(a, u).total_cmp(&dist(a, v)))
            .unwrap()
    };
    let a = farthest(anchor);
    let b = farthest(a);
    p.iter()
        .all(|&q| nearest(&[a, b], q) < EPS)
        .then_some([a, b])
}

// Keep the identity of each sketch edge. Only solid boundaries need the
// additional deduplication and rim joining in curves().
pub(super) fn reduce(p: &mut Vec<Pt>) -> bool {
    p.dedup_by(|a, b| dist(*a, *b) < 1e-9);
    if p.len() < 2 {
        return false;
    }
    if let Some([a, b]) = segment(p) {
        if dist(a, b) < EPS {
            return false;
        }
        *p = if key(a) < key(b) {
            vec![a, b]
        } else {
            vec![b, a]
        };
    } else if primitive(p, false).is_none() {
        let short = simplify(p);
        if short.len() > 3 {
            *p = short;
        }
    }
    true
}

pub(super) fn curves(input: impl Iterator<Item = Curve>) -> Vec<Curve> {
    body_curves(input, None, None)
}

pub(super) fn body_curves(
    input: impl Iterator<Item = Curve>,
    source: Option<&Profile>,
    previous_count: Option<usize>,
) -> Vec<Curve> {
    let mut result: Vec<Curve> = Vec::new();
    let mut seen = std::collections::BTreeMap::new();
    for mut edge in input {
        let p = &mut edge.path;
        if !reduce(p) {
            continue;
        }
        // Opposite faces often share a projected outline. Retain all of
        // their face IDs, but emit only one curve in the sketch.
        let mut id = p.iter().copied().map(key).collect::<Vec<_>>();
        if let Some((center, r)) = circle(p)
            && dist(p[0], p[p.len() - 1]) < EPS
        {
            id = vec![key(center), key([r, 0.]), [i64::MAX; 2]];
        } else if id.iter().rev().cmp(id.iter()).is_lt() {
            id.reverse();
        }
        let i = *seen.entry(id).or_insert(result.len());
        if i == result.len() {
            result.push(edge);
        } else {
            let f = &mut result[i].faces;
            f.extend(edge.faces);
            f.sort_unstable();
            f.dedup();
        }
    }
    join_rims(&mut result, false, |path| {
        primitive(path, false).is_some_and(|(k, _)| k == "circle.center" || k == "ellipse")
    });
    // Older links index individual chords. Keep those indices and their
    // endpoint IDs when replaying a journal written before rim recovery.
    if previous_count != Some(result.len()) && result.len() >= MIN_CHORDS {
        // A regular polygon may pass the geometric test too. Prefer the
        // sketch's explicit polygon command when its side count matches.
        let polygons: BTreeSet<_> = source
            .into_iter()
            .flat_map(|s| {
                s.book
                    .iter()
                    .chain(s.features.iter().filter_map(|f| f.book.as_ref()))
            })
            .flat_map(|b| b.ops.iter())
            .filter(|(kind, _)| kind.starts_with("polygon."))
            .filter_map(|(_, args)| args["sides"].as_u64().map(|n| n as usize))
            .collect();
        join_rims(&mut result, true, |path| {
            !polygons.contains(&(path.len() - 1)) && sampled_circle(path)
        });
    }
    result
}

// A faceted bore can have a separate straight B-rep edge per sample. Only
// recover a dense, complete turn. The chord bound also rejects a circular
// arc closed with a straight cut, even when all its vertices are on a circle.
const MIN_CHORDS: usize = 24;
fn sampled_circle(path: &[Pt]) -> bool {
    path.len() > MIN_CHORDS
        && circle(path).is_some_and(|(_, r)| path.windows(2).all(|p| dist(p[0], p[1]) <= 0.35 * r))
}

// Walk only unbranched loops of a common face. Process arcs and straight
// chords separately so an adjoining straight edge cannot split a pair of
// semicircles or turn a slot into one curve.
fn join_rims(edges: &mut Vec<Curve>, chords: bool, accept: impl Fn(&[Pt]) -> bool) {
    use std::collections::{BTreeMap, BTreeSet};
    let mut ends = BTreeMap::<(u32, Key), Vec<usize>>::new();
    for (i, e) in edges.iter().enumerate() {
        let p = &e.path;
        if (p.len() == 2) != chords || dist(p[0], p[p.len() - 1]) < EPS {
            continue;
        }
        for &face in &e.faces {
            for pt in [p[0], p[p.len() - 1]] {
                ends.entry((face, key(pt))).or_default().push(i);
            }
        }
    }
    let mut visited = BTreeSet::new();
    for (&(face, start), indices) in &ends {
        if indices.len() != 2 || visited.contains(&(face, indices[0])) {
            continue;
        }
        let mut chain = Vec::new();
        let mut path = Vec::new();
        let mut point = start;
        let mut i = indices[0];
        loop {
            let p = &edges[i].path;
            if p.is_empty() || (p.len() == 2) != chords || !visited.insert((face, i)) {
                break;
            }
            let skip = usize::from(!chain.is_empty());
            if key(p[0]) == point {
                path.extend(p.iter().skip(skip).copied());
            } else {
                path.extend(p.iter().rev().skip(skip).copied());
            }
            chain.push(i);
            point = key(*path.last().unwrap());
            if point == start {
                if dist(path[0], *path.last().unwrap()) < EPS && accept(&path) {
                    let mut faces = BTreeSet::new();
                    for &index in &chain {
                        faces.extend(edges[index].faces.iter().copied());
                        edges[index].path.clear();
                    }
                    edges[chain[0]] = Curve {
                        path,
                        faces: faces.into_iter().collect(),
                    };
                }
                break;
            }
            let Some(next) = ends.get(&(face, point)).filter(|n| n.len() == 2) else {
                break;
            };
            i = if next[0] == i { next[1] } else { next[0] };
        }
    }
    edges.retain(|e| !e.path.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_dense_complete_round_loop_is_recovered() {
        let chords = |n: usize, end: usize, dent: f64| {
            let at = |i: usize| {
                let t = std::f64::consts::TAU * i as f64 / n as f64;
                let r = if i == 4 { 8. + dent } else { 8. };
                [24. + r * t.cos(), -11. + r * t.sin()]
            };
            (0..end)
                .map(|i| Curve {
                    path: vec![at(i), at((i + 1) % n)],
                    faces: vec![0, i as u32 + 1],
                })
                .collect::<Vec<_>>()
        };
        let mut rim = chords(34, 34, 0.);
        rim.reverse();
        let recovered = curves(rim.into_iter());
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].faces.len(), 35);
        let (kind, args) = Studio2::project_op(&recovered[0].path, false);
        assert_eq!(kind, "circle.center");
        assert!((args["radius"].as_f64().unwrap() - 8.).abs() < EPS);
        for edges in [chords(6, 6, 0.), chords(34, 33, 0.), chords(34, 34, 0.01)] {
            let n = edges.len();
            assert_eq!(curves(edges.into_iter()).len(), n);
        }
        let mut cut = chords(34, 28, 0.);
        cut.push(Curve {
            path: vec![cut[0].path[0], cut[27].path[1]],
            faces: vec![0],
        });
        assert_eq!(curves(cut.into_iter()).len(), 29);
        let mut branched = chords(34, 34, 0.);
        branched.push(Curve {
            path: vec![branched[0].path[0], [24., -11.]],
            faces: vec![0],
        });
        assert_eq!(curves(branched.into_iter()).len(), 35);
        let mut source = Profile::default();
        source.book.get_or_insert_with(Default::default).ops.push((
            "polygon.inscribed".into(),
            json!({"sides":34,"center":[24.,-11.],"radius":8.}),
        ));
        let sides = body_curves(chords(34, 34, 0.).into_iter(), Some(&source), None);
        assert_eq!(sides.len(), 34);
    }

    #[test]
    fn split_rim_is_one_circle_but_a_slot_stays_four_edges() {
        let half = |y: f64, sign: f64| Curve {
            path: (0..=17)
                .map(|i| {
                    let t = std::f64::consts::PI * i as f64 / 17.;
                    [4. * t.cos(), y + sign * 4. * t.sin()]
                })
                .collect(),
            faces: vec![0],
        };
        let ring = curves([half(0., 1.), half(0., -1.)].into_iter());
        assert_eq!(ring.len(), 1);
        assert_eq!(Studio2::project_op(&ring[0].path, false).0, "circle.center");
        let wall = |x| Curve {
            path: vec![[x, 0.], [x, 10.]],
            faces: vec![0],
        };
        let slot = curves([half(10., 1.), half(0., -1.), wall(4.), wall(-4.)].into_iter());
        assert_eq!(slot.len(), 4);
        assert_eq!(
            slot.iter()
                .filter(|s| Studio2::project_op(&s.path, false).0 == "arc.three_point")
                .count(),
            2
        );
    }

    #[test]
    fn freeform_reduction_keeps_endpoints_and_tolerance() {
        let path: Vec<_> = (0..=800)
            .map(|i| {
                let x = i as f64 * 0.05;
                [x, (x / 7.).sin() * 4.]
            })
            .collect();
        let reduced = curves(
            [Curve {
                path: path.clone(),
                faces: vec![0],
            }]
            .into_iter(),
        );
        let short = &reduced[0].path;
        assert_eq!(short.first(), path.first());
        assert_eq!(short.last(), path.last());
        assert!(short.len() < 100 && path.iter().all(|&p| nearest(short, p) <= 0.005001));
    }
}
