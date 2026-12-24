//! Segments live on the source view in millimetres. Each working plane
//! contributes a strip of the unfolded view. Step risers contribute no width.
use super::*;

#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub(in super::super) enum Kind {
    #[default]
    Straight,
    Stepped,
    Broken,
}
impl Kind {
    pub(super) fn straight(&self) -> bool {
        *self == Self::Straight
    }
}

const EPS: f64 = 1e-6;
fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Pt, b: Pt) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
pub(super) fn unit(a: Pt, b: Pt) -> Pt {
    let v = sub(b, a);
    let len = v[0].hypot(v[1]);
    v.map(|x| x / len)
}
fn intersects(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    if (0..2)
        .any(|j| a[j].min(b[j]) > c[j].max(d[j]) + EPS || c[j].min(d[j]) > a[j].max(b[j]) + EPS)
    {
        return false;
    }
    let apart = |p, q, r, t| {
        let v = unit(p, q);
        let x = cross(v, sub(r, p));
        let y = cross(v, sub(t, p));
        x.min(y) > EPS || x.max(y) < -EPS
    };
    !apart(a, b, c, d) && !apart(c, d, a, b)
}
impl PlacedCut {
    pub fn vertex(&self, i: usize) -> Pt {
        if i == 0 {
            self.a
        } else {
            self.bends.get(i - 1).copied().unwrap_or(self.b)
        }
    }
    fn vertex_mut(&mut self, i: usize) -> &mut Pt {
        if i == 0 {
            &mut self.a
        } else {
            self.bends.get_mut(i - 1).unwrap_or(&mut self.b)
        }
    }
    // Moving a step corner also moves the one coordinate shared with each
    // adjacent corner. The two parallel working planes stay independent.
    pub fn set_vertex(&mut self, i: usize, p: Pt) {
        if i > self.bends.len() + 1 {
            return;
        }
        if self.kind == Kind::Stepped {
            for j in [i.checked_sub(1), (i <= self.bends.len()).then_some(i + 1)]
                .into_iter()
                .flatten()
            {
                let axis = usize::from((self.vertex(i)[0] - self.vertex(j)[0]).abs() > EPS);
                self.vertex_mut(j)[axis] = p[axis];
            }
        }
        *self.vertex_mut(i) = p;
    }
    pub fn validate(&self) -> Result<()> {
        if self.view >= 3 {
            return Err("Неизвестный исходный вид".into());
        }
        match self.kind {
            Kind::Straight if !self.bends.is_empty() => {
                return Err("Для линии с изгибами выберите сложный разрез.".into());
            }
            Kind::Stepped if self.bends.is_empty() || self.bends.len() % 2 != 0 => {
                return Err("Завершите ступень участком, параллельным первому.".into());
            }
            Kind::Broken if self.bends.is_empty() => {
                return Err("Укажите хотя бы один изгиб и конец линии.".into());
            }
            _ => {}
        }
        let pts: Vec<_> = (0..=self.bends.len() + 1).map(|i| self.vertex(i)).collect();
        if pts.iter().flatten().any(|v| !v.is_finite()) {
            return Err("Проверьте координаты линии.".into());
        }
        let mut dirs = vec![];
        for (i, p) in pts.windows(2).enumerate() {
            if dimensions::distance(p[0], p[1]) < EPS {
                return Err("Соседние точки линии должны различаться.".into());
            }
            let t = unit(p[0], p[1]);
            if self.kind == Kind::Stepped {
                if t[0].abs().min(t[1].abs()) > 1e-9
                    || (i % 2 == 1 && dot(t, dirs[0]).abs() > EPS)
                    || (i > 0 && i % 2 == 0 && dot(t, dirs[0]) < 1. - EPS)
                {
                    return Err(
                        "Ступени должны идти по осям в одном направлении, без возврата.".into(),
                    );
                }
            } else if i > 0 {
                if cross(t, dirs[i - 1]).abs() < EPS {
                    return Err("Выберите точку вне прямой предыдущего участка.".into());
                }
                if pts[..i]
                    .windows(2)
                    .any(|q| intersects(p[0], p[1], q[0], q[1]))
                {
                    return Err("Секущая линия не должна пересекать себя.".into());
                }
            }
            dirs.push(t);
        }
        Ok(())
    }
}

// Use X along a cut, Y along its arrow, Z towards the source-view observer.
// In this frame all hinges are parallel to Z and clipping is one-dimensional.
fn matrix(view: usize, [x, y]: Pt) -> [[f64; 4]; 4] {
    let u = [x, -y, 0., 0.];
    let v = [y, x, 0., 0.];
    let w = [0., 0., 1., 0.];
    let rows = match view {
        0 => [u, w.map(|q| -q), v],
        1 => [u, v, w],
        _ => [w.map(|q| -q), u.map(|q| -q), v],
    };
    [rows[0], rows[1], rows[2], [0., 0., 0., 1.]]
}
fn clip_ring(input: &[Pt], limits: Pt) -> Vec<Pt> {
    let mut ring = input.to_vec();
    for (side, x) in limits.into_iter().enumerate() {
        if !x.is_finite() {
            continue;
        }
        let inside = |p: Pt| if side == 0 { p[0] >= x } else { p[0] <= x };
        let mut next = Vec::new();
        for seg in ring.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            if inside(a) {
                next.push(a);
            }
            if inside(a) != inside(b) {
                next.push([x, a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])]);
            }
        }
        next.dedup_by(|p, q| dimensions::distance(*p, *q) < 1e-9);
        if next.len() < 3 {
            return vec![];
        }
        if next.first() != next.last() {
            next.push(next[0]);
        }
        ring = next;
    }
    if ring
        .windows(2)
        .map(|s| cross(s[0], s[1]))
        .sum::<f64>()
        .abs()
        < 1e-10
    {
        vec![]
    } else {
        ring
    }
}

fn clipped(a: Pt, b: Pt, [lo, hi]: Pt) -> Option<[Pt; 2]> {
    if a[0].max(b[0]) < lo || a[0].min(b[0]) > hi {
        return None;
    }
    let trim = |p: Pt| {
        let x = p[0].clamp(lo, hi);
        if x == p[0] {
            p
        } else {
            [x, a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])]
        }
    };
    let ends = [trim(a), trim(b)];
    (dimensions::distance(ends[0], ends[1]) > 1e-8).then_some(ends)
}

fn clip_path(path: &[Pt], limits: Pt, mut emit: impl FnMut(Vec<Pt>)) {
    let mut run = Vec::new();
    for s in path.windows(2) {
        if let Some([a, b]) = clipped(s[0], s[1], limits) {
            if run.last() != Some(&a) {
                if !run.is_empty() {
                    emit(std::mem::take(&mut run));
                }
                run.push(a);
            }
            run.push(b);
        }
    }
    if !run.is_empty() {
        emit(run);
    }
}

// Clipping produced artificial edges on the cut face. Drawing both their
// foreshortened projections and the unfolded contour duplicates the bore walls.
// Remove those edges in the reference view and keep the connecting lips of
// the openings (where the remaining solid meets the plane) in the local view.
pub(in super::super) fn unfold_rims(
    faces: &[(solidarcad_step::Rings, f64)],
    rear: &mut solidarcad_step::Projection,
    local: &solidarcad_step::Projection,
    [factor, shift]: Pt,
) -> Vec<Vec<Pt>> {
    let rim: Vec<_> = faces
        .iter()
        .flat_map(|(rings, _)| rings.iter())
        .flat_map(|r| r.windows(2))
        .filter(|ab| dimensions::distance(ab[0], ab[1]) > EPS)
        .map(|ab| [ab[0], ab[1]])
        .collect();
    let projected: Vec<_> = rim
        .iter()
        .map(|edge| edge.map(|[x, y]| [x * factor + shift, y]))
        .collect();
    let on = |p: Pt, edges: &[[Pt; 2]]| {
        edges
            .iter()
            .any(|&[a, b]| interaction::segment_distance(p, a, b) < 1e-5)
    };
    let mut keep = vec![];
    for (hidden, run) in &rear.paths {
        let mut path = vec![];
        for ab in run.windows(2) {
            let mid = offset(ab[0], sub(ab[1], ab[0]), 0.5);
            if on(mid, &projected) && on(ab[0], &projected) && on(ab[1], &projected) {
                if !path.is_empty() {
                    keep.push((*hidden, std::mem::take(&mut path)));
                }
            } else {
                if path.is_empty() {
                    path.push(ab[0]);
                }
                path.push(ab[1]);
            }
        }
        if !path.is_empty() {
            keep.push((*hidden, path));
        }
    }
    rear.paths = keep;
    let mut lips = vec![];
    // A circular rim seen edge-on is usually split at the cylinder seam,
    // sometimes into many short chords. Classify the connected span, not
    // individual chords whose internal endpoints do not touch the section.
    let mut spans = vec![];
    for (hidden, run) in &local.paths {
        if *hidden || run.len() < 2 {
            continue;
        }
        if on(run[0], &rim) && on(*run.last().unwrap(), &rim) {
            lips.push(run.clone());
        }
        for ab in run.windows(2) {
            let ([x, y], [u, v]) = (ab[0], ab[1]);
            if (v - y).abs() < EPS && (x - u).abs() > EPS {
                spans.push((y, x.min(u), x.max(u)));
            }
        }
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    for level in spans.chunk_by(|a, b| (a.0 - b.0).abs() < EPS) {
        let y = level[0].0;
        let mut intervals: Vec<_> = level.iter().map(|&(_, a, b)| [a, b]).collect();
        intervals.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut active = intervals[0];
        let mut add = |[a, b]: Pt| {
            if on([a, y], &rim) && on([b, y], &rim) {
                lips.push(vec![[a, y], [b, y]]);
            }
        };
        for &[a, b] in &intervals[1..] {
            if a <= active[1] + 1e-5 {
                active[1] = active[1].max(b);
            } else {
                add(active);
                active = [a, b];
            }
        }
        add(active);
    }
    lips
}

// Mask the reference projection where unfolding has moved material in
// front of it. Split crossing edges before classifying each interval.
fn visible_pieces(
    a: Pt,
    b: Pt,
    faces: &[(solidarcad_step::Rings, f64)],
    mut emit: impl FnMut(Pt, Pt),
) {
    let d = sub(b, a);
    let mut ts = vec![0., 1.];
    for ab in faces
        .iter()
        .flat_map(|(rings, _)| rings.iter())
        .flat_map(|r| r.windows(2))
    {
        let v = sub(ab[1], ab[0]);
        let denom = cross(d, v);
        if denom.abs() < 1e-10 {
            continue;
        }
        let q = sub(ab[0], a);
        let t = cross(q, v) / denom;
        let u = cross(q, d) / denom;
        if t > 0. && t < 1. && (-EPS..=1. + EPS).contains(&u) {
            ts.push(t);
        }
    }
    ts.sort_by(f64::total_cmp);
    for tt in ts.windows(2) {
        if tt[1] - tt[0] < 1e-9 {
            continue;
        }
        let [x, y] = offset(a, d, (tt[0] + tt[1]) * 0.5);
        let covered = faces.iter().any(|(rings, _)| {
            rings
                .iter()
                .flat_map(|r| r.windows(2))
                .filter(|edge| {
                    let [u, v] = edge[0];
                    let [p, q] = edge[1];
                    (v > y) != (q > y) && x < u + (y - v) * (p - u) / (q - v)
                })
                .count()
                % 2
                == 1
        });
        if !covered {
            emit(offset(a, d, tt[0]), offset(a, d, tt[1]));
        }
    }
}

struct Strip {
    // Translation from local section X to unfolded X, before rotation.
    dx: f64,
    limits: Pt,
    axis: Pt,
    turned: bool,
}
impl Strip {
    fn rotate(&self, [x, y]: Pt) -> Pt {
        let [u, v] = self.axis;
        [u * x - v * y, v * x + u * y]
    }
    fn map(&self, [x, y]: Pt) -> Pt {
        self.rotate([x + self.dx, y])
    }
    fn append(
        &self,
        g: &section::Geometry,
        out: &mut section::Geometry,
        joins: &mut Vec<(f64, Pt)>,
    ) {
        let ink = out.contours.as_mut().unwrap();
        for (region, sign) in &g.faces {
            let mut rings = vec![];
            for ring in region {
                let part = clip_ring(ring, self.limits);
                if part.is_empty() {
                    continue;
                }
                let mut line = vec![];
                for ab in part.windows(2) {
                    // An artificial closing segment is useful for even-odd
                    // hatching, but only a change of material can leave ink.
                    if let Some(&x) = self
                        .limits
                        .iter()
                        .find(|&&x| (ab[0][0] - x).abs() < EPS && (ab[1][0] - x).abs() < EPS)
                    {
                        joins.push((x + self.dx, [ab[0][1], ab[1][1]]));
                        if !line.is_empty() {
                            ink.push(std::mem::take(&mut line));
                        }
                    } else {
                        if line.is_empty() {
                            line.push(self.map(ab[0]));
                        }
                        line.push(self.map(ab[1]));
                    }
                }
                if !line.is_empty() {
                    ink.push(line);
                }
                rings.push(part.into_iter().map(|p| self.map(p)).collect());
            }
            if !rings.is_empty() {
                out.faces.push((rings, *sign));
            }
        }
        if let (Some(src), Some(dest)) = (&g.behind, &mut out.behind) {
            dest.uncertain += src.uncertain;
            for path in &g.unfolded_rims {
                clip_path(path, self.limits, |run| {
                    dest.paths
                        .push((false, run.into_iter().map(|q| self.map(q)).collect()))
                });
            }
            let limits = self.limits.map(|x| x + self.dx);
            for (hide, path) in &src.paths {
                clip_path(path, limits, |run| {
                    if self.turned && !hide {
                        for ab in run.windows(2) {
                            let local = |[x, y]: Pt| [x - self.dx, y];
                            visible_pieces(local(ab[0]), local(ab[1]), &g.faces, |a, b| {
                                dest.paths.push((false, vec![self.map(a), self.map(b)]));
                            });
                        }
                    } else {
                        dest.paths
                            .push((*hide, run.into_iter().map(|q| self.rotate(q)).collect()));
                    }
                });
            }
            for &(p, r) in &src.circles {
                if p[0] - r >= limits[0] - EPS && p[0] + r <= limits[1] + EPS {
                    dest.circles.push((self.rotate(p), r));
                }
            }
        }
        for &(vertical, at, [a, b]) in &g.axes {
            let end = |x| if vertical { [at, x] } else { [x, at] };
            if let Some([p, q]) = clipped(end(a), end(b), self.limits) {
                let [p, q] = [p, q].map(|p| self.map(p));
                let coord = if (p[0] - q[0]).abs() < EPS {
                    0
                } else if (p[1] - q[1]).abs() < EPS {
                    1
                } else {
                    continue;
                };
                let (a, b) = (p[1 - coord], q[1 - coord]);
                out.axes.push((coord == 0, p[coord], [a.min(b), a.max(b)]));
            }
        }
    }
}

impl Cache {
    pub(super) fn compound(
        &mut self,
        d: &Document,
        c: &Settings,
        cut: &PlacedCut,
    ) -> Result<Rc<section::Geometry>> {
        let key = PlacedCut {
            kind: cut.kind,
            view: cut.view,
            a: cut.a,
            b: cut.b,
            bends: cut.bends.clone(),
            reverse: cut.reverse,
            slice: cut.slice,
            ..Default::default()
        };
        if let Some((_, g)) = self.joined.iter().find(|(k, _)| *k == key) {
            return Ok(g.clone());
        }
        let mut out = section::Geometry {
            faces: vec![],
            contours: Some(vec![]),
            unfolded_rims: vec![],
            axes: vec![],
            behind: (!cut.slice).then(|| solidarcad_step::Projection {
                paths: vec![],
                circles: vec![],
                uncertain: 0,
            }),
        };
        let sign = if cut.reverse { -1. } else { 1. };
        let tangent = |a, b| unit(a, b).map(|q| q * sign);
        let first = tangent(cut.a, cut.bends[0]);
        let axis = if cut.view == 1 { [1., 0.] } else { first };
        let mut station = dot(cut.a, first);
        let mut joins = vec![];
        let step = if cut.kind == Kind::Stepped { 2 } else { 1 };
        for i in (0..=cut.bends.len()).step_by(step) {
            let (a, b) = (cut.vertex(i), cut.vertex(i + 1));
            let t = tangent(a, b);
            let start = dot(a, t);
            let stop = dot(b, t);
            let mut limits = [
                if i == 0 { -sign * f64::INFINITY } else { start },
                if i == cut.bends.len() {
                    sign * f64::INFINITY
                } else {
                    stop
                },
            ];
            if cut.reverse {
                limits.swap(0, 1);
            }
            let strip = Strip {
                dx: station - start,
                turned: cut.kind == Kind::Broken && i > 0,
                limits,
                axis,
            };
            let rear = if !cut.slice && i > 0 && cut.kind == Kind::Broken {
                Some(matrix(1, [dot(first, t), cross(t, first)]))
            } else {
                None
            };
            let plane = Plane {
                matrix: matrix(cut.view, t),
                level: cross(t, a),
                slice: cut.slice,
                rear,
            };
            let g = self
                .single(d, c, plane)
                .map_err(|e| format!("Плоскость {} · {e}", i / step + 1))?;
            strip.append(&g, &mut out, &mut joins);
            station += stop - start;
        }
        if out.faces.is_empty() {
            return Err("Линия не пересекает материал на выбранных участках.".into());
        }
        // XOR intervals across the join. Interior joins disappear, including
        // the paired bridge edges of a clipped concave polygon or bore.
        joins.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ink = out.contours.as_mut().unwrap();
        for group in joins.chunk_by(|a, b| (a.0 - b.0).abs() < EPS) {
            let x = group[0].0;
            let mut ends: Vec<_> = group.iter().flat_map(|(_, span)| *span).collect();
            ends.sort_by(f64::total_cmp);
            for pair in ends.chunks_exact(2) {
                if pair[1] - pair[0] > EPS {
                    ink.push(
                        pair.iter()
                            .map(|&y| offset(axis.map(|u| u * x), [-axis[1], axis[0]], y))
                            .collect(),
                    );
                }
            }
        }
        let g = Rc::new(out);
        if self.joined.len() >= c.cuts.len() + 2 {
            self.joined.remove(0);
        }
        self.joined.push((key, g.clone()));
        Ok(g)
    }
}
