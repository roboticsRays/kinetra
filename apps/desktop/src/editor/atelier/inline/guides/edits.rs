//! Manipulators live in screen coordinates. A drag projects onto the
//! direction captured at mouse-down, even if the offset crosses the source.
use super::*;

fn grip(p: &Painter, at: Pos2, axis: Vec2, active: bool) {
    let d = unit(axis);
    let n = vec2(-d.y, d.x);
    let fill = if active {
        Color32::from_rgb(0, 145, 218)
    } else {
        Color32::from_rgb(49, 102, 168)
    };
    let bar = [at - d * 17., at - d * 1.];
    p.line_segment(bar, Stroke::new(13., Color32::from_rgb(49, 92, 131)));
    p.line_segment(bar, Stroke::new(11., Color32::WHITE));
    p.line_segment(bar, Stroke::new(7., fill));
    let triangle = vec![at + d * 11., at - d * 5. + n * 11., at - d * 5. - n * 11.];
    p.add(Shape::convex_polygon(
        triangle.clone(),
        fill,
        Stroke::new(4., Color32::from_rgb(49, 92, 131)),
    ));
    p.add(Shape::convex_polygon(
        triangle,
        fill,
        Stroke::new(2., Color32::WHITE),
    ));
}

fn ends(trace: &Trace) -> Option<(Pt, Pt)> {
    Some((*trace.path.first()?, *trace.path.last()?))
}
fn mid(trace: &Trace) -> Option<Pt> {
    let j = trace.path.len() / 2;
    let a = *trace.path.get(j)?;
    if trace.path.len() % 2 == 1 {
        return Some(a);
    }
    let b = trace.path[j - 1];
    Some([(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5])
}

impl Studio2 {
    fn preview_traces(&self) -> &[Trace] {
        self.change_preview
            .as_ref()
            .and_then(|(_, delta)| delta.as_ref().ok())
            .map_or(&[], |delta| delta.added.as_slice())
    }

    fn offset_guide(
        &self,
        paint: &Painter,
        screen: impl Fn(Pt) -> Pos2,
        z: f32,
        i: usize,
        initial: f64,
    ) -> Option<(Pos2, Handle)> {
        let source = self
            .scene
            .lines
            .iter()
            .find(|line| self.picks.first() == Some(&line.id))?;
        let path = &source.path;
        if path.len() < 2 {
            return None;
        }
        let j = path.len() / 2;
        let a = screen(mid(source)?);
        let tangent = unit(screen(path[(j + 1).min(path.len() - 1)]) - screen(path[j - 1]));
        let mut axis = vec2(tangent.y, -tangent.x);
        let first = self.initial_size("distance");
        let primary = if first < 0. { -1. } else { 1. };
        if self.offset_options.flip && !self.symmetric_offset() {
            axis = -axis;
        }
        // The kernel can reverse a curve while walking a connected chain.
        // Match the normal to the preview at the middle of the picked curve.
        if !self.symmetric_offset() {
            let mut best = None;
            for line in self.preview_traces() {
                for w in line.path.windows(2) {
                    let start = screen(w[0]);
                    let v = screen(w[1]) - start;
                    let p =
                        start + v * ((a - start).dot(v) / v.length_sq().max(1e-8)).clamp(0., 1.);
                    let d = p - a;
                    let error = (d.length() - first.abs() as f32 * z).abs() + d.dot(tangent).abs();
                    if d.length() > 0.01 && best.is_none_or(|(e, _)| error < e) {
                        best = Some((error, d));
                    }
                }
            }
            if let Some((_, d)) = best
                && d.dot(axis) * primary < 0.
            {
                axis = -axis;
            }
        }
        if i == 1 {
            axis *= -primary;
        }
        let dir = if initial < 0. { -axis } else { axis };
        let reach = initial.abs() as f32 * z;
        let at = a + dir * (reach + 14.);
        let other = self.symmetric_offset().then_some(a - dir * (reach + 14.));
        for (pt, d) in std::iter::once((at, dir)).chain(other.map(|v| (v, -dir))) {
            paint.line_segment([a, pt], Stroke::new(1.35, paint.colors().accent));
            grip(paint, pt, d, self.entry.active == i);
        }
        let label = at + vec2(if tangent.x < 0. { -100. } else { 100. }, dir.y * 22.);
        Some((
            label,
            Handle {
                embedded: false,
                at,
                axis,
                other,
                initial,
                step: 1. / z as f64,
            },
        ))
    }

    fn corner_guide(
        &self,
        paint: &Painter,
        screen: impl Fn(Pt) -> Pos2,
        z: f32,
        key: &str,
        i: usize,
        initial: f64,
    ) -> Option<(Pos2, Handle)> {
        let picked = self.picks.first()?;
        let selected = self.scene.lines.iter().find(|l| &l.id == picked);
        let vertex = self
            .scene
            .points
            .iter()
            .find(|p| &p.0 == picked)
            .map(|p| p.1);
        let cut = self
            .preview_traces()
            .iter()
            .filter(|l| !self.scene.lines.iter().any(|old| old.id == l.id))
            .filter(|l| {
                if self.tool == "fillet" {
                    l.path.len() > 2
                } else {
                    l.path.len() == 2
                }
            })
            .min_by(|a, b| {
                let score = |l: &Trace| {
                    let Some((p, q)) = ends(l) else {
                        return f64::MAX;
                    };
                    if let Some(v) = vertex {
                        dist(p, v) + dist(q, v)
                    } else if let Some(line) = selected {
                        nearest(&line.path, p).min(nearest(&line.path, q))
                    } else {
                        0.
                    }
                };
                score(a).total_cmp(&score(b))
            })?;
        let (mut p, mut q) = ends(cut)?;
        let first = selected.or_else(|| {
            self.scene.lines.iter().find(|l| {
                vertex.is_some_and(|v| nearest(&l.path, v) < 1e-6)
                    && (nearest(&l.path, p) < 1e-6 || nearest(&l.path, q) < 1e-6)
            })
        })?;
        if nearest(&first.path, p) > nearest(&first.path, q) {
            std::mem::swap(&mut p, &mut q);
        }
        let (a, b) = (screen(p), screen(q));
        let m = screen(mid(cut)?);
        let (u, v) = ends(first)?;
        let mut corner = screen(vertex.unwrap_or_else(|| {
            if dist(p, u) + dist(q, u) < dist(p, v) + dist(q, v) {
                u
            } else {
                v
            }
        }));
        if vertex.is_none()
            && self.picks.len() == 2
            && first.path.len() == 2
            && let Some(line) = self
                .scene
                .lines
                .iter()
                .find(|l| l.id == self.picks[1] && l.path.len() == 2)
        {
            let start = screen(u);
            let d = screen(v) - start;
            let h = screen(line.path[0]);
            let e = screen(line.path[1]) - h;
            let cross = |v: Vec2, w: Vec2| v.x * w.y - v.y * w.x;
            if cross(d, e).abs() > 1e-6 {
                corner = start + d * (cross(h - start, e) / cross(d, e));
            }
        }
        let mut step = 1. / z as f64;
        let (at, axis) = match self.tool.as_str() {
            "fillet" | "chamfer.equal_distance" => {
                let mut d = unit(m - corner);
                if self.tool == "fillet"
                    && let Some((center, ..)) = planar::three_point_circle(p, mid(cut)?, q)
                {
                    d = unit(screen(center) - m);
                }
                // Follow the sag of the cut, not a horizontal length. A 90°
                // fillet advances (sqrt(2)-1) mm for each mm of radius.
                if m.distance(corner) > 0.01 {
                    step = initial / m.distance(corner) as f64;
                }
                (m - d * 12., d)
            }
            _ if key == "turn" => {
                let arm = b - a;
                let mut d = unit(vec2(-arm.y, arm.x));
                if d.dot(b - corner) < 0. {
                    d = -d;
                }
                step = 180. / std::f64::consts::PI / arm.length().max(40.) as f64;
                (a + unit(arm) * arm.length().max(56.), d)
            }
            _ => {
                let (end, opposite) = if i == 0 { (a, b) } else { (b, a) };
                let d = unit(end - corner);
                let mut n = vec2(-d.y, d.x);
                if n.dot(opposite - corner) > 0. {
                    n = -n;
                }
                let at = end + n * 27.;
                paint.line_segment([end, at], Stroke::new(1., paint.colors().muted));
                (at, d)
            }
        };
        if i == 0 {
            paint.extend(Shape::dashed_line(
                &[a, corner, b],
                Stroke::new(1.3, paint.colors().muted),
                4.,
                4.,
            ));
            if self.tool.starts_with("chamfer.") {
                let extension = unit(b - a) * 23.;
                paint.extend(Shape::dashed_line(
                    &[a - extension, b + extension],
                    Stroke::new(1.45, paint.colors().ink),
                    5.,
                    4.,
                ));
            }
        }
        grip(paint, at, axis, self.entry.active == i);
        let side = if at.x < corner.x { -1. } else { 1. };
        let label = at + vec2(side * 107., if i == 0 { -37. } else { 37. });
        Some((
            label,
            Handle {
                at,
                axis,
                initial,
                step,
                embedded: false,
                other: None,
            },
        ))
    }

    pub(super) fn profile_guide(
        &self,
        paint: &Painter,
        screen: impl Fn(Pt) -> Pos2,
        z: f32,
        key: &str,
        i: usize,
        initial: f64,
    ) -> Option<(Pos2, Handle)> {
        if self.tool == "offset" {
            self.offset_guide(paint, screen, z, i, initial)
        } else {
            self.corner_guide(paint, screen, z, key, i, initial)
        }
    }
}
