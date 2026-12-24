//! Transient drawing dimensions in screen space. A handle edits the same
//! expression as the keyboard. Its drag is relative to the original press.
use super::*;
use solidcraft_engine::kernel::planar;
mod edits;
mod movement;
pub(super) use movement::MoveGizmo;

#[derive(Clone, Copy)]
pub(super) struct Handle {
    pub embedded: bool,
    pub at: Pos2,
    pub other: Option<Pos2>,
    pub axis: Vec2,
    pub step: f64,
    pub initial: f64,
}

pub(super) struct Drag {
    handle: Handle,
    start: Pos2,
    key: &'static str,
    spin: Option<movement::Spin>,
    moved: bool,
}

fn angle_key(key: &str) -> bool {
    matches!(key, "bearing" | "angle" | "guide_angle" | "turn" | "sweep")
}

impl Studio2 {
    pub(in crate::editor::atelier) fn handle_size_input(&mut self, res: &Response) -> bool {
        let fields = self.fields();
        if fields.is_empty() {
            self.entry.drag = None;
            return false;
        }
        let (press, pointer, down, freeze) = res.ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                i.modifiers.shift,
            )
        });
        let Some(mouse) = pointer else {
            if !down {
                self.entry.drag = None;
            }
            return false;
        };
        if self.entry.drag.is_none()
            && (res.hovered() || res.is_pointer_button_down_on())
            && let Some((i, handle)) = self.entry.handles.iter().enumerate().find_map(|(i, h)| {
                if let Some(g) = self.entry.gizmo {
                    return g.hit(mouse, i).then_some((i, *h));
                }
                if h.at.distance(mouse)
                    <= if self.is_profile_edit() && !h.embedded
                        || self.tool == "pattern.rectangular" && i < 2
                    {
                        15.
                    } else {
                        8.
                    }
                {
                    Some((i, *h))
                } else if let Some(at) = h
                    .other
                    .filter(|p| p.distance(mouse) <= if self.symmetric_offset() { 15. } else { 8. })
                {
                    Some((
                        i,
                        Handle {
                            at,
                            axis: -h.axis,
                            ..*h
                        },
                    ))
                } else {
                    None
                }
            })
            && let Some(&key) = fields.get(i)
        {
            res.ctx.set_cursor_icon(CursorIcon::Grab);
            if press {
                self.entry.active = i;
                self.entry.caret = None;
                self.entry.drag = Some(Drag {
                    handle,
                    start: mouse,
                    key,
                    spin: self
                        .entry
                        .gizmo
                        .filter(|_| key == "turn")
                        .map(|g| g.spin(mouse)),
                    moved: false,
                });
                self.last_edge = None;
                res.ctx.memory_mut(|m| m.stop_text_input());
            }
            return true;
        }
        if let Some(drag) = &mut self.entry.drag {
            res.ctx.set_cursor_icon(CursorIcon::Grabbing);
            let d = mouse - drag.start;
            let key = drag.key;
            let h = drag.handle;
            drag.moved |= d.length() > 1.;
            if drag.moved && fields.contains(&key) {
                let value = h.initial
                    + if let Some(spin) = &mut drag.spin {
                        spin.turn(mouse)
                    } else {
                        d.dot(h.axis) as f64 * h.step
                    };
                let value = match key {
                    "sides" => value.round().clamp(3., 500.),
                    "count" if self.tool == "pattern.rectangular" => value.round().clamp(1., 500.),
                    "count" => value.round().clamp(2., 500.),
                    "count2" => value.round().clamp(1., 500.),
                    "rho" => value.clamp(0.001, 0.999),
                    "level" | "face_x" | "face_y" | "face_z" | "range0" | "range1" => value,
                    "sweep" => value.clamp(0.01, 359.99),
                    "x" | "y" | "z" | "cx" | "cy" | "dx" | "dy" | "along" | "spacing"
                    | "spacing2" => value,
                    "distance" if self.tool == "offset" => value,
                    "turn" if self.tool == "chamfer.distance_angle" => value.clamp(0.1, 179.9),
                    k if angle_key(k) => value,
                    _ => value.max(0.001),
                };
                self.set_expression(
                    key,
                    format!("{value:.3}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .into(),
                );
            }
            if !down {
                self.entry.drag = None;
            }
            return true;
        }
        freeze && self.entry.raw.is_some() && !press && !res.clicked()
    }

    fn picked_anchor(&self) -> Option<Pt> {
        let id = self.picks.first()?;
        self.scene
            .points
            .iter()
            .find(|pt| &pt.0 == id)
            .map(|p| p.1)
            .or_else(|| {
                self.scene
                    .lines
                    .iter()
                    .find(|l| &l.id == id)
                    .and_then(|l| l.path.get(l.path.len() / 2).copied())
            })
    }

    pub(in crate::editor::atelier) fn initial_size(&self, key: &str) -> f64 {
        if let Ok(Some(v)) = self.number(key) {
            return if angle_key(key)
                || key == "size"
                    && (matches!(self.kind.as_str(), "angle" | "sweep")
                        || self.entry.dimension_value.is_some_and(|(_, a)| a))
            {
                v.to_degrees()
            } else {
                v
            };
        }
        self.readout(key)
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('°')
            .replace(',', ".")
            .parse::<f64>()
            .unwrap_or_default()
    }

    fn pattern_guide(
        &self,
        paint: &Painter,
        bounds: Rect,
        o: Pos2,
        z: f32,
        i: usize,
        initial: f64,
    ) -> (Pos2, Handle) {
        let screen = |p: Pt| o + vec2(p[0] as f32, -p[1] as f32) * z;
        if self.tool == "pattern.circular" {
            let at = screen(self.at) + vec2(0., -38.);
            return (
                at,
                Handle {
                    embedded: true,
                    at,
                    axis: Vec2::X,
                    initial,
                    step: 0.1,
                    other: None,
                },
            );
        }
        let mut r = Rect::NOTHING;
        for l in &self.scene.lines {
            if self.picks.contains(&l.id) {
                for p in &l.path {
                    r.extend_with(screen(*p));
                }
            }
        }
        for (id, p, ..) in &self.scene.points {
            if self.picks.contains(id) {
                r.extend_with(screen(*p));
            }
        }
        let pivot = if r.is_positive() || r.is_finite() {
            r.center()
        } else {
            o
        };
        let row = i % 2;
        let [x, y] = self.pattern_dir(row);
        let axis = vec2(x as f32, -y as f32);
        let length = self.initial_size(["spacing", "spacing2"][row]);
        let count = self.initial_size(["count", "count2"][row]);
        let factor = if self.pattern.extent {
            1.
        } else {
            (count - 1.).max(1.)
        };
        let sign = if length < 0. { -1. } else { 1. };
        let dir = axis * sign;
        let normal = vec2(-axis.y, axis.x);
        let divisor = if self.pattern.symmetric[row] && count > 1. {
            factor * (count / 2.).floor() / (count - 1.)
        } else {
            factor
        };
        let length_px = (length.abs() * divisor) as f32 * z;
        let safe = Rect::from_min_max(bounds.min + vec2(24., 53.), bounds.max - vec2(24., 80.));
        let start = if safe.is_positive() {
            safe.clamp(pivot)
        } else {
            pivot
        };
        let mut reach = length_px.max(42.);
        // Clip along the actual direction so that diagonal arrows never tilt.
        if safe.is_positive() {
            for j in 0..2 {
                if dir[j].abs() > 1e-5 {
                    let edge = if dir[j] > 0. {
                        safe.max[j]
                    } else {
                        safe.min[j]
                    };
                    reach = reach.min((edge - start[j]) / dir[j]);
                }
            }
        }
        let at = start + dir * if reach < 32. { -38. } else { reach };
        let label = if dir.x.abs() > 0.7 {
            at + dir * 120. + vec2(0., if i < 2 { -21. } else { 21. })
        } else {
            at + dir * 56. + vec2(if i < 2 { -67. } else { 67. }, 0.)
        };
        if i >= 2 {
            return (
                label,
                Handle {
                    embedded: true,
                    at: label,
                    other: None,
                    axis: Vec2::X,
                    initial,
                    step: 0.1,
                },
            );
        }
        let color = if self.entry.active % 2 == row {
            paint.colors().accent
        } else {
            Color32::from_rgb(50, 93, 155)
        };
        paint.line_segment([start, at], Stroke::new(1.7, color));
        paint.circle_stroke(start, 4., Stroke::new(1.5, color));
        paint.line_segment([at - dir * 19., at], Stroke::new(10., Color32::WHITE));
        paint.line_segment([at - dir * 18., at], Stroke::new(6., color));
        paint.add(Shape::convex_polygon(
            vec![
                at + dir * 10.,
                at - dir * 7. + normal * 10.,
                at - dir * 7. - normal * 10.,
            ],
            color,
            Stroke::new(1.6, Color32::WHITE),
        ));
        (
            label,
            Handle {
                embedded: false,
                at,
                axis,
                other: None,
                initial,
                step: 1. / (z as f64 * divisor).max(0.00001),
            },
        )
    }

    pub(super) fn draw_guide(
        &self,
        paint: &Painter,
        bounds: Rect,
        o: Pos2,
        z: f32,
        key: &str,
        i: usize,
        col: Color32,
    ) -> (Pos2, Handle) {
        let screen = |p: Pt| o + vec2(p[0] as f32, -p[1] as f32) * z;
        let raw = self.entry.raw.unwrap_or([0.; 2]);
        let q = self.sized_point(raw).unwrap_or(raw);
        let cursor = screen(q);
        let start = screen(
            self.xy
                .first()
                .copied()
                .or_else(|| self.picked_anchor())
                .unwrap_or(q),
        );
        let b = screen(self.xy.get(1).copied().unwrap_or(q));
        let k = self.tool.as_str();
        let initial = self.initial_size(key);
        if self.is_profile_edit()
            && let Some(guide) = self.profile_guide(paint, screen, z, key, i, initial)
        {
            return guide;
        }
        if k == "pattern.rectangular" || k == "pattern.circular" && key == "count" {
            return self.pattern_guide(paint, bounds, o, z, i, initial);
        }
        let units = 1. / z.max(0.00001) as f64;
        let mut step = units;
        let mut anchor = start;
        let mut end = cursor;
        let mut offset = 44.;
        let mut numeric = false;
        let mut pivot = start;
        let mut direction = 0.;
        let mut radial = false;
        let mut theta = initial.to_radians() as f32;
        let delta = cursor - start;
        let mirror = matches!(
            k,
            "line.midpoint" | "slot.center_point" | "rectangle.edge_center"
        );
        let circle = || planar::three_point_circle(self.xy[0], self.xy[1], q).map(|t| screen(t.0));
        match key {
            "segment" | "chord" | "bearing" => {
                anchor = screen(self.segment_start());
                pivot = anchor;
            }
            "length" if mirror => anchor = start - delta,
            "length" => (),
            "height" | "width" if self.xy.len() == 1 && k.starts_with("rectangle.") => {
                let other = if k == "rectangle.center" {
                    start - delta
                } else {
                    start
                };
                if key == "width" {
                    anchor = pos2(other.x, cursor.y);
                    offset = -44. * delta.x.signum() * delta.y.signum();
                } else {
                    anchor = pos2(cursor.x, other.y);
                    offset = 78. * delta.y.signum() * delta.x.signum();
                }
            }
            "width" if self.xy.len() >= 2 || key == "minor_radius" => {
                if k.starts_with("slot.arc_") && self.xy.len() >= 3 {
                    let center = if k == "slot.arc_center" {
                        start
                    } else {
                        planar::three_point_circle(self.xy[0], self.xy[1], self.xy[2])
                            .map_or(start, |t| screen(t.0))
                    };
                    let v = unit(cursor - center);
                    let axis = center + v * start_or_radius(k, center, start, b);
                    anchor = axis - v * (initial as f32 * z / 2.);
                    end = axis + v * (initial as f32 * z / 2.);
                } else {
                    let v = unit(b - start).rot90();
                    let n = v * (if delta.dot(v) < 0. { -1. } else { 1. }) * initial as f32 * z;
                    let axis = if k == "ellipse" { start } else { b };
                    if k.starts_with("slot.") {
                        anchor = axis - n * 0.5;
                        end = axis + n * 0.5;
                    } else {
                        anchor = axis;
                        end = axis + n;
                    }
                }
            }
            "diameter" | "radius" | "major_radius" if !self.xy.is_empty() => {
                if self.xy.len() == 2
                    && matches!(
                        k,
                        "arc.three_point" | "slot.arc_three_point" | "circle.three_point"
                    )
                {
                    anchor = circle().unwrap_or(start);
                } else if k == "circle.two_point" {
                    anchor = start.lerp(cursor, 0.5);
                }
                if key == "diameter" {
                    anchor = anchor - (cursor - anchor);
                }
                radial = true;
            }
            "sweep" if self.xy.len() == 2 => {
                if matches!(k, "arc.three_point" | "slot.arc_three_point") {
                    pivot = circle().unwrap_or(start);
                    direction = (start - pivot).angle();
                    let mid = (cursor - pivot).angle();
                    if (mid - direction).rem_euclid(std::f32::consts::TAU) < theta {
                        theta = -theta;
                    }
                } else {
                    direction = (b - pivot).angle();
                }
            }
            "x" | "y" if !spatial(k) => {
                anchor = if key == "x" {
                    pos2(o.x, cursor.y)
                } else {
                    pos2(cursor.x, o.y)
                };
                step *= if key == "x" {
                    (cursor.x - o.x).signum() as f64
                } else {
                    (o.y - cursor.y).signum() as f64
                };
            }
            "angle" => (),
            "guide_angle" | "turn" => {
                pivot = if k == "pattern.circular" {
                    screen([
                        self.number("cx").ok().flatten().unwrap_or(self.at[0]),
                        self.number("cy").ok().flatten().unwrap_or(self.at[1]),
                    ])
                } else {
                    start
                };
                end = pivot + vec2(65., 0.);
            }
            _ => {
                numeric = true;
                step = match key {
                    "rho" => 0.005,
                    "count" | "count2" | "sides" => 0.1,
                    "factor" => 0.02,
                    _ => units,
                };
            }
        }
        let pen = Stroke::new(1.05, col);
        let mut handle = Handle {
            embedded: numeric,
            at: cursor,
            other: None,
            axis: Vec2::X,
            initial,
            step,
        };
        if numeric {
            let at = if needed(k) == 0 { start } else { cursor };
            let target = at + vec2(104., (i as f32 - 0.5) * 43.);
            handle.at = target - vec2(65., 0.);
            if key == "size"
                && let [a, b] = self.entry.dimension_tips.as_slice()
                && a.distance(*b) > 16.
                && self.entry.dimension_value.is_some_and(|(_, angle)| !angle)
            {
                handle.embedded = false;
                handle.at = *b;
                handle.other = Some(*a);
                handle.axis = unit(*b - *a);
            }
            return (target, handle);
        }
        if angle_key(key) {
            let radius = (end.distance(pivot) + 26.)
                .clamp(56., bounds.width().min(bounds.height()).max(56.));
            let sweep = theta.clamp(-std::f32::consts::TAU, std::f32::consts::TAU);
            let pt = |t: f32| pivot + Vec2::angled(direction - t * sweep) * radius;
            let a = pt(0.);
            let b = pt(1.);
            paint.line_segment([pivot, a], pen);
            paint.line_segment([pivot, b], pen);
            let steps = ((sweep.abs() * radius / 5.) as usize).clamp(4, 180);
            paint.add(Shape::line(
                (0..=steps).map(|i| pt(i as f32 / steps as f32)).collect(),
                pen,
            ));
            arrow(paint, a, a - pt(0.03), col);
            arrow(paint, b, b - pt(0.97), col);
            handle.at = b;
            handle.axis = unit(b - pivot).rot90();
            handle.step = 1f64.to_degrees() / radius as f64;
            return (pt(0.5) + unit(pt(0.5) - pivot) * 25., handle);
        }
        let axis = unit(end - anchor);
        let normal = axis.rot90();
        if radial {
            offset = 26.;
        }
        let mut shift = normal * offset;
        let mid = anchor.lerp(end, 0.5);
        if !bounds.shrink(24.).contains(mid + shift) && bounds.shrink(24.).contains(mid - shift) {
            shift = -shift;
        }
        let a = anchor + shift;
        let b = end + shift;
        paint.line_segment([anchor, a + unit(shift) * 5.], pen);
        paint.line_segment([end, b + unit(shift) * 5.], pen);
        let short = anchor.distance(end) < 24.;
        if short {
            paint.line_segment([a - axis * 14., b + axis * 14.], pen);
        } else {
            paint.line_segment([a, b], pen);
        }
        let dir = if short { -axis } else { axis };
        arrow(paint, a, -dir, col);
        arrow(paint, b, dir, col);
        handle.at = b;
        handle.other = Some(a);
        handle.axis = axis;
        if mirror && key == "length"
            || k == "rectangle.center" && matches!(key, "width" | "height")
            || k.starts_with("slot.") && key == "width"
            || k == "circle.center" && key == "diameter"
        {
            handle.step *= 2.;
        }
        (mid + shift, handle)
    }
}

fn start_or_radius(k: &str, center: Pos2, start: Pos2, b: Pos2) -> f32 {
    center.distance(if k == "slot.arc_center" { b } else { start })
}

fn unit(v: Vec2) -> Vec2 {
    if v.length_sq() < 1e-8 {
        Vec2::X
    } else {
        v.normalized()
    }
}

pub(super) fn arrow(p: &Painter, at: Pos2, d: Vec2, col: Color32) {
    let v = unit(d);
    let base = at - v * 8.;
    let normal = v.rot90() * 3.2;
    p.add(Shape::convex_polygon(
        vec![at, base - normal, base + normal],
        col,
        Stroke::NONE,
    ));
}
