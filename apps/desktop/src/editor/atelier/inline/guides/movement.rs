//! The move triad uses screen pixels for the grips, sketch units for the
//! translations and the signed angle between successive rays for rotation.
use super::*;

const REACH: f32 = 80.;
const RADIUS: f32 = 51.;
const AXES: [Vec2; 2] = [Vec2::X, Vec2::UP];

#[derive(Clone, Copy)]
pub(in crate::editor::atelier::inline) struct MoveGizmo {
    center: Pos2,
    pivot: Pos2,
    row: Rect,
}

pub(super) struct Spin {
    center: Pos2,
    ray: Vec2,
    degrees: f64,
}

impl Spin {
    pub(super) fn turn(&mut self, mouse: Pos2) -> f64 {
        let v = mouse - self.center;
        // Don't flip the angle on a noisy sample at the pivot. Accumulate
        // small signed changes so crossing +/-180 degrees is continuous.
        if v.length() >= 5. {
            let cross = self.ray.y * v.x - self.ray.x * v.y;
            self.degrees += (cross as f64).atan2(self.ray.dot(v) as f64).to_degrees();
            self.ray = v;
        }
        self.degrees
    }
}

impl MoveGizmo {
    pub(super) fn spin(self, mouse: Pos2) -> Spin {
        Spin {
            center: self.center,
            ray: mouse - self.center,
            degrees: 0.,
        }
    }

    pub(super) fn hit(self, p: Pos2, i: usize) -> bool {
        let d = p - self.center;
        if i == 2 {
            d.x >= 4. && d.y <= -4. && (d.length() - RADIUS).abs() <= 10.
        } else {
            let u = AXES[i];
            let t = d.dot(u);
            (d - u * t.clamp(REACH - 23., REACH + 4.)).length() <= 12.
        }
    }

    pub(in crate::editor::atelier::inline) fn input(self, i: usize) -> Rect {
        let w = (self.row.width() - 8.) / 3.;
        Rect::from_min_size(
            self.row.min + vec2(i as f32 * (w + 4.), 0.),
            vec2(w, self.row.height()),
        )
    }

    pub(in crate::editor::atelier::inline) fn guide(
        self,
        i: usize,
        initial: f64,
        z: f32,
    ) -> (Pos2, Handle) {
        let (at, axis, step) = if i == 2 {
            let radius = vec2(1., -1.).normalized() * RADIUS;
            (
                self.center + radius,
                vec2(-1., -1.).normalized(),
                (1. / RADIUS as f64).to_degrees(),
            )
        } else {
            (
                self.center + AXES[i] * REACH,
                AXES[i],
                1. / z.max(0.00001) as f64,
            )
        };
        let label = self.input(i).center();
        (
            label,
            Handle {
                at,
                axis,
                step,
                initial,
                embedded: false,
                other: None,
            },
        )
    }

    fn draw(self, paint: &Painter, focus: usize, spin: Option<&Spin>) {
        let white = Color32::WHITE;
        let c = self.center;
        let ink = |i| {
            if focus == i {
                paint.colors().accent
            } else {
                Color32::from_rgb(27, 128, 178)
            }
        };
        if c.distance(self.pivot) > 2. {
            paint.line_segment([self.pivot, c], Stroke::new(1.2, paint.colors().muted));
            paint.circle_stroke(self.pivot, 5., Stroke::new(1.6, paint.colors().accent));
        }
        if let Some(spin) = spin {
            paint.circle_stroke(c, RADIUS, Stroke::new(1.8, paint.colors().muted));
            for i in 0..24 {
                let v = Vec2::angled(std::f32::consts::TAU * i as f32 / 24.);
                paint.line_segment(
                    [c + v * (RADIUS - 3.), c + v * (RADIUS + 4.)],
                    Stroke::new(1.3, paint.colors().ink),
                );
            }
            paint.line_segment(
                [c, c + spin.ray.normalized() * RADIUS],
                Stroke::new(1.6, paint.colors().accent),
            );
        }
        // The entire arc is draggable. A larger disc marks the midpoint.
        let arc = (0..=32)
            .map(|i| {
                let t = (9. + 72. * i as f32 / 32.).to_radians();
                c + vec2(t.cos(), -t.sin()) * RADIUS
            })
            .collect::<Vec<_>>();
        let mut knob = arc[16];
        if let Some(s) = spin {
            knob = c + s.ray.normalized() * RADIUS;
        }
        paint.add(Shape::line(arc.clone(), Stroke::new(7., white)));
        paint.add(Shape::line(arc, Stroke::new(3.8, ink(2))));
        for (i, u) in AXES.into_iter().enumerate() {
            let at = c + u * REACH;
            let n = vec2(-u.y, u.x);
            let col = ink(i);
            let start = at - u * 24.;
            for (width, color) in [(5., white), (2., col)] {
                paint.line_segment([c, start], Stroke::new(width, color));
            }
            paint.line_segment([start, at], Stroke::new(11., white));
            paint.line_segment([start, at], Stroke::new(7., col));
            paint.add(Shape::convex_polygon(
                vec![at + u * 10., at - u * 8. + n * 10., at - u * 8. - n * 10.],
                col,
                Stroke::new(1.6, white),
            ));
            let text = at + u * 19.;
            paint.circle_filled(text, 8., paint.colors().panel.gamma_multiply(230. / 255.));
            paint.text(
                text,
                Align2::CENTER_CENTER,
                ["X", "Y"][i],
                FontId::proportional(14.),
                paint.colors().ink,
            );
        }
        paint.circle(c, 5., white, Stroke::new(2., paint.colors().ink));
        paint.circle_filled(c, 2., paint.colors().accent);
        paint.circle(knob, 8., ink(2), Stroke::new(1.8, white));
        paint.circle_filled(knob, 3.2, white);
    }
}

impl Studio2 {
    pub(in crate::editor::atelier::inline) fn movement_gizmo(
        &self,
        paint: &Painter,
        bounds: Rect,
        panel: Option<Rect>,
        origin: Pos2,
        zoom: f32,
    ) -> Option<MoveGizmo> {
        if self.tool != "move" {
            return None;
        }
        let [x, y] = self.move_center()?;
        let pivot = origin
            + vec2(
                (x + self.initial_size("dx")) as f32,
                -(y + self.initial_size("dy")) as f32,
            ) * zoom;
        // When the pivot is obscured, keep all three grips together on
        // the nearest free side and connect them to the true pivot.
        let safe = Rect::from_min_max(bounds.min + vec2(17., 106.), bounds.max - vec2(106., 57.));
        let mut center = if safe.is_positive() {
            safe.clamp(pivot)
        } else {
            bounds.center()
        };
        if let Some(panel) = panel {
            let blocked =
                Rect::from_min_max(panel.min - vec2(106., 17.), panel.max + vec2(17., 106.));
            if blocked.contains(center) {
                center = [
                    pos2(blocked.left(), center.y),
                    pos2(blocked.right(), center.y),
                    pos2(center.x, blocked.top()),
                    pos2(center.x, blocked.bottom()),
                ]
                .into_iter()
                .filter(|p| safe.contains(*p))
                .min_by(|a, b| a.distance(pivot).total_cmp(&b.distance(pivot)))
                .unwrap_or(center);
            }
        }
        let spin = self.entry.drag.as_ref().and_then(|d| d.spin.as_ref());
        if let Some(spin) = spin {
            center = spin.center;
        }
        // Keep all three readings together, clear of the drawing and of the
        // floating window. A narrow canvas still has room for a compact row.
        let mut row = Rect::from_min_max(pos2(bounds.left(), bounds.bottom() - 35.), bounds.max);
        if let Some(panel) = panel.filter(|p| p.intersects(row)) {
            if panel.left() - row.left() > row.right() - panel.right() {
                row.max.x = panel.left();
            } else {
                row.min.x = panel.right();
            }
        } else {
            row.max.x -= 60.;
        }
        let w = row.width().clamp(60., 347.);
        row.min.x = (center.x - w * 0.5).min(row.right() - w).max(row.left());
        row.max.x = row.left() + w;
        let g = MoveGizmo { center, pivot, row };
        let hot = paint
            .ctx()
            .pointer_hover_pos()
            .and_then(|p| (0..3).find(|&i| g.hit(p, i)));
        g.draw(paint, hot.unwrap_or(self.entry.active), spin);
        Some(g)
    }
}
