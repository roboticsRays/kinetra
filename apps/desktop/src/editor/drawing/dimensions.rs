use super::*;
use solidarcad_step::Projection;

/// Model coordinates are independent of paper scale and view placement.
/// A linear offset is measured from the first point, a shelf from its centre.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) enum Metric {
    Linear {
        a: Pt,
        b: Pt,
        vertical: bool,
    },
    Circle {
        center: Pt,
        radius: f64,
        radial: bool,
    },
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Dimension {
    #[serde(default, skip_serializing_if = "no_links")]
    pub links: [Option<associative::Link>; 2],
    #[serde(skip)]
    pub lost: bool,
    pub view: usize,
    pub metric: Metric,
    pub offset: Pt,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub(super) enum Tag {
    Overall(usize),
    Shoulder(i64),
    Centers(usize, i64, bool),
    Diameter(usize, i64),
    Pitch(usize, i64),
    Manual(usize),
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Moved {
    pub tag: Tag,
    pub delta: Pt,
    pub hidden: bool,
}
impl Settings {
    pub(super) fn adjustment(&mut self, tag: Tag) -> &mut Moved {
        let i = self
            .adjustments
            .iter()
            .position(|a| a.tag == tag)
            .unwrap_or_else(|| {
                self.adjustments.push(Moved {
                    tag,
                    delta: [0.; 2],
                    hidden: false,
                });
                self.adjustments.len() - 1
            });
        &mut self.adjustments[i]
    }
}
pub(super) struct LabelHit {
    pub tag: Tag,
    pub at: Pt,
    pub half: Pt,
    pub text: String,
}
impl LabelHit {
    pub fn contains(&self, p: Pt, tol: f64) -> bool {
        (0..2).all(|j| (p[j] - self.at[j]).abs() <= self.half[j] + tol)
    }
}
pub(super) fn distance(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn no_links(links: &[Option<associative::Link>; 2]) -> bool {
    links.iter().all(Option::is_none)
}
impl Dimension {
    pub fn caption(self, qty: usize) -> String {
        match self.metric {
            Metric::Linear { a, b, vertical } => {
                fmt((a[vertical as usize] - b[vertical as usize]).abs())
            }
            Metric::Circle { radius, radial, .. } => {
                let prefix = if qty > 1 {
                    format!("{qty}×")
                } else {
                    String::new()
                };
                if radial {
                    format!("{prefix}R{}", fmt(radius))
                } else {
                    format!("{prefix}Ø{}", fmt(2. * radius))
                }
            }
        }
    }
    pub fn render(self, s: &mut Sheet, f: Frame2, qty: usize) -> Result<()> {
        self.render_caption(s, f, self.caption(qty))
    }
    fn render_caption(self, s: &mut Sheet, f: Frame2, text: String) -> Result<()> {
        let width = s.font.width(&text, 3.5);
        match self.metric {
            Metric::Linear { a, b, vertical } => {
                let tr = |[x, y]: Pt| if vertical { [y, x] } else { [x, y] };
                let [mut x, mut y] = tr(f.point(self.view, a));
                let [mut u, mut z] = tr(f.point(self.view, b));
                let [along, across] = tr(self.offset);
                let v = y + across;
                if x > u {
                    std::mem::swap(&mut x, &mut u);
                    std::mem::swap(&mut y, &mut z);
                }
                if u - x < 1e-6 || text == "0" {
                    return Err("Укажите две разные точки размера".into());
                }
                let exterior = u - x < width + 9.;
                let ext = if exterior { 6. } else { 0. };
                let center = (x + u) / 2. + along;
                let line = |s: &mut Sheet, a, b| s.paths.push((0, vec![tr(a), tr(b)]));
                for (p, start, sign) in [(x, y, 1.), (u, z, -1.)] {
                    line(s, [p, start], [p, v + 2. * (v - start).signum()]);
                    let tail = p + sign * if exterior { -3.8 } else { 3.8 };
                    s.head(tr([p, v]), tr([tail, v]), 3.8, 0.6);
                }
                line(
                    s,
                    [(x - ext).min(center - width / 2. - 1.), v],
                    [(u + ext).max(center + width / 2. + 1.), v],
                );
                s.texts.push((tr([center, v - 3.]), 3.5, text, vertical));
            }
            Metric::Circle { center, radius, .. } => {
                let [x, y] = f.point(self.view, center);
                let [dx, dy] = self.offset;
                let len = dx.hypot(dy);
                if radius <= 0. || len < 0.01 {
                    return Err("Сместите полку от центра окружности".into());
                }
                let r = radius * f.s;
                let (a, b) = (x + dx * r / len, y + dy * r / len);
                let (u, v) = (x + dx, y + dy);
                let end = u + (width + 3.) * if dx < 0. { -1. } else { 1. };
                s.line(0, a, b, u, v);
                s.arrow(a, b, u, v);
                s.line(0, u, v, end, v);
                s.text((u + end) / 2., v - 3., 3.5, &text);
            }
        }
        Ok(())
    }
}
fn diameter_key(radius: f64) -> i64 {
    (2000. * radius).round() as i64
}

/// Recognise a uniform circular array, excluding arbitrary clusters of holes.
fn pitch(points: &[Pt]) -> Option<(Pt, f64)> {
    if points.len() < 3 {
        return None;
    }
    let n = points.len() as f64;
    let c = std::array::from_fn(|i| points.iter().map(|p| p[i]).sum::<f64>() / n);
    let r = distance(c, points[0]);
    if r < 0.001 || points.iter().any(|&p| (distance(c, p) - r).abs() > 0.001) {
        return None;
    }
    let mut angles: Vec<_> = points
        .iter()
        .map(|p| (p[1] - c[1]).atan2(p[0] - c[0]))
        .collect();
    angles.sort_by(f64::total_cmp);
    angles
        .windows(2)
        .all(|a| (a[1] - a[0] - std::f64::consts::TAU / n).abs() * r < 0.002)
        .then_some((c, r))
}
// Exact segment intersection and rectangle clipping for leader placement.
fn cross(a: Pt, b: Pt, p: Pt) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}
fn crosses(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    cross(a, b, c) * cross(a, b, d) < 0. && cross(c, d, a) * cross(c, d, b) < 0.
}
fn touches(a: Pt, b: Pt, (p, h): (Pt, Pt)) -> bool {
    let (mut lo, mut hi) = (0f64, 1f64);
    for j in 0..2 {
        let v = b[j] - a[j];
        if v.abs() < 1e-8 {
            if (a[j] - p[j]).abs() > h[j] {
                return false;
            }
        } else {
            let t = (p[j] - a[j]) / v;
            let e = h[j] / v.abs();
            lo = lo.max(t - e);
            hi = hi.min(t + e);
        }
    }
    lo <= hi
}
impl Sheet {
    fn record_dimension(
        &mut self,
        c: &Settings,
        f: Frame2,
        tag: Tag,
        mut dim: Dimension,
        qty: usize,
    ) -> Result<()> {
        if let Some(a) = c.adjustments.iter().find(|a| a.tag == tag) {
            if a.hidden {
                return Ok(());
            }
            for j in 0..2 {
                dim.offset[j] += a.delta[j];
            }
        }
        let mut caption = dim.caption(qty);
        if matches!(tag, Tag::Diameter(..)) && matches!(dim.metric, Metric::Linear { .. }) {
            caption.insert(0, 'Ø');
        }
        dim.render_caption(self, f, caption)?;
        let (at, h, text, vertical) = self.texts.last().unwrap();
        let mut half = [(self.font.width(text, *h) + self.skew() * h) / 2., h / 2.];
        if *vertical {
            half.swap(0, 1);
        }
        if at[0] - half[0] < 20.
            || at[0] + half[0] > self.w - 5.
            || at[1] - half[1] < 5.
            || at[1] + half[1] > self.h - 7.
            || (at[1] + half[1] > self.h - 65. && at[0] + half[0] > self.w - 192.)
        {
            return Err(format!(
                "Размер «{text}» за рамкой. Измените отступ или верните авторасстановку."
            )
            .into());
        }
        if self.labels.iter().any(|other| {
            (0..2).all(|j| (other.at[j] - at[j]).abs() < half[j] + other.half[j] + 0.5)
        }) {
            self.issues += 1;
        }
        self.labels.push(LabelHit {
            tag,
            at: *at,
            half,
            text: text.clone(),
        });
        Ok(())
    }
    fn overall(
        &mut self,
        c: &Settings,
        f: Frame2,
        views: &[Projection],
        axis: usize,
        view: usize,
        vertical: bool,
    ) -> Result<()> {
        let [[l, t], [r, b]] = f.bounds(view);
        let [mut a, mut end] = if vertical {
            [[l, t], [l, b]]
        } else {
            [[l, t], [r, t]]
        };
        let j = vertical as usize;
        let k = 1 - j;
        let base = a[k] - 12.;
        // Each extension starts on the actual silhouette, including stepped parts.
        for anchor in [&mut a, &mut end] {
            if let Some(p) = views[view]
                .paths
                .iter()
                .flat_map(|(_, p)| p)
                .map(|&p| f.point(view, p))
                .filter(|p| (p[j] - anchor[j]).abs() < 0.001)
                .min_by(|p, q| p[k].total_cmp(&q[k]))
            {
                anchor[k] = p[k];
            }
        }
        let mut offset = [0.; 2];
        offset[k] = base - a[k];
        let dim = Dimension {
            links: [None; 2],
            lost: false,
            view,
            metric: Metric::Linear {
                a: f.model(view, a),
                b: f.model(view, end),
                vertical,
            },
            offset,
        };
        self.record_dimension(c, f, Tag::Overall(axis), dim, 1)
    }
    // Dimension a small number of full, horizontal shoulders from the
    // bottom datum. Ignore internal lines and interrupted silhouettes.
    fn shoulders(&mut self, c: &Settings, f: Frame2, front: &Projection) -> Result<()> {
        let [[_, t], [r, b]] = f.bounds(0);
        let mut levels = vec![];
        for (hidden, edge) in &front.paths {
            if *hidden || edge.len() != 2 {
                continue;
            }
            let [x, y] = f.point(0, edge[0]);
            let [u, v] = f.point(0, edge[1]);
            if (v - y).abs() < 0.001 && (u - x).abs() > 3. && y > t + 1. && y < b - 1. {
                levels.push([x.max(u), y]);
            }
        }
        levels.sort_by(|a, b| b[1].total_cmp(&a[1]).then_with(|| b[0].total_cmp(&a[0])));
        levels.dedup_by(|a, b| (a[1] - b[1]).abs() < 0.001);
        let mut prev = r;
        if levels.first().is_none_or(|p| (p[0] - r).abs() > 0.002)
            || levels.len() > 2
            || levels.iter().any(|q| {
                let bad = q[0] > prev + 0.002;
                prev = q[0];
                bad
            })
        {
            return Ok(());
        }
        for (j, p) in levels.into_iter().enumerate() {
            let x = r + 10. + j as f64 * 8.;
            if x + 3. > if f.visible[2] { f.side } else { self.w - 6. } {
                continue;
            }
            let a = f.model(0, [r, b]);
            let end = f.model(0, p);
            self.record_dimension(
                c,
                f,
                Tag::Shoulder(((end[1] - a[1]) * 1000.).round() as i64),
                Dimension {
                    links: [None; 2],
                    lost: false,
                    view: 0,
                    metric: Metric::Linear {
                        a,
                        b: end,
                        vertical: true,
                    },
                    offset: [x - r, 0.],
                },
                1,
            )?;
        }
        Ok(())
    }
    fn center_distances(
        &mut self,
        c: &Settings,
        f: Frame2,
        view: usize,
        key: i64,
        points: &[Pt],
    ) -> Result<()> {
        if !matches!(points.len(), 2 | 4) {
            return Ok(());
        }
        let mut p: Vec<_> = points.iter().map(|&q| f.point(view, q)).collect();
        let [_, [r, b]] = f.bounds(view);
        for vertical in [false, true] {
            let i = vertical as usize;
            let j = 1 - i;
            p.sort_by(|a, b| b[j].total_cmp(&a[j]).then_with(|| a[i].total_cmp(&b[i])));
            let paired = |a: Pt, b: Pt| (a[j] - b[j]).abs() < 0.001 && (a[i] - b[i]).abs() > 0.001;
            if !paired(p[0], p[1])
                || (p.len() == 4
                    && (!paired(p[2], p[3])
                        || (p[0][i] - p[2][i]).abs() > 0.001
                        || (p[1][i] - p[3][i]).abs() > 0.001))
            {
                continue;
            }
            let mut offset = [0.; 2];
            offset[j] = if vertical { r + 10. } else { b + 10. } - p[0][j];
            let metric = Metric::Linear {
                a: f.model(view, p[0]),
                b: f.model(view, p[1]),
                vertical,
            };
            self.record_dimension(
                c,
                f,
                Tag::Centers(view, key, vertical),
                Dimension {
                    links: [None; 2],
                    lost: false,
                    view,
                    metric,
                    offset,
                },
                1,
            )?;
        }
        Ok(())
    }
    // For a circular end view prefer a true diameter between two parallel
    // generators on the longitudinal view. Both silhouette edges have to be
    // visible and share the same span. A shelf remains the fallback.
    fn axial_diameter(
        &mut self,
        c: &Settings,
        f: Frame2,
        view: usize,
        key: i64,
        center: Pt,
        lanes: &mut [usize; 2],
    ) -> Result<bool> {
        let [[x, y], [u, v]] = f.bounds(view);
        let [cx, cy] = f.point(view, center);
        if (cx - (x + u) * 0.5).abs() > 0.002 || (cy - (y + v) * 0.5).abs() > 0.002 {
            return Ok(false);
        }
        let d = key as f64 / 1000. * f.s;
        let tag = Tag::Diameter(view, key);
        let [[l, t], [r, b]] = f.bounds(0);
        let vertical = view == 2;
        let tr = |[x, y]: Pt| if vertical { [y, x] } else { [x, y] };
        let [min, start] = tr([l, t]);
        let [max, end] = tr([r, b]);
        let mid = (min + max) * 0.5;
        let a = mid - d * 0.5;
        let z = mid + d * 0.5;
        // Put the outside diameter above the circular end view, leaving
        // the side margins free for the hole and bolt-circle leaders.
        if (d - u + x).abs() < 0.002 && view == 2 && (c.cut.mode == 0 || c.cut.view != 2) {
            if y >= 24. && (u < self.w - 40. || y > 43.) {
                self.record_dimension(
                    c,
                    f,
                    tag,
                    Dimension {
                        links: [None; 2],
                        lost: false,
                        view,
                        metric: Metric::Linear {
                            a: f.model(view, [x, cy]),
                            b: f.model(view, [u, cy]),
                            vertical: false,
                        },
                        offset: [0., y - 12. - cy],
                    },
                    1,
                )?;
                return Ok(true);
            }
            return Ok(false);
        }
        let Some(span) = self
            .generators(0, !vertical, mid, d * 0.5)
            .into_iter()
            .min_by(|s, o| s[0].total_cmp(&o[0]))
        else {
            return Ok(false);
        };
        // The major steps should be readable from outside the profile.
        // Leave blind bores and shoulders deep inside the part on a shelf.
        let side = usize::from(end - span[1] < span[0] - start);
        if lanes[side] >= 3 || (span[side] - [start, end][side]).abs() > 0.32 * (end - start) {
            return Ok(false);
        }
        let base = if side == 0 { start } else { end };
        let line = base + (if side == 0 { -1. } else { 1. }) * (11. + lanes[side] as f64 * 9.);
        let at = tr([mid, line - 3.]);
        let half = tr([
            (self.font.width(&format!("Ø{}", fmt(d / f.s)), 3.5) + 1.) * 0.5,
            2.4,
        ]);
        if at[0] - half[0] < 22.
            || at[1] - half[1] < 7.
            || at[0] + half[0] > self.w - 7.
            || (vertical && side == 1 && f.visible[2] && line > f.side - 10.)
            || (!vertical && side == 1 && f.visible[1] && line > f.t - 10.)
            || self.texts.iter().any(|(p, h, s, rot)| {
                let mut other = [self.font.width(s, *h) / 2. + 1., h / 2. + 1.];
                if *rot {
                    other.swap(0, 1);
                }
                !s.is_empty() && (0..2).all(|j| (p[j] - at[j]).abs() < half[j] + other[j])
            })
        {
            return Ok(false);
        }
        let anchor = span[side];
        self.record_dimension(
            c,
            f,
            tag,
            Dimension {
                links: [None; 2],
                lost: false,
                view: 0,
                metric: Metric::Linear {
                    a: f.model(0, tr([a, anchor])),
                    b: f.model(0, tr([z, anchor])),
                    vertical,
                },
                offset: tr([0., line - anchor]),
            },
            1,
        )?;
        lanes[side] += 1;
        Ok(true)
    }
    fn auto_circle(
        &mut self,
        c: &Settings,
        f: Frame2,
        tag: Tag,
        view: usize,
        points: &[Pt],
        radius: f64,
        annotations_start: usize,
    ) -> Result<()> {
        let [[l, top], [r, bottom]] = f.bounds(view);
        let right_dimension = self
            .labels
            .iter()
            .any(|label| matches!(label.tag,Tag::Centers(v,_,true) if v==view));
        let mut dim = Dimension {
            links: [None; 2],
            lost: false,
            view,
            metric: Metric::Circle {
                center: points[0],
                radius,
                radial: false,
            },
            offset: [0.; 2],
        };
        let width = self.font.width(&dim.caption(points.len()), 3.5) + 3.;
        let mut best = f64::INFINITY;
        let boxes: Vec<_> = self
            .texts
            .iter()
            .filter(|(_, _, s, _)| !s.is_empty())
            .map(|(p, h, s, rot)| {
                let mut half = [self.font.width(s, *h) / 2. + 1., h / 2. + 1.];
                if *rot {
                    half.swap(0, 1);
                }
                (*p, half)
            })
            .collect();
        let segments: Vec<_> = self.paths[annotations_start..]
            .iter()
            .filter(|(_, p)| p.len() == 2)
            .map(|(_, p)| (p[0], p[1]))
            .collect();
        // Score shelf positions on either side. Keep the text out of neighbouring
        // views, existing dimensions and user callouts before comparing length.
        for sign in [1., -1.] {
            let u = if sign > 0. {
                r + if right_dimension { 15. } else { 8. }
            } else {
                l - if c.dims && view != 2 { 21. } else { 8. }
            };
            let x = u + sign * width * 0.5;
            if x - width / 2. < 21. || x + width / 2. > self.w - 6. {
                continue;
            }
            for &center in points {
                let [cx, cy] = f.point(view, center);
                for n in 0..24 {
                    let step = if n % 2 == 0 { 1. } else { -1. } * (n / 2) as f64 * 9.;
                    let lower = if x + width / 2. < self.w - 192. {
                        self.h - 10.
                    } else {
                        self.h - 76.
                    };
                    let v = (cy - 10. + step).clamp(13., lower);
                    let y = v - 3.;
                    let length = (u - cx).hypot(v - cy);
                    let mut score = length + step.abs() * 0.22 + if sign < 0. { 4. } else { 0. };
                    // Avoid stacking a whole row of callouts on one side.
                    let crowded = self
                        .labels
                        .iter()
                        .filter(|label| {
                            matches!(label.tag,Tag::Diameter(i,_)|Tag::Pitch(i,_) if i==view)
                                && if sign > 0. {
                                    label.at[0] > r
                                } else {
                                    label.at[0] < l
                                }
                        })
                        .count();
                    score += crowded as f64 * 8.;
                    if x - width / 2. < 92. && y < 23. && self.art.reversed.is_some() {
                        score += 2000.;
                    }
                    // A shelf on another row may clash with dimensions on that
                    // row even if it is outside the projected solid itself.
                    if y < top - 8. || v > bottom + 8. {
                        score += 280.;
                    }
                    if view != 1 && f.visible[1] && v >= f.t - 10. {
                        score += 1800.;
                    }
                    if view == 1 && y <= f.top + f.dz * f.s + 7. {
                        score += 1800.;
                    }
                    if (v - cy).abs() < 4. {
                        score += 20.;
                    }
                    for i in 0..3 {
                        if !f.visible[i] || i == view {
                            continue;
                        }
                        let [[a, b], [d, e]] = f.bounds(i);
                        if x + width / 2. > a - 3.
                            && x - width / 2. < d + 3.
                            && y > b - 6.
                            && y < e + 6.
                        {
                            score += 1000.;
                        }
                    }
                    if score >= best {
                        continue;
                    }
                    let shelf = ([x, y + 1.], [width / 2. + 1., 3.8]);
                    let end = [u, v];
                    let arrow = [
                        cx + (u - cx) * radius * f.s / length,
                        cy + (v - cy) * radius * f.s / length,
                    ];
                    if boxes.iter().any(|&(p, h)| {
                        (0..2).all(|j| (p[j] - shelf.0[j]).abs() < shelf.1[j] + h[j])
                            || touches(arrow, end, (p, h))
                    }) {
                        score += 2000.;
                    }
                    if segments.iter().any(|&(a, b)| touches(a, b, shelf)) {
                        score += 1400.;
                    }
                    // Crossing an extension is preferable to crossing a leader.
                    for &(a, b) in &segments {
                        if crosses(a, b, arrow, end) {
                            let axial = (a[0] - b[0]).abs() < 0.001 || (a[1] - b[1]).abs() < 0.001;
                            score += if axial { 6. } else { 170. };
                        }
                    }
                    if score < best
                        && self.rounds.iter().any(|&(i, q, r)| {
                            i == view
                                && distance(q, center) > 0.001
                                && interaction::segment_distance(f.point(i, q), arrow, end)
                                    < r * f.s + 0.8
                        })
                    {
                        score += 90.;
                    }
                    if score < best {
                        best = score;
                        dim.metric = Metric::Circle {
                            center,
                            radius,
                            radial: false,
                        };
                        dim.offset = [u - cx, v - cy];
                    }
                }
            }
        }
        if !best.is_finite() {
            self.issues += 1;
            return Ok(());
        }
        if best >= 1000. {
            self.issues += 1;
        }
        if let Tag::Pitch(..) = tag
            && !c.adjustments.iter().any(|a| a.tag == tag && a.hidden)
        {
            let [x, y] = f.point(view, points[0]);
            self.paths.push((
                3,
                (0..=160)
                    .map(|i| {
                        let a = std::f64::consts::TAU * i as f64 / 160.;
                        [x + radius * f.s * a.cos(), y + radius * f.s * a.sin()]
                    })
                    .collect(),
            ));
        }
        self.record_dimension(c, f, tag, dim, points.len())
    }
    pub(super) fn dimensions(
        &mut self,
        doc: &Document,
        c: &Settings,
        f: Frame2,
        views: &[Projection],
        annotations_start: usize,
    ) -> Result<()> {
        for (i, &dim) in c.measurements.iter().enumerate() {
            if dim.view>=3+c.cuts.len(){return Err("Неизвестный вид размера".into());}
            let Some(f)=self.frame_for(f,dim.view) else {continue;};
            if dim.lost {
                return Err(format!("Размер {} потерял опору. Удалите размер и выберите опору заново.", i + 1).into());
            }
            if !dim.visible_on(doc, c) {
                return Err(format!("Размер {} относится к другому телу. Верните его на чертёж или удалите размер.", i + 1).into());
            }
            if let Metric::Circle { center, radius, .. } = dim.metric
                && !self.rounds.iter().any(|&(v, q, r)| {
                    v == dim.view && distance(q, center) < 0.001 && (r - radius).abs() < 0.001
                })
            {
                return Err(format!(
                    "Размер {} потерял окружность. Удалите его и выберите опору заново.",
                    i + 1
                )
                .into());
            }
            self.record_dimension(c, f, Tag::Manual(i), dim, 1)?;
        }
        let mut groups = std::collections::BTreeMap::<(usize, i64), Vec<Pt>>::new();
        let mut round = [false; 3];
        if c.diameters {
            for &(i, q, radius) in &self.rounds {
                if i>=3 {continue;}
                let [[l, t], [r, b]] = f.bounds(i);
                let d = 2. * radius * f.s;
                let [x, y] = f.point(i, q);
                if (d - r + l).abs() < 0.002
                    && (d - b + t).abs() < 0.002
                    && (x - l - d / 2.).abs() < 0.002
                    && (y - t - d / 2.).abs() < 0.002
                {
                    round[i] = true;
                }
                if c.marks.iter().any(|m|m.describes(i,radius)) || c.measurements.iter().any(|m| {
                    m.view == i && matches!(m.metric, Metric::Circle {radius: r,..} if (r-radius).abs()<0.001)
                }) {continue;}
                let points = groups.entry((i, diameter_key(radius))).or_default();
                if !points.iter().any(|&p| distance(p, q) < 0.001) {
                    points.push(q);
                }
            }
        }
        if c.dims {
            if !round[0] && !round[1] {
                self.overall(c, f, views, 0, 0, false)?;
            }
            if !round[0] && !round[2] {
                self.overall(c, f, views, 2, 0, true)?;
            }
            if !round[1] && !round[2] {
                if f.visible[1] {
                    self.overall(c, f, views, 1, 1, true)?;
                } else if f.visible[2] {
                    self.overall(c, f, views, 1, 2, false)?;
                }
            }
        }
        if c.dims && c.cut.mode == 0 && round[1] && !round[0] {
            self.shoulders(c, f, &views[0])?;
        }
        let mut centers_labeled = [false; 3];
        for (&(view, key), points) in &groups {
            if c.dims && c.cut.mode == 0 && !centers_labeled[view] && pitch(points).is_none() {
                let n = self.labels.len();
                self.center_distances(c, f, view, key, points)?;
                centers_labeled[view] = self.labels.len() != n;
            }
        }
        let mut pitches: Vec<(usize, Pt, f64)> = vec![];
        let mut lanes = [0, 0];
        for ((view, key), points) in groups {
            if c.dims
                && view != 0
                && round[view]
                && points.len() == 1
                && self.axial_diameter(c, f, view, key, points[0], &mut lanes)?
            {
                continue;
            }
            self.auto_circle(
                c,
                f,
                Tag::Diameter(view, key),
                view,
                &points,
                key as f64 / 2000.,
                annotations_start,
            )?;
            if let Some((center, r)) = pitch(&points)
                && !self.rounds.iter().chain(&pitches).any(|&(i, p, radius)| {
                    i == view && distance(center, p) < 0.001 && (r - radius).abs() < 0.001
                })
            {
                pitches.push((view, center, r));
                self.auto_circle(
                    c,
                    f,
                    Tag::Pitch(view, diameter_key(r)),
                    view,
                    &[center],
                    r,
                    annotations_start,
                )?;
            }
        }
        Ok(())
    }
}
