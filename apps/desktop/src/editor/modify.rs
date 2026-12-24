//! Shared screen-space dimensions for solid modifications.
use super::*;
use crate::view::Projection;
pub(super) type Point = [f64; 3];
pub(super) fn screen(q: Point, proj: Projection, r: Rect) -> Pos2 {
    let [x, y, _] = proj.point(q.map(|v| v as f32));
    r.min + vec2(x, y)
}
pub(super) fn add(p: Point, d: Point, k: f64) -> Point {
    std::array::from_fn(|i| p[i] + d[i] * k)
}
pub(super) fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(super) fn unit(v: Point) -> Option<Point> {
    let n = dot(v, v).sqrt();
    (n > 1e-10).then(|| v.map(|x| x / n))
}
pub(super) fn cross(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - b[(i + 1) % 3] * a[(i + 2) % 3])
}
pub(super) fn segment(q: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    q.distance(a + d * ((q - a).dot(d) / d.length_sq().max(1e-8)).clamp(0., 1.))
}
#[derive(Clone, Default)]
pub(super) struct Handle {
    drag: Option<(Pos2, Vec2, f64)>,
}
impl Handle {
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    // A linear dimension is measured along its projected 3D direction. When
    // viewed straight down that axis, use a vertical screen-space pull.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        res: &Response,
        center: Pos2,
        axis: Vec2,
        value: &mut f64,
        unit: &str,
        range: std::ops::RangeInclusive<f64>,
    ) -> bool {
        let r = res.rect;
        let p = ui.painter_at(r);
        let angular = unit == "°";
        let mut dir = if axis.length() < 0.02 {
            vec2(0., -1.)
        } else {
            axis
        };
        let (base, tip) = if angular {
            let at = |deg: f64| {
                let a = deg.to_radians() as f32;
                center + vec2(a.cos(), -a.sin()) * 62.
            };
            p.circle_stroke(
                center,
                62.,
                Stroke::new(1.7, Color32::from_rgb(125, 179, 248)),
            );
            p.line_segment([center, at(0.)], Stroke::new(1., ui.colors().muted));
            p.line_segment([center, at(*value)], Stroke::new(1.5, BLUE));
            let arc = (0..=14)
                .map(|i| at(*value - 40. + i as f64 * 2.))
                .collect::<Vec<_>>();
            p.add(Shape::line(arc, Stroke::new(3., BLUE)));
            (at(*value - 13.), at(*value))
        } else {
            let d = dir.normalized();
            if !r.shrink(10.).contains(center + d * 65.) && r.shrink(10.).contains(center - d * 65.)
            {
                (center - d * 12., center - d * 65.)
            } else {
                (center + d * 12., center + d * 65.)
            }
        };
        let hover = res.hover_pos().is_some_and(|q| segment(q, base, tip) < 12.);
        let active = hover || self.dragging();
        let color = if active {
            Color32::from_rgb(0, 161, 235)
        } else {
            ui.colors().accent
        };
        p.circle(center, 4., BLUE, Stroke::new(1.6, Color32::WHITE));
        let v = (tip - base).normalized();
        let side = vec2(-v.y, v.x);
        let neck = tip - v * 17.;
        let pts = vec![
            base - side * 4.,
            neck - side * 4.,
            neck - side * 10.,
            tip,
            neck + side * 10.,
            neck + side * 4.,
            base + side * 4.,
        ];
        // Paint shaft and head separately so that both polygons stay convex.
        p.line_segment([base, neck + v * 3.], Stroke::new(10., Color32::WHITE));
        p.add(Shape::convex_polygon(
            pts[2..5].to_vec(),
            color,
            Stroke::new(2., Color32::WHITE),
        ));
        p.line_segment([base, neck + v * 3.], Stroke::new(6., color));
        if active {
            ui.ctx().set_cursor_icon(if self.dragging() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            });
        }
        if hover
            && ui.input(|s| s.pointer.primary_pressed())
            && let Some(q) = res.hover_pos()
        {
            if angular {
                dir = q - center;
            }
            self.drag = Some((q, dir, *value));
        }
        let old = *value;
        if let Some((start, d, n)) = self.drag {
            if let Some(q) = ui.input(|s| s.pointer.interact_pos())
                && q.distance(start) > 0.1
            {
                let delta = if angular {
                    let t = q - center;
                    let a = (d.y * t.x - d.x * t.y).atan2(d.dot(t)).to_degrees() as f64;
                    a + 360. * ((*value - n - a) / 360.).round()
                } else {
                    ((q - start).dot(d) / d.length_sq().max(1e-9)) as f64
                };
                let step = if ui.input(|s| s.modifiers.shift) {
                    0.01
                } else if angular {
                    1.
                } else {
                    0.1
                };
                *value = (((n + delta) / step).round() * step).clamp(*range.start(), *range.end());
            }
            if !ui.input(|s| s.pointer.primary_down()) {
                self.drag = None;
            }
        }
        let right = tip.x + 164. < r.right() && (tip.x >= center.x - 5. || tip.x - 164. < r.left());
        let x = if right { tip.x + 21. } else { tip.x - 157. };
        let rect = Rect::from_min_size(
            pos2(
                x.clamp(r.left() + 4., (r.right() - 140.).max(r.left() + 4.)),
                (tip.y - 17.).clamp(r.top() + 48., (r.bottom() - 84.).max(r.top() + 48.)),
            ),
            vec2(136., 34.),
        );
        p.extend(Shape::dashed_line(
            &[
                tip,
                if right {
                    rect.left_center()
                } else {
                    rect.right_center()
                },
            ],
            Stroke::new(1., BLUE),
            4.,
            3.,
        ));
        ui.push_id("modify-dimension", |ui| {
            settings::measure(
                ui,
                rect,
                value,
                true,
                unit,
                if unit.is_empty() { 0.1 } else { 1. },
                range,
            )
        });
        if old != *value {
            ui.ctx().request_repaint();
        }
        active
            || ui.input(|s| {
                s.pointer
                    .interact_pos()
                    .is_some_and(|q| rect.expand(2.).contains(q))
            })
    }
}

pub(super) fn edge_at(
    mesh: &Mesh,
    face: u32,
    pos: Pos2,
    r: Rect,
    proj: Projection,
) -> Option<usize> {
    let mut best = None;
    let mut distance = 8.;
    for (id, pts) in mesh.edges.iter().enumerate() {
        if !mesh
            .edge_faces
            .get(id)
            .is_some_and(|faces| faces.contains(&face))
            || detail::EdgeKey::from(mesh, id).is_err()
        {
            continue;
        }
        for pair in pts.windows(2) {
            let [a, b] = [pair[0], pair[1]].map(|q| screen([q.x, q.y, q.z], proj, r));
            let v = b - a;
            let d =
                pos.distance(a + v * ((pos - a).dot(v) / v.length_sq().max(1e-10)).clamp(0., 1.));
            if d < distance {
                distance = d;
                best = Some(id);
            }
        }
    }
    best
}
