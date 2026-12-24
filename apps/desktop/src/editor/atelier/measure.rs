//! Read-only measurements. Picking a datum makes the second pick relative
//! to the entire axis, independently of the position clicked on that axis.
use super::*;

pub(super) enum Reading {
    Length(Pt, Pt),
    Angle { at: Pt, base: f64, sweep: f64 },
}

impl Reading {
    pub(super) fn label(&self) -> String {
        match *self {
            Self::Length(a, b) => format!("{:.3} мм", dist(a, b)),
            Self::Angle { sweep, .. } => format!("{:.2}°", sweep.abs().to_degrees()),
        }
    }

    pub(super) fn draw(&self, paint: &Painter, screen: impl Fn(Pt) -> Pos2, bounds: Rect) {
        let pen = Stroke::new(1.7, paint.colors().accent);
        let at = match *self {
            Self::Length(a, b) => {
                let ends = [screen(a), screen(b)];
                paint.line_segment(ends, pen);
                for p in ends {
                    paint.circle(p, 3., WHITE, pen);
                }
                ends[0].lerp(ends[1], 0.5) - vec2(0., 16.)
            }
            Self::Angle { at, base, sweep } => {
                let c = screen(at);
                let dir = |t: f64| Vec2::angled(-(base + sweep * t) as f32);
                for t in [0., 1.] {
                    paint.line_segment([c, c + dir(t) * 58.], pen);
                }
                paint.add(Shape::line(
                    (0..=32).map(|i| c + dir(i as f64 / 32.) * 39.).collect(),
                    pen,
                ));
                c + dir(0.5) * 79.
            }
        };
        let text = paint.layout_no_wrap(self.label(), FontId::proportional(15.), paint.colors().ink);
        let r = Rect::from_center_size(at, text.size() + vec2(12., 6.));
        let r = Rect::from_min_size(r.min.min(bounds.max - r.size()).max(bounds.min), r.size());
        paint.rect(r, 4., paint.colors().panel, Stroke::new(1., paint.colors().accent), StrokeKind::Inside);
        paint.galley(r.min + vec2(6., 3.), text, paint.colors().ink);
    }
}

impl Studio2 {
    pub(super) fn measurement_at(&self) -> Option<Reading> {
        use std::f64::consts::{FRAC_PI_2, PI};
        let first = *self.measurement.first()?;
        let last = self.measurement.get(1).copied().unwrap_or(self.at);
        let [a, b] = self.measure_refs.each_ref().map(|id| id.as_deref());
        let (axis, other, pt) = match (a, b) {
            (Some(axis), id) if axes::is_axis(axis) => (axis, id, last),
            (id, Some(axis)) if axes::is_axis(axis) => (axis, id, first),
            _ => return Some(Reading::Length(first, last)),
        };
        if let Some(other) = other {
            if axes::is_axis(other) && axis != other {
                return Some(Reading::Angle {
                    at: [0., 0.],
                    base: 0.,
                    sweep: FRAC_PI_2,
                });
            }
            if self.straight_axis(other)
                && let Some(l) = self.scene.lines.iter().find(|l| l.id == other)
                && let (Some(a), Some(b)) = (l.path.first(), l.path.last())
            {
                let base = if axis == "x" { 0. } else { FRAC_PI_2 };
                let bearing = (b[1] - a[1]).atan2(b[0] - a[0]);
                let sweep = (bearing - base + FRAC_PI_2).rem_euclid(PI) - FRAC_PI_2;
                if sweep.abs() > 1e-9 {
                    return Some(Reading::Angle {
                        at: pt,
                        base,
                        sweep,
                    });
                }
            }
        }
        let foot = axes::project(axis, pt);
        Some(if a == Some(axis) {
            Reading::Length(foot, pt)
        } else {
            Reading::Length(pt, foot)
        })
    }
}
