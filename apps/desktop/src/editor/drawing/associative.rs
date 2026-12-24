//! Model-space attachment of manual drawing dimensions. The sheet scale,
//! label offsets and the order of paths returned by HLR are not identities.
use super::*;
use solidcraft_engine::geom::Seg2Geom;
use std::collections::BTreeMap;

const EPS: f64 = 1e-5;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Coordinate {
    Single,
    Low,
    High,
    Interior { ordinal: usize, total: usize },
}

fn ordered(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut list: Vec<_> = values.collect();
    list.sort_by(f64::total_cmp);
    list.dedup_by(|a, b| (*a - *b).abs() < EPS);
    list
}
impl Coordinate {
    fn new(v: f64, values: &[f64], outline: bool) -> Option<Self> {
        let i = values.iter().position(|&x| (v - x).abs() < EPS)?;
        Some(if values.len() == 1 {
            Self::Single
        } else if outline && i == 0 {
            Self::Low
        } else if outline && i + 1 == values.len() {
            Self::High
        } else {
            Self::Interior {
                ordinal: i,
                total: values.len(),
            }
        })
    }

    fn resolve(self, values: &[f64]) -> Option<f64> {
        match self {
            Self::Single if values.len() == 1 => values.first(),
            Self::Low if values.len() > 1 => values.first(),
            Self::High if values.len() > 1 => values.last(),
            Self::Interior { ordinal, total } if total == values.len() => values.get(ordinal),
            _ => None,
        }
        .copied()
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Kind {
    Face,
    Edge(Pt),
    Rim(Pt),
    Vertex,
    Midpoint,
    Center,
    Circle,
    Quadrant(usize),
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Link {
    // None represents a permanent ambiguity of a pre-link drawing. Never
    // attach that point to the last surviving body after an edit.
    body: Option<u64>,
    kind: Kind,
    axes: [Coordinate; 2],
    ring: Option<(usize, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hint: Option<Hint>,
}

// A point on the old contour and its position relative to the owning
// projection. Inserting a hole changes both axis ranks and ring counts.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Hint {
    at: Pt,
    radius: f64,
    fraction: Pt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    feature: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    groups: Option<[usize; 2]>,
}

type Point = (Pt, f64);
const DIRS: [Pt; 4] = [[1., 0.], [-1., 0.], [0., 1.], [0., -1.]];

#[derive(Default)]
struct Landmarks {
    segments: Vec<[Pt; 2]>,
    vertices: Vec<Point>,
    midpoints: Vec<Point>,
    circles: Vec<Point>,
}

impl Landmarks {
    fn from_view(v: &solidarcad_step::Projection) -> Self {
        Self::projection(v, true)
    }
    fn projection(v: &solidarcad_step::Projection, hidden: bool) -> Self {
        let mut points = Self {
            circles: v.circles.clone(),
            ..Default::default()
        };
        for (hide, line) in &v.paths {
            if *hide && !hidden {
                continue;
            }
            if let (Some(&a), Some(&b)) = (line.first(), line.last()) {
                points.edge(a, b, line.len() == 2);
            }
        }
        points
    }

    fn edge(&mut self, a: Pt, b: Pt, straight: bool) {
        self.vertices.extend([(a, 0.), (b, 0.)]);
        if straight && dimensions::distance(a, b) > EPS {
            self.segments.push([a, b]);
            self.midpoints
                .push(([(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.], 0.));
        }
    }

    fn section(g: &section::Geometry) -> Self {
        Self::visible_section(g, true)
    }
    fn visible_section(g: &section::Geometry, hidden: bool) -> Self {
        let mut m = g
            .behind
            .as_ref()
            .map(|v| Self::projection(v, hidden))
            .unwrap_or_default();
        let rings: Vec<_> = if let Some(paths) = &g.contours {
            paths.iter().collect()
        } else {
            g.faces.iter().flat_map(|(rings, _)| rings).collect()
        };
        for ring in rings.into_iter().chain(&g.unfolded_rims) {
            if let Some((c, r)) = section::circle(ring) {
                m.circles.push((c, r));
            } else {
                for w in ring.windows(2) {
                    m.edge(w[0], w[1], true);
                }
                if let (Some(&a), Some(&b)) = (ring.first(), ring.last())
                    && dimensions::distance(a, b) > EPS
                    && g.contours.is_none()
                {
                    m.edge(a, b, true);
                }
            }
        }
        m
    }

    fn span(&self) -> [Pt; 2] {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for &(q, r) in self.vertices.iter().chain(&self.circles) {
            for j in 0..2 {
                lo[j] = lo[j].min(q[j] - r);
                hi[j] = hi[j].max(q[j] + r);
            }
        }
        [lo, hi]
    }

    fn hint(&self, at: Pt, radius: f64) -> Hint {
        let [lo, hi] = self.span();
        let fraction = std::array::from_fn(|j| {
            if hi[j] - lo[j] > EPS {
                (at[j] - lo[j]) / (hi[j] - lo[j])
            } else {
                0.5
            }
        });
        Hint {
            at,
            radius,
            fraction,
            feature: None,
            groups: None,
        }
    }

    fn face(&self, id: u64, q: Pt) -> Option<Link> {
        let [lo, hi] = self.span();
        (0..2)
            .all(|j| lo[j] - EPS <= q[j] && q[j] <= hi[j] + EPS)
            .then(|| Link {
                body: Some(id),
                kind: Kind::Face,
                axes: [Coordinate::Single; 2],
                ring: None,
                hint: Some(self.hint(q, 0.)),
            })
    }

    fn group(&self, kind: Kind) -> &[Point] {
        match kind {
            Kind::Vertex => &self.vertices,
            Kind::Midpoint => &self.midpoints,
            _ => &self.circles,
        }
    }

    fn axes(&self, kind: Kind) -> [Vec<f64>; 2] {
        std::array::from_fn(|i| ordered(self.group(kind).iter().map(|(p, _)| p[i])))
    }

    fn radii(&self, center: Pt) -> Vec<f64> {
        ordered(
            self.circles
                .iter()
                .filter(|(p, _)| dimensions::distance(*p, center) < EPS)
                .map(|p| p.1),
        )
    }

    fn bind(&self, body: u64, p: Pt, radius: Option<f64>) -> Option<Link> {
        let rim = self.circles.iter().find_map(|&(q, r)| {
            (r > EPS && (dimensions::distance(q, p) - r).abs() < EPS)
                .then(|| Kind::Rim([(p[0] - q[0]) / r, (p[1] - q[1]) / r]))
        });
        let kinds = [
            Kind::Center,
            Kind::Quadrant(0),
            Kind::Quadrant(1),
            Kind::Quadrant(2),
            Kind::Quadrant(3),
            Kind::Vertex,
            Kind::Midpoint,
        ];
        let choices = if radius.is_some() {
            &[Kind::Circle][..]
        } else {
            &kinds
        };
        for kind in choices
            .iter()
            .copied()
            .chain(rim.filter(|_| radius.is_none()))
        {
            let Some(&(q, r)) = self.group(kind).iter().find(|&&(q, r)| {
                dimensions::distance(point(kind, q, r), p) < EPS
                    && radius.is_none_or(|v| (v - r).abs() < EPS)
            }) else {
                continue;
            };
            let [x, y] = self.axes(kind);
            let outline = matches!(kind, Kind::Vertex | Kind::Midpoint);
            let axes = [
                Coordinate::new(q[0], &x, outline)?,
                Coordinate::new(q[1], &y, outline)?,
            ];
            let ring = if matches!(kind, Kind::Circle | Kind::Quadrant(_) | Kind::Rim(_)) {
                let radii = self.radii(q);
                Some((
                    radii.iter().position(|v| (*v - r).abs() < EPS)?,
                    radii.len(),
                ))
            } else {
                None
            };
            let mut hint = self.hint(q, r);
            hint.groups = Some([x.len(), y.len()]);
            return Some(Link {
                body: Some(body),
                kind,
                axes,
                ring,
                hint: Some(hint),
            });
        }
        if radius.is_none() {
            for &[a, b] in &self.segments {
                if interaction::segment_distance(p, a, b) < EPS {
                    let n = dimensions::distance(a, b);
                    return Some(Link {
                        body: Some(body),
                        kind: Kind::Edge([(b[0] - a[0]) / n, (b[1] - a[1]) / n]),
                        axes: [Coordinate::Single; 2],
                        ring: None,
                        hint: Some(self.hint(p, 0.)),
                    });
                }
            }
        }
        None
    }

    fn resolve(&self, link: Link) -> Option<Point> {
        let near = |p, q| dimensions::distance(p, q) < EPS;
        let predicted = link.hint.map(|h| {
            let [lo, hi] = self.span();
            std::array::from_fn(|j| lo[j] + (hi[j] - lo[j]) * h.fraction[j])
        });
        if let Kind::Edge(direction) = link.kind {
            for p in [predicted?, link.hint?.at] {
                if self.segments.iter().any(|&[a, b]| {
                    let cross = (b[0] - a[0]) * direction[1] - (b[1] - a[1]) * direction[0];
                    cross.abs() < EPS && interaction::segment_distance(p, a, b) < EPS
                }) {
                    return Some((p, 0.));
                }
            }
            return None;
        }
        if link.kind == Kind::Face {
            return predicted
                .filter(|q| q.iter().all(|v| v.is_finite()))
                .map(|q| (q, 0.));
        }
        let points = self.group(link.kind);
        let has = |q| points.iter().any(|&(p, _)| near(p, q));
        let q = if let Some(h) = link.hint
            && has(h.at)
        {
            h.at
        } else if let Some(q) = predicted
            && has(q)
        {
            q
        } else {
            let [x, y] = self.axes(link.kind);
            let q = [link.axes[0].resolve(&x)?, link.axes[1].resolve(&y)?];
            if !has(q) {
                return None;
            }
            q
        };
        let r = match link.ring {
            None => 0.,
            Some((index, total)) => {
                let radii = self.radii(q);
                if let Some(h) = link.hint
                    && let Some(&v) = radii.iter().find(|&&v| (v - h.radius).abs() < EPS)
                {
                    v
                } else if radii.len() == total
                    && link.hint.and_then(|h| h.groups).is_none_or(|groups| {
                        let [x, y] = self.axes(link.kind);
                        groups == [x.len(), y.len()]
                    })
                {
                    *radii.get(index)?
                } else {
                    return None;
                }
            }
        };
        if let Kind::Quadrant(i) = link.kind {
            DIRS.get(i)?;
        }
        Some((point(link.kind, q, r), r))
    }
}
fn point(kind: Kind, q: Pt, r: f64) -> Pt {
    match kind {
        Kind::Rim([x, y]) => [q[0] + x * r, q[1] + y * r],
        Kind::Quadrant(i) => [q[0] + r * DIRS[i][0], q[1] + r * DIRS[i][1]],
        _ => q,
    }
}

// One projection per referenced part per transaction, even if several
// dimensions and views depend on it. Do not retain solids in the drawing.
#[derive(Default)]
struct Index {
    // The feature ID survives insertion, suppression and reordering of
    // other cuts. Match only a full circular profile seen along its axis.
    sources: BTreeMap<(u64, usize), Vec<(u64, Point)>>,
    views: BTreeMap<u64, Vec<Landmarks>>,
    sections: BTreeMap<(u64, usize), Option<Landmarks>>,
}
impl Index {
    fn get(&mut self, doc: &Document, p: &Rc<Part>, view: usize) -> Option<&Landmarks> {
        let id = p.spec.model_id;
        let c = &doc.drawing;
        if view >= 3
            || (c.cut.mode != 0 && c.cut.view == view)
            || c.local_cuts.iter().any(|k| k.view == view)
        {
            return self
                .sections
                .entry((id, view))
                .or_insert_with(|| {
                    let one = Document {
                        parts: vec![p.clone()],
                        selected: Some(0),
                        ..Default::default()
                    };
                    if view >= 3 {
                        let cut = c.cuts.get(view - 3)?;
                        let g = placed::Cache::isolated().get(&one, c, cut).ok()?;
                        return Some(Landmarks::section(&g));
                    }
                    if c.cut.mode != 0 && c.cut.view == view {
                        return section::isolated(&one, c, &c.cut, None, None)
                            .ok()
                            .map(|g| Landmarks::section(&g));
                    }
                    let mut m = Landmarks::from_view(
                        solidarcad_step::views(&[p.body().ok()?]).ok()?.get(view)?,
                    );
                    let near = doc
                        .parts
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| {
                            if c.all {
                                !doc.hidden.contains(i)
                            } else {
                                doc.selected == Some(*i)
                            }
                        })
                        .map(|(_, part)| match view {
                            0 => part.bounds(1)[0],
                            1 => -part.bounds(2)[1],
                            _ => part.bounds(0)[0],
                        })
                        .fold(f64::INFINITY, f64::min);
                    for k in c.local_cuts.iter().filter(|k| k.view == view) {
                        let inside = |q| local::inside(k, q);
                        let mut cache = placed::Cache::isolated();
                        let cut = cache
                            .local(&one, c, view, near + k.depth)
                            .ok()
                            .map(|g| Landmarks::section(&g))
                            .unwrap_or_default();
                        let mid = |[a, b]: [Pt; 2]| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
                        m.segments.retain(|&s| !inside(mid(s)));
                        m.segments
                            .extend(cut.segments.into_iter().filter(|&s| inside(mid(s))));
                        for (dst, src) in [
                            (&mut m.vertices, cut.vertices),
                            (&mut m.midpoints, cut.midpoints),
                            (&mut m.circles, cut.circles),
                        ] {
                            dst.retain(|&(q, _)| !inside(q));
                            dst.extend(src.into_iter().filter(|&(q, _)| inside(q)));
                        }
                    }
                    Some(m)
                })
                .as_ref();
        }
        self.views
            .entry(id)
            .or_insert_with(|| {
                p.body()
                    .ok()
                    .and_then(|b| solidarcad_step::views(&[b]).ok())
                    .unwrap_or_default()
                    .iter()
                    .map(Landmarks::from_view)
                    .collect()
            })
            .get(view)
    }
    fn sources(&mut self, doc: &Document, p: &Rc<Part>, view: usize) -> &[(u64, Point)] {
        let key = (p.spec.model_id, view);
        if !self.sources.contains_key(&key) {
            let mut result = Vec::new();
            if let Some(m) = self.get(doc, p, view) {
                for (i, feature) in p.spec.features.iter().enumerate() {
                    if feature.id == 0
                        || p.spec.suppressed.contains(&i)
                        || feature.pull.as_ref().is_some_and(|p| p.is_revolve())
                    {
                        continue;
                    }
                    let project = |q: Pt| -> Option<Pt> {
                        let [u, v, _, o] = feature.frame;
                        let pt = p
                            .spec
                            .component
                            .pose
                            .point(std::array::from_fn(|i| o[i] + q[0] * u[i] + q[1] * v[i]));
                        Some(match view {
                            0 => [pt[0], pt[2]],
                            1 => [pt[0], pt[1]],
                            2 => [-pt[1], pt[2]],
                            _ => doc.drawing.cuts.get(view - 3)?.project(pt)?,
                        })
                    };
                    let profile: Vec<Pt> = if let Some(book) = &feature.book {
                        let Ok(regions) = book.pull_regions() else {
                            continue;
                        };
                        let Ok(ids) = book.picked_regions(&regions) else {
                            continue;
                        };
                        let [k] = ids.as_slice() else {
                            continue;
                        };
                        let Some(region) = regions.get(*k) else {
                            continue;
                        };
                        if region.outer_curves.len() != 1 {
                            continue;
                        }
                        region
                            .region
                            .outer
                            .segs
                            .iter()
                            .flat_map(|edge| edge.polyline(0.035))
                            .map(|q| book.placed([q.x, q.y]))
                            .collect()
                    } else if feature.tool == Tool::Circle && feature.points.len() == 2 {
                        let c = feature.points[0];
                        let r = dimensions::distance(c, feature.points[1]);
                        DIRS.iter()
                            .map(|d| [c[0] + r * d[0], c[1] + r * d[1]])
                            .collect()
                    } else {
                        continue;
                    };
                    let samples: Vec<_> = profile.into_iter().filter_map(project).collect();
                    if samples.len() < 4 {
                        continue;
                    }
                    for &(c, r) in &m.circles {
                        if samples
                            .iter()
                            .all(|&q| (dimensions::distance(q, c) - r).abs() < 0.001)
                        {
                            result.push((feature.id, (c, r)));
                            break;
                        }
                    }
                }
            }
            self.sources.insert(key, result);
        }
        &self.sources[&key]
    }

    fn bind(&mut self, doc: &Document, view: usize, q: Pt, radius: Option<f64>) -> Option<Link> {
        self.pick(doc, view, q, radius, None, false)
    }
    fn pick(
        &mut self,
        doc: &Document,
        view: usize,
        q: Pt,
        radius: Option<f64>,
        owner: Option<u64>,
        face: bool,
    ) -> Option<Link> {
        // The three orthographic views use (x,z), (x,y) and (-y,z).
        // Avoid running HLR for every member of a large pattern.
        let axes = [[0, 2], [0, 1], [1, 2]].get(view).copied();
        let mut matches: Vec<_> = doc
            .parts
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                p.spec.model_id != 0
                    && owner.is_none_or(|id| id == p.spec.model_id)
                    && axes.is_none_or(|axes| {
                        (0..2).all(|i| {
                            let [a, b] = p.bounds(axes[i]);
                            let x = if view == 2 && i == 0 { -q[i] } else { q[i] };
                            x >= a - EPS && x <= b + EPS
                        })
                    })
                    && if doc.drawing.all {
                        !doc.hidden.contains(i)
                    } else {
                        doc.selected == Some(*i)
                    }
            })
            .filter_map(|(_, p)| {
                let m = self.get(doc, p, view)?;
                let mut link = m.bind(p.spec.model_id, q, radius).or_else(|| {
                    if face {
                        m.face(p.spec.model_id, q)
                    } else {
                        None
                    }
                })?;
                if let Some(h) = &mut link.hint
                    && h.radius > EPS
                {
                    let mut matches = self.sources(doc, p, view).iter().filter(|(_, (c, r))| {
                        dimensions::distance(*c, h.at) < EPS && (h.radius - *r).abs() < EPS
                    });
                    if let Some(&(id, _)) = matches.next()
                        && matches.next().is_none()
                    {
                        h.feature = Some(id);
                    }
                }
                if view >= 3 {
                    return Some(([0., 1.], link));
                }
                let [lo, hi] = p.bounds([1, 2, 0][view]);
                let depth = if view == 1 { [-hi, -lo] } else { [lo, hi] };
                Some((depth, link))
            })
            .collect();
        // A common bore through stacked parts projects to one circle. Use
        // the front part only if its whole depth interval is in front of
        // the others. Overlapping intervals cannot be ordered reliably.
        matches.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let ([_, far], mut link) = *matches.first()?;
        if matches.get(1).is_some_and(|(span, _)| span[0] < far - EPS) {
            link.body = None;
        }
        Some(link)
    }
    fn resolve(&mut self, doc: &Document, view: usize, link: Link) -> Option<Point> {
        let row = doc.row_id(link.body?)?;
        let part = &doc.parts[row];
        if let Kind::Quadrant(i) = link.kind {
            DIRS.get(i)?;
        }
        if let Some(id) = link.hint.and_then(|h| h.feature) {
            let &(_, (q, r)) = self
                .sources(doc, part, view)
                .iter()
                .find(|(k, _)| *k == id)?;
            return Some((point(link.kind, q, r), r));
        }
        self.get(doc, part, view)?.resolve(link)
    }
}

impl Sheet {
    pub(super) fn section_snaps(&mut self, view: usize, g: &section::Geometry, hidden: bool) {
        let m = Landmarks::visible_section(g, hidden);
        self.snaps.extend(
            m.vertices
                .into_iter()
                .chain(m.midpoints)
                .map(|(q, _)| (view, q)),
        );
        for (c, r) in m.circles {
            self.rounds.push((view, c, r));
            self.snaps.push((view, c));
            self.snaps
                .extend((0..4).map(|i| (view, point(Kind::Quadrant(i), c, r))));
        }
    }

    pub(super) fn frame_for(&self, f: Frame2, view: usize) -> Option<Frame2> {
        if view < 3 {
            return f.visible[view].then_some(f);
        }
        self.art
            .cuts
            .iter()
            .find(|h| h.index == view - 3)
            .map(|h| h.frame)
    }
}
impl Settings {
    pub(super) fn view_name(&self, view: usize) -> String {
        if view < 3 {
            return layout::NAMES[view].to_owned();
        }
        let id = placed::letter(self, view - 3).unwrap_or('?');
        format!("{id}–{id}")
    }
}

impl Dimension {
    fn attach(&mut self, doc: &Document, index: &mut Index) {
        let mut bind = |p, r| index.bind(doc, self.view, p, r);
        self.links = match self.metric {
            Metric::Linear { a, b, .. } => [bind(a, None), bind(b, None)],
            Metric::Circle { center, radius, .. } => [bind(center, Some(radius)), None],
        };
    }

    pub(super) fn bind_model(&mut self, doc: &Document) -> Result<()> {
        self.attach(doc, &mut Index::default());
        if self.links.iter().flatten().any(|l| l.body.is_none()) {
            return Err("В этой точке совпадают несколько тел. Выберите другую точку или оставьте видимым одно тело.".into());
        }
        Ok(())
    }

    pub(super) fn visible_on(&self, doc: &Document, c: &Settings) -> bool {
        self.links.iter().flatten().all(|l| {
            l.body.and_then(|id| doc.row_id(id)).is_some_and(|i| {
                if c.all {
                    !doc.hidden.contains(&i)
                } else {
                    doc.selected == Some(i)
                }
            })
        })
    }

    fn follow(&self, doc: &Document, index: &mut Index) -> Option<Metric> {
        let mut resolve = |link| index.resolve(doc, self.view, link);
        let mut metric = self.metric;
        match &mut metric {
            Metric::Linear { a, b, vertical } => {
                if let Some(link) = self.links[0] {
                    *a = resolve(link)?.0;
                }
                if let Some(link) = self.links[1] {
                    *b = resolve(link)?.0;
                }
                let k = *vertical as usize;
                if (a[k] - b[k]).abs() < EPS {
                    return None;
                }
            }
            Metric::Circle { center, radius, .. } => {
                let (p, r) = resolve(self.links[0]?)?;
                if r <= 0. {
                    return None;
                }
                *center = p;
                *radius = r;
            }
        }
        Some(metric)
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Leader {
    pub view: usize,
    link: Option<Link>,
    #[serde(skip)]
    pub lost: bool,
}
impl Default for Leader {
    fn default() -> Self {
        Self {
            view: 1,
            link: None,
            lost: false,
        }
    }
}
impl Leader {
    pub fn clear(&mut self) {
        self.link = None;
        self.lost = false;
    }
    pub fn visible(self, doc: &Document, c: &Settings) -> bool {
        !self.lost
            && self.link.is_none_or(|link| {
                link.body.and_then(|id| doc.row_id(id)).is_some_and(|row| {
                    if c.all {
                        !doc.hidden.contains(&row)
                    } else {
                        doc.selected == Some(row)
                    }
                })
            })
    }
}
impl Settings {
    pub(super) fn remove_leader(&mut self, i: usize) {
        self.leaders.remove(i);
        if i < self.linked_items.len() {
            self.linked_items.remove(i);
        }
        if i < self.leader_anchors.len() {
            self.leader_anchors.remove(i);
        }
    }
    pub(super) fn remove_section(&mut self, i: usize) {
        self.cuts.remove(i);
        let view = 3 + i;
        self.marks.retain_mut(|m| {
            if m.view == view {
                return false;
            }
            if m.view > view {
                m.view -= 1;
            }
            true
        });
        self.measurements.retain_mut(|m| {
            if m.view == view {
                return false;
            }
            if m.view > view {
                m.view -= 1;
            }
            true
        });
        for k in (0..self.leader_anchors.len().min(self.leaders.len())).rev() {
            if self.leader_anchors[k].view == view {
                self.remove_leader(k);
            } else if self.leader_anchors[k].view > view {
                self.leader_anchors[k].view -= 1;
            }
        }
    }
    pub(super) fn place_leader(
        &mut self,
        doc: &Document,
        index: Option<usize>,
        view: usize,
        q: Pt,
    ) -> Result<()> {
        let owner = index.and_then(|i| self.linked_items.get(i).copied().flatten());
        let mut map = Index::default();
        let link = map
            .pick(doc, view, q, None, owner, false)
            .or_else(|| map.pick(doc, view, q, None, owner, true))
            .ok_or("Укажите точку на проекции нужной детали.")?;
        let id = link
            .body
            .ok_or("В этой точке совпадают несколько деталей. Выберите другую точку.")?;
        let row = doc.row_id(id).ok_or("Не найдено тело выноски")?;
        let anchor = Leader {
            view,
            link: Some(link),
            lost: false,
        };
        self.leader_anchors
            .resize(self.leaders.len(), Leader::default());
        if let Some(i) = index {
            self.leaders.get_mut(i).ok_or("Выноска удалена")?.1 = q;
            self.leader_anchors[i] = anchor;
        } else {
            let number = spec::position(doc, self, row)?;
            self.linked_items.resize(self.leaders.len(), None);
            self.linked_items.push(Some(id));
            self.leaders.push((number, q, [25., -20.]));
            self.leader_anchors.push(anchor);
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct MarkLinks([Option<Link>; 2]);

impl marks::Mark {
    pub(super) fn same_geometry(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.view == other.view
            && self.point == other.point
            && self.vertical == other.vertical
            && (!matches!(self.kind, 0 | 1 | 5) || self.nom == other.nom)
    }
    fn attach(&mut self, doc: &Document, index: &mut Index) {
        if self.kind == 6 {
            return;
        }
        let mut links = [None, None];
        if matches!(self.kind, 0 | 5) {
            let radius = if self.kind == 0 {
                self.nom / 2.
            } else {
                self.nom
            };
            links[0] = index.bind(doc, self.view, self.point, Some(radius));
        }
        if links[0].is_none() {
            links[0] = index.bind(doc, self.view, self.point, None);
        }
        if self.kind == 1 {
            let mut end = self.point;
            end[usize::from(self.vertical)] += self.nom;
            links[1] = index.bind(doc, self.view, end, None);
        }
        if links != [None; 2] {
            self.anchors = Some(Box::new(MarkLinks(links)));
        }
    }
    fn follow(&mut self, doc: &Document, index: &mut Index) -> Option<()> {
        let [a, b] = self.anchors.as_ref()?.0;
        let mut next = self.point;
        let mut nom = self.nom;
        if let Some(link) = a {
            let (q, r) = index.resolve(doc, self.view, link)?;
            next = q;
            if link.kind == Kind::Circle {
                nom = if self.kind == 0 { 2. * r } else { r };
            }
        }
        if let Some(link) = b {
            let k = usize::from(self.vertical);
            let end = index.resolve(doc, self.view, link)?.0;
            nom = end[k] - next[k];
            if nom <= EPS || (end[1 - k] - next[1 - k]).abs() > EPS {
                return None;
            }
        }
        self.point = next;
        self.nom = nom;
        Some(())
    }
}

impl Document {
    // Deleting the last body must not let a newly created part inherit a
    // dangling drawing reference by reusing its number.
    pub(in crate::editor) fn dimension_bodies(&self) -> impl Iterator<Item = u64> + '_ {
        self.drawing
            .measurements
            .iter()
            .flat_map(|m| m.links.iter().flatten())
            .chain(
                self.drawing
                    .leader_anchors
                    .iter()
                    .filter_map(|a| a.link.as_ref()),
            )
            .chain(
                self.drawing
                    .marks
                    .iter()
                    .filter_map(|m| m.anchors.as_ref())
                    .flat_map(|l| l.0.iter().flatten()),
            )
            .filter_map(|l| l.body)
            .filter(|&id| id <= u32::MAX as u64)
    }

    pub(in crate::editor) fn refresh_dimensions(&mut self, before: Option<&Document>) {
        if self.drawing.measurements.is_empty()
            && self.drawing.leaders.is_empty()
            && self.drawing.marks.is_empty()
        {
            return;
        }
        if let Some(old) = before
            && old.parts.len() == self.parts.len()
            && self
                .parts
                .iter()
                .zip(&old.parts)
                .all(|(p, q)| Rc::ptr_eq(p, q))
            && old.hidden == self.hidden
            && old.drawing.marks.len() == self.drawing.marks.len()
            && old
                .drawing
                .marks
                .iter()
                .zip(&self.drawing.marks)
                .all(|(m, n)| m.same_geometry(n))
            && old.drawing.cut == self.drawing.cut
            && old.drawing.cuts == self.drawing.cuts
            && old.drawing.local_cuts == self.drawing.local_cuts
            && old
                .drawing
                .leaders
                .iter()
                .map(|l| l.1)
                .eq(self.drawing.leaders.iter().map(|l| l.1))
            && old.drawing.leader_anchors == self.drawing.leader_anchors
            && old.drawing.all == self.drawing.all
            && (self.drawing.all || old.selected == self.selected)
        {
            return;
        }
        let mut old = Index::default();
        let mut new = Index::default();
        let mut dims = self.drawing.measurements.clone();
        for (i, dim) in dims.iter_mut().enumerate() {
            // Migrate old files only on an actual model edit. A free point
            // that does not coincide with a snap remains a model coordinate.
            if dim.links == [None; 2]
                && let Some(src) = before
                && src
                    .drawing
                    .measurements
                    .get(i)
                    .is_some_and(|m| m.metric == dim.metric && m.view == dim.view)
            {
                dim.attach(src, &mut old);
            }
            // Older projects already have an owner and coordinate ranks.
            // Recover their geometric witnesses from the *previous* shape.
            if let Some(src) = before {
                for link in dim.links.iter_mut().flatten().filter(|l| l.hint.is_none()) {
                    if let Some(id) = link.body
                        && let Some((q, r)) = old.resolve(src, dim.view, *link)
                        && let Some(upgraded) = old.pick(
                            src,
                            dim.view,
                            q,
                            (link.kind == Kind::Circle).then_some(r),
                            Some(id),
                            false,
                        )
                        && upgraded.body == Some(id)
                        && upgraded.kind == link.kind
                    {
                        *link = upgraded;
                    }
                }
            }
            if dim.links != [None; 2] {
                match dim.follow(self, &mut new) {
                    Some(metric) => {
                        dim.metric = metric;
                        dim.lost = false;
                    }
                    None => dim.lost = true,
                }
            }
        }
        self.drawing.measurements = dims;
        let mut marks = self.drawing.marks.clone();
        for (i, m) in marks.iter_mut().enumerate() {
            if m.anchors.is_none()
                && let Some(src) = before
            {
                if src
                    .drawing
                    .marks
                    .get(i)
                    .is_some_and(|other| m.same_geometry(other))
                {
                    m.attach(src, &mut old);
                } else {
                    m.attach(self, &mut new);
                }
            }
            if m.anchors.is_some() {
                m.lost = m.follow(self, &mut new).is_none();
            }
        }
        self.drawing.marks = marks;
        let mut anchors = self.drawing.leader_anchors.clone();
        let mut leaders = self.drawing.leaders.clone();
        anchors.truncate(leaders.len());
        for (i, (_, q, _)) in leaders.iter_mut().enumerate() {
            let mut a = anchors.get(i).copied().unwrap_or_default();
            if a.link.is_none()
                && let Some(src) = before
            {
                let owner = self.drawing.linked_items.get(i).copied().flatten();
                let previous = src.drawing.leaders.get(i).is_some_and(|l| l.1 == *q)
                    && src
                        .drawing
                        .leader_anchors
                        .get(i)
                        .copied()
                        .unwrap_or_default()
                        .view
                        == a.view;
                let (doc, index) = if previous {
                    (src, &mut old)
                } else {
                    (&*self, &mut new)
                };
                a.link = index
                    .pick(doc, a.view, *q, None, owner, false)
                    .or_else(|| owner.and_then(|_| index.pick(doc, a.view, *q, None, owner, true)));
            }
            if let Some(link) = a.link {
                if let Some((point, _)) = new.resolve(self, a.view, link) {
                    *q = point;
                    a.lost = false;
                } else {
                    a.lost = true;
                }
                if anchors.len() <= i {
                    anchors.resize(i + 1, Leader::default());
                }
                anchors[i] = a;
            }
        }
        self.drawing.leader_anchors = anchors;
        self.drawing.leaders = leaders;
    }
}

#[cfg(test)]
mod tests;
