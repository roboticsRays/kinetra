use super::*;

// Keep the hit rectangle and the painted text together. A long column of
// dimensions from one datum can exhaust the space below the first label.
pub(super) fn place_dimension(area: Rect, bounds: Rect, used: &[Rect]) -> Rect {
    if !area.intersects(bounds) || area.width() > bounds.width() || area.height() > bounds.height()
    {
        return area;
    }
    let start = Rect::from_min_size(
        area.min.max(bounds.min).min(bounds.max - area.size()),
        area.size(),
    );
    let free = |candidate: Rect| !used.iter().any(|r| r.intersects(candidate));
    if free(start) {
        return start;
    }
    let stride = start.size() + vec2(5., 5.);
    // Search nearby rows first, then adjacent columns. Limit search on
    // sketches too dense for all dimensions to fit at the current zoom.
    for radius in 1..=16 {
        for col in 0..=radius / 2 {
            let row = radius - col * 2;
            for dx in [col, -col].into_iter().take(if col == 0 { 1 } else { 2 }) {
                for dy in [row, -row].into_iter().take(if row == 0 { 1 } else { 2 }) {
                    let next = start.translate(vec2(dx as f32 * stride.x, dy as f32 * stride.y));
                    if bounds.contains_rect(next) && free(next) {
                        return next;
                    }
                }
            }
        }
    }
    start
}

#[test]
fn dense_datum_dimensions_stay_visible_and_separate() {
    for scale in [1., 1.5, 2.] {
        let bounds = Rect::from_min_size(pos2(40., 35.), vec2(1440., 880.) / scale);
        let mut used = vec![];
        for _ in 0..50 {
            let rect = place_dimension(
                Rect::from_center_size(bounds.center_bottom(), vec2(112., 22.)),
                bounds,
                &used,
            );
            assert!(bounds.contains_rect(rect));
            assert!(used.iter().all(|other| !rect.intersects(*other)));
            used.push(rect.expand(3.));
        }
    }
}

// Keep constraint hit targets on the canvas. Try both sides before moving
// away from the anchor. A dense cluster must not push a badge off screen.
pub(super) fn place_relation(
    anchor: Pos2,
    size: Vec2,
    bounds: Rect,
    used: &[Rect],
) -> Option<Rect> {
    let mut fallback = None;
    for row in 0..=8 {
        let delta = (size.y + 4.) * row as f32;
        for y in [-size.y - 1. - delta, 4. + delta] {
            for x in [8., -size.x - 8.] {
                let area = Rect::from_min_size(anchor + vec2(x, y), size);
                if bounds.contains_rect(area) {
                    fallback.get_or_insert(area);
                    if !used.iter().any(|other| other.intersects(area)) {
                        return Some(area);
                    }
                }
            }
        }
    }
    fallback
}

#[test]
fn division_badges_fit_on_both_sides_of_the_canvas() {
    for scale in [1., 1.5, 2.] {
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(750., 480.) / scale);
        for x in [1., bounds.right() - 1.] {
            let mut used = vec![];
            for y in [0., 2., 4., 8., bounds.bottom() - 1., bounds.bottom() - 2.] {
                let r = place_relation(pos2(x, y), vec2(16., 17.), bounds, &used).unwrap();
                assert!(bounds.contains_rect(r));
                assert!(!used.iter().any(|v| v.intersects(r)));
                used.push(r);
            }
        }
    }
}

// Keep labels near their endpoints. Bound the number of rows tried when
// the user enables every identifier on a dense sketch.
pub(super) fn place_id(area: Rect, bounds: Rect, used: &[Rect]) -> Rect {
    let free = |r: Rect| !used.iter().any(|other| other.expand(1.).intersects(r));
    if free(area) {
        return area;
    }
    for row in 1..=8 {
        let dy = row as f32 * (area.height() + 2.);
        for y in [-dy, dy] {
            let r = area.translate(vec2(0., y));
            if bounds.contains_rect(r) && free(r) {
                return r;
            }
        }
    }
    area
}

#[test]
fn nonconsecutive_endpoints_fit_at_both_canvas_edges() {
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(320., 160.));
    for y in [0., 70., 145.] {
        let mut used = Vec::new();
        for x in [0., 260., 0., 260., 1.] {
            let rect = place_id(
                Rect::from_min_size(pos2(x, y), vec2(60., 15.)),
                bounds,
                &used,
            );
            assert!(bounds.contains_rect(rect));
            assert!(used.iter().all(|other| !rect.intersects(*other)));
            used.push(rect);
        }
    }
}
pub(super) fn dim_text(c: &sketch::Constraint) -> Option<String> {
    dim_label(c, 6, false)
}
pub(super) fn dim_label(c: &sketch::Constraint, precision: usize, stack: bool) -> Option<String> {
    use sketch::{ConstraintKind::*, DimensionTolerance::*};
    let angle = c.kind.is_angle();
    let number = |x: f64| {
        let v = if angle { x.to_degrees() } else { x };
        let txt = format!("{v:.precision$}");
        if precision == 0 {
            return txt;
        }
        txt.trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    };
    let value = number(c.kind.value()?);
    let prefix = match &c.kind {
        Diameter { .. } | LinearDiameter { .. } => "Ø",
        Radius { .. } => "R",
        // The bundled monospace font has no U+2312.
        ArcLength { .. } => "Дуга ",
        _ => "",
    };
    let unit = if angle { "°" } else { " мм" };
    let tol = match &c.tolerance {
        Some(PlusMinus { plus, minus }) if plus == minus => format!(" ±{}", number(*plus)),
        Some(PlusMinus { plus, minus }) if stack => {
            format!(" +{}\n−{}", number(*plus), number(*minus))
        }
        Some(PlusMinus { plus, minus }) => format!(" +{} / −{}", number(*plus), number(*minus)),
        Some(Limits { upper, lower }) => format!(" [{}…{}]", number(*lower), number(*upper)),
        Some(Fit { fit }) => format!(" {fit}"),
        None => String::new(),
    };
    let text = format!("{prefix}{value}{tol}{unit}");
    Some(if c.driven { format!("({text})") } else { text })
}
pub(super) fn draw_axis(p: &Painter, pts: &[Pos2], color: Color32) {
    let (Some(a), Some(b)) = (pts.first(), pts.last()) else {
        return;
    };
    let len = a.distance(*b);
    if !len.is_finite() || len < 0.01 {
        return;
    }
    let tangent = (*b - *a) / len;
    // Clip first: extremely long lines must not allocate a dash per off-screen interval.
    let r = p.clip_rect();
    let t = (r.center() - *a).dot(tangent);
    let span = r.size().length();
    let mut x = ((t - span).max(0.) / 21.).floor() * 21.;
    for _ in 0..2048 {
        if x > len.min(t + span) {
            break;
        }
        p.line_segment(
            [*a + x * tangent, *a + (x + 13.).min(len) * tangent],
            Stroke::new(1.3, color),
        );
        if x + 17. < len {
            p.circle_filled(*a + (x + 17.) * tangent, 1.3, color);
        }
        x += 21.;
    }
}
impl Trace {
    pub(super) fn kind_name(&self) -> &'static str {
        if self.infinite {
            "бесконечная"
        } else if self.axis {
            "осевая"
        } else if self.guide {
            "вспомогательная"
        } else {
            "основная"
        }
    }
}
impl Studio2 {
    pub(super) fn wire_labels(&mut self, ui: &mut Ui, paint: &Painter, z: f32, o: Pos2) {
        let Some(s) = self.session.as_ref() else {
            return;
        };
        let state = s.model.state();
        let Some(ss) = s.active_sketch.and_then(|id| state.sketch(id)) else {
            return;
        };
        let mut captions = Vec::new();
        for c in &ss.sketch.wire_constraints {
            let Some(v) = c.kind.value() else { continue };
            let mut center = Vec2::ZERO;
            let mut count = 0;
            for p in c.kind.points() {
                if let Some((id, _)) = self
                    .scene
                    .wire_points
                    .iter()
                    .find(|(_, q)| q.0 == p.wire && q.1 == p.index)
                    && let Some(&xyz) = self.scene.xyz.get(id)
                {
                    let [x, y] = placement::project(xyz);
                    center += vec2(x as f32, -(y as f32));
                    count += 1;
                }
            }
            if count == 0 {
                continue;
            }
            let anchor = o + center * (z / count as f32);
            if !paint.clip_rect().contains(anchor) {
                continue;
            }
            let (value, unit) = if c.kind.is_angle() {
                (v.to_degrees(), "°")
            } else {
                (v, " мм")
            };
            let n = c.param.as_ref().or(c.driven_param.as_ref());
            let prefix = n.map(|s| format!("{s} = ")).unwrap_or_default();
            let mut text = format!("{prefix}{value:.*}{unit}", self.dim_precision as usize);
            if c.driven {
                text = format!("({text})");
            }
            let col = if c.driven {
                MUTED
            } else if self.picks.contains(&c.id) {
                BLUE
            } else {
                Color32::from_rgb(99, 55, 142)
            };
            let galley = paint.layout_no_wrap(text, FontId::monospace(12.), col);
            let size = galley.size() + vec2(12., 7.);
            let r = place_dimension(
                Rect::from_center_size(anchor - vec2(0., 24.), size),
                paint.clip_rect(),
                &self.palette.labels,
            );
            self.palette.labels.push(r.expand(3.));
            let response = ui
                .interact(
                    r,
                    ui.id().with(("sk_dim", &c.id)),
                    if self.filters[2] {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                )
                .on_hover_text(if c.driven {
                    "Справочный размер 3D"
                } else {
                    "Двойной щелчок для изменения размера 3D"
                });
            if response.double_clicked()
                && !c.driven
                && let Some(n) = n
                && let Some(p) = self.scene.params.iter().find(|p| &p.0 == n)
            {
                self.editing = Some((n.clone(), p.1.clone()));
                self.report.clear();
            } else if response.clicked() {
                if let Some(i) = self.picks.iter().position(|k| k == &c.id) {
                    self.picks.remove(i);
                } else {
                    self.picks.push(c.id.clone());
                }
            }
            paint.line_segment([anchor, r.center()], (1., col));
            captions.push((r, galley, col));
        }
        // Other leaders can cross a previously placed dimension.
        for (r, galley, col) in captions {
            paint.rect_filled(r, 3., Color32::WHITE);
            paint.galley(r.center() - galley.size() * 0.5, galley, col);
        }
    }
    pub(super) fn candidates(&self, pt: Pt, tol: f64) -> Vec<String> {
        let mut hits = Vec::new();
        if self.filters[0] && !self.scene.view.hide_points {
            for (id, q, _) in &self.scene.points {
                let d = dist(*q, pt);
                if d < tol && !self.scene.hidden.contains(id) {
                    hits.push((0, d, id.clone()));
                }
            }
        }
        if self.filters[1] {
            for c in &self.scene.lines {
                let d = c.distance(pt);
                if d < tol {
                    hits.push((1, d, c.id.clone()));
                }
            }
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        hits.into_iter().map(|(_, _, id)| id).collect()
    }
    pub(super) fn marquee(&mut self, from: Pt, to: Pt, add: bool, subtract: bool) {
        let inside = |[x, y]: Pt| {
            x >= from[0].min(to[0])
                && x <= from[0].max(to[0])
                && y >= from[1].min(to[1])
                && y <= from[1].max(to[1])
        };
        let cross = |w: &[Pt]| {
            let mut min = 0f64;
            let mut max = 1f64;
            for k in 0..2 {
                let dv = w[1][k] - w[0][k];
                if dv.abs() < 1e-14 {
                    if w[0][k] < from[k].min(to[k]) || w[0][k] > from[k].max(to[k]) {
                        return false;
                    }
                    continue;
                }
                let u = (from[k] - w[0][k]) / dv;
                let v = (to[k] - w[0][k]) / dv;
                min = min.max(u.min(v));
                max = max.min(u.max(v));
            }
            min <= max
        };
        if !add && !subtract {
            self.picks.clear()
        }
        let mut pick = |id: &String| {
            if subtract {
                self.picks.retain(|p| p != id)
            } else if !self.picks.contains(id) {
                self.picks.push(id.clone())
            }
        };
        if self.filters[0] && !self.scene.view.hide_points {
            for (id, q, _) in &self.scene.points {
                if inside(*q) && !self.scene.hidden.contains(id) {
                    pick(id)
                }
            }
        }
        if self.filters[1] {
            for l in &self.scene.lines {
                if if to[0] >= from[0] {
                    !l.infinite && l.path.iter().copied().all(inside)
                } else if l.infinite && l.path.len() == 2 {
                    let [a, b] = [l.path[0], l.path[1]];
                    let values = [from, to, [from[0], to[1]], [to[0], from[1]]]
                        .map(|p| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]));
                    values.iter().any(|&v| v <= 0.) && values.iter().any(|&v| v >= 0.)
                } else {
                    l.path.windows(2).any(cross)
                } {
                    pick(&l.id)
                }
            }
        }
    }
}

impl Studio2 {
    pub(super) fn selected_arc(&self) -> bool {
        let [id] = self.picks.as_slice() else {
            return false;
        };
        self.session
            .as_ref()
            .and_then(|s| s.doc.sketch(s.active_sketch?).ok())
            .is_some_and(|sk| {
                sk.curves
                    .iter()
                    .any(|c| &c.id == id && matches!(c.kind, sketch::CurveKind::Arc { .. }))
            })
    }
    pub(super) fn dimension_preview(&mut self, paint: &Painter, p: Pt, z: f32, o: Pos2) {
        let Ok(mut v) = self.args() else { return };
        let sector = self.axis_angle_sector(p);
        self.entry.axis_label_at = sector.map(|_| p);
        let key = (&v, sector);
        if !self
            .feedback
            .dimension_preview
            .as_ref()
            .is_some_and(|(args, previous, _)| (args, *previous) == key)
        {
            let Some(s) = self.session.as_ref() else {
                return;
            };
            let mut next = Box::new(s.scratch());
            let args = v.clone();
            if sector.is_some() {
                v["text_at"] = json!(p);
            }
            let trial = execute(&mut next, "dimension", &v).ok().map(|_| next);
            self.feedback.dimension_preview = Some((args, sector, trial));
        }
        let Some((_, _, Some(s))) = &self.feedback.dimension_preview else {
            return;
        };
        let state = s.model.state();
        let Some(ss) = s.active_sketch.and_then(|id| state.sketch(id)) else {
            return;
        };
        let sk = &ss.sketch;
        let Some(c) = sk
            .constraints
            .iter()
            .rev()
            .find(|c| !self.scene.dimension_ids.contains(&c.id) && c.kind.value().is_some())
        else {
            return;
        };
        let Some(f) = sketch::dim_frame_at(sk, &c.kind, c.text) else {
            return;
        };
        let Some(text) = dim_label(c, self.dim_precision, self.dim_stack) else {
            return;
        };
        self.entry.dimension_value = c.kind.value().map(|value| {
            if c.kind.is_angle() { (value.to_degrees(), true) } else { (value, false) }
        });
        let px = 1. / z as f64;
        let size = paint
            .layout_no_wrap(text.clone(), FontId::monospace(12.), TEAL)
            .size()
            + vec2(12., 7.);
        let at = cad_values::Vec2::new(p[0], p[1]);
        let half = cad_values::Vec2::new(px * size.x as f64 / 2., px * size.y as f64 / 2.);
        let layout = sketch::dim_layout(&f, Some(sketch::encode_text(&f, at)), px, half);
        let screen = |q: cad_values::Vec2| o + vec2(q.x as f32, -q.y as f32) * z;
        let col = if solve_error(&ss.report).is_some() {
            Color32::DARK_RED
        } else {
            TEAL
        };
        for path in layout.lines {
            if path.len() > 1 {
                paint.add(Shape::line(
                    path.into_iter().map(screen).collect(),
                    Stroke::new(1.1, col),
                ));
            }
        }
        for (pt, dir) in layout.arrows {
            let tip = screen(pt);
            self.entry.dimension_tips.push(tip);
            let d = vec2(dir.x as f32, -dir.y as f32);
            let n = vec2(-d.y, d.x);
            paint.add(Shape::convex_polygon(
                vec![tip, tip - d * 9. + n * 2.6, tip - d * 9. - n * 2.6],
                col,
                Stroke::NONE,
            ));
        }
        paint.rect_filled(
            Rect::from_center_size(screen(layout.text), size),
            3.,
            Color32::WHITE,
        );
        paint.text(
            screen(layout.text),
            Align2::CENTER_CENTER,
            text,
            FontId::monospace(12.),
            col,
        );
    }
}

pub(super) fn auxiliary(p: &Painter, pts: &[Pos2], axis: bool, infinite: bool, col: Color32) {
    let stroke = Stroke::new(1.4, col);
    if infinite && pts.len() == 2 {
        let d = pts[1] - pts[0];
        if d.length_sq() < 1e-14 {
            return;
        }
        let d = d.normalized();
        let mid = p.clip_rect().center();
        let foot = pts[0] + d * (mid - pts[0]).dot(d);
        let span = p.clip_rect().size().length();
        if foot.distance(mid) <= span {
            p.extend(Shape::dashed_line(
                &[foot - d * span, foot + d * span],
                stroke,
                7.,
                4.,
            ));
        }
    } else if axis {
        draw_axis(p, pts, col);
    } else {
        // Carry the dash phase across tessellation vertices, even through
        // off-screen segments. Otherwise a finely sampled circle looks solid.
        let mut phase = 0_f32;
        let mid = p.clip_rect().center();
        let span = p.clip_rect().size().length();
        for pair in pts.windows(2) {
            let d = pair[1] - pair[0];
            let length = d.length();
            if !length.is_finite() || length < 1e-6 {
                continue;
            }
            let t = d / length;
            let u = (mid - pair[0]).dot(t);
            let start = (u - span).max(0.);
            let end = (u + span).min(length);
            let mut x = -(phase + start).rem_euclid(11.);
            phase = (phase + length).rem_euclid(11.);
            let base = pair[0] + start * t;
            for _ in 0..2048 {
                if x >= end - start {
                    break;
                }
                let a = x.max(0.);
                let b = (x + 7.).min(end - start);
                if b > a {
                    p.line_segment([base + t * a, base + t * b], stroke);
                }
                x += 11.;
            }
        }
    }
}

/// A radial callout stays on its own side of the circle. Retain the solver's
/// layout for internal labels and extensions past the end of a trimmed arc.
pub(super) fn radial_leader(
    p: &Painter,
    f: &sketch::DimFrame,
    origin: Pos2,
    z: f32,
    rect: Rect,
    col: Color32,
) -> bool {
    let sketch::DimFrame::Radial {
        center,
        radius,
        arc,
        ..
    } = *f
    else {
        return false;
    };
    let c = origin + vec2(center.x as f32, -center.y as f32) * z;
    let radius = radius as f32 * z;
    let dir = (rect.center().x - c.x).signum();
    let elbow = pos2(
        rect.center().x - dir * (rect.width() * 0.5 + 10.),
        rect.bottom() + 1.,
    );
    let delta = elbow - c;
    if radius <= 0. || delta.length() < radius + 14. || delta.x * dir < 0. {
        return false;
    }
    if let Some((start, sweep)) = arc {
        let angle = (-delta.y as f64).atan2(delta.x as f64);
        if (angle - start).rem_euclid(std::f64::consts::TAU) > sweep {
            return false;
        }
    }
    let v = delta.normalized();
    let n = vec2(-v.y, v.x);
    let at = c + v * radius;
    let end = elbow + vec2(dir * (rect.width() + 20.), 0.);
    p.add(Shape::line(vec![at, elbow, end], Stroke::new(1.25, col)));
    p.add(Shape::convex_polygon(
        vec![at, at + v * 12. + n * 3., at + v * 12. - n * 3.],
        col,
        Stroke::NONE,
    ));
    true
}
