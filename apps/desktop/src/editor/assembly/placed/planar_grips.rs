//! Two signed slides and a rotation about their moving intersection.
use super::*;

impl Grip {
    pub(super) fn planar(p: V, axes: [V; 3], angle: f64, r: Rect, proj: &Projection) -> [Self; 3] {
        let [mut u, mut v] = [0, 1].map(|j| {
            let mut g = Self::new(Ref { p, n: axes[j] }, 0., Prismatic, r, proj);
            g.channel = Some(j);
            g.paired = true;
            g
        });
        // Looking along the plane can superimpose the arrows. Give the
        // foreshortened one a screen direction of its own for this view.
        if u.line.normalized().dot(v.line.normalized()) > 0.90 {
            let (short, other) = if u.line.length_sq() < v.line.length_sq() {
                (&mut u, v.line)
            } else {
                (&mut v, u.line)
            };
            let side = other.normalized().rot90();
            short.line = side
                * if short.line.dot(side) < 0. {
                    -proj.scale
                } else {
                    proj.scale
                };
            short.slide.as_mut().unwrap().end_on = true;
        }
        for g in [&mut u, &mut v] {
            g.tip = g.center + g.line.normalized() * 110.;
        }
        let mut ring = Self::projected_ring(p, axes, 2, angle, 46., r, proj);
        ring.paired = true;
        let score = |a| {
            let q = ring.on_ring(a);
            let gap = u.distance(q).min(v.distance(q)).min(55.);
            gap + q.distance(ring.center) * 0.45 - (q.y - ring.center.y) * 0.35
        };
        let origin = (0..48)
            .map(|j| std::f32::consts::TAU * j as f32 / 48.)
            .max_by(|a, b| score(*a).total_cmp(&score(*b)))
            .unwrap();
        ring.tip = ring.on_ring(origin);
        ring.angle += origin;
        [u, v, ring]
    }

    pub(super) fn draw_plane_arrow(self, p: &Painter, j: usize, active: bool, drag: bool) {
        let color = motion::AXIS_COLORS[j];
        let dir = self.line.normalized();
        let side = dir.rot90();
        let neck = self.tip - dir * 20.;
        let shaft = [self.shaft_start(), neck + dir * 2.];
        let width = if drag {
            7.
        } else if active {
            5.
        } else {
            4.
        };
        for k in (if drag { -12 } else { 0 })..6 {
            let a = self.center + dir * (k as f32 * 9.);
            p.line_segment([a, a + dir * 5.], Stroke::new(3., Color32::WHITE));
            p.line_segment([a, a + dir * 5.], Stroke::new(1.5, color));
        }
        p.line_segment(shaft, Stroke::new(width + 3., Color32::WHITE));
        p.line_segment(shaft, Stroke::new(width, color));
        p.add(Shape::convex_polygon(
            vec![self.tip, neck + side * 11., neck - side * 11.],
            color,
            Stroke::new(1.8, Color32::WHITE),
        ));
        let tag = self.center + dir * 71.;
        p.circle_filled(tag, 12., color);
        p.circle_stroke(tag, 12., Stroke::new(1.7, Color32::WHITE));
        p.text(
            tag,
            Align2::CENTER_CENTER,
            planar::NAMES[j],
            FontId::proportional(14.),
            Color32::WHITE,
        );
    }
}

#[test]
fn planar_handles_remain_pickable_edge_on() {
    let r = Rect::from_min_size(pos2(0., 0.), vec2(920., 680.));
    for lens in [view::Lens::Parallel, view::Lens::Perspective] {
        for tilt in [0., 0.14, 0.62, std::f32::consts::FRAC_PI_2] {
            for yaw in [0., 0.4, -0.78, std::f32::consts::FRAC_PI_2] {
                let proj = Projection::new(
                    Camera {
                        yaw,
                        tilt,
                        lens,
                        ..Default::default()
                    },
                    r.size().into(),
                    [-80.; 3],
                    [80.; 3],
                );
                for n in BASIS {
                    let handles = Grip::planar([0.; 3], planar::axes(n), 21., r, &proj);
                    for (j, g) in handles.iter().enumerate() {
                        assert!(g.distance(g.tip) < 1.);
                        for (k, other) in handles.iter().enumerate() {
                            if k != j {
                                assert!(other.distance(g.tip) > 13.);
                            }
                        }
                    }
                }
            }
        }
    }
}
