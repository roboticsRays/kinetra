//! Projected angle controls share the joint center. Separate radii and
//! labelled grabs keep all three axes accessible in orthographic views.
use super::*;

impl Grip {
    // Both planar and ball handles search for a clear point on a ring.
    // Compute each projected position and its clearance only once per search.
    pub(super) fn best_angle(score: impl Fn(f32) -> f32) -> f32 {
        (0..48)
            .map(|k| std::f32::consts::TAU * k as f32 / 48.)
            .map(|angle| (angle, score(angle)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
            .0
    }

    pub(super) fn at_pivot(axis: Ref, kind: Joint, r: Rect, proj: &Projection) -> Vec<Self> {
        if kind == Planar {
            Self::planar(axis.p, planar::axes(axis.n), 0., r, proj).into()
        } else if kind == Spherical {
            Self::rings(axis.p, BASIS, [0.; 3], r, proj).into()
        } else {
            Self::handles(axis, kind, 0., r, proj).collect()
        }
    }

    pub(super) fn rings(p: V, axes: [V; 3], angles: V, r: Rect, proj: &Projection) -> [Self; 3] {
        let c = project(r, proj, p);
        let mut rings = std::array::from_fn(|j| {
            Self::projected_ring(p, axes, j, angles[j], [64., 82., 100.][j], r, proj)
        });
        // Give each grab an uncluttered place on its own ring. Its origin
        // is stable while dragging, even across a complete revolution.
        let mut prior = Vec::<Pos2>::new();
        for j in 0..3 {
            let preferred = [vec2(1., 0.2), vec2(-1., 0.4), vec2(0., -1.)][j].normalized();
            let score = |t: f32| {
                let pos = rings[j].on_ring(t);
                let separation = prior.iter().map(|q| q.distance(pos)).fold(52f32, f32::min);
                let gap = rings
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| *k != j)
                    .map(|(_, g)| pos.distance(g.on_ring(g.angle_at(pos))))
                    .fold(22f32, f32::min);
                let inside = if r.shrink(16.).contains(pos) {
                    0.
                } else {
                    -32.
                };
                separation * 4. + gap + (pos - c).normalized().dot(preferred) * 18. + inside
            };
            let origin = Self::best_angle(score);
            rings[j].tip = rings[j].on_ring(origin);
            rings[j].angle += origin;
            prior.push(rings[j].tip);
        }
        rings
    }

    pub(super) fn projected_ring(
        p: V,
        axes: [V; 3],
        j: usize,
        angle: f64,
        radius: f32,
        r: Rect,
        proj: &Projection,
    ) -> Self {
        let c = project(r, proj, p);
        let axis = Ref { p, n: axes[j] };
        let mut g = Self::new(axis, angle, Revolute, r, proj);
        g.channel = Some(j);
        // Use an orthogonal screen frame for the ellipse. Give edge-on
        // rings a small apparent depth to keep the pointer mapping invertible.
        let delta = |a: V| project(r, proj, add(p, mul(a, 2.))) - c;
        let a = delta(axes[(j + 1) % 3]);
        let b = delta(axes[(j + 2) % 3]);
        let det = a.x * b.y - a.y * b.x;
        let spread = ((a.length_sq() - b.length_sq()).powi(2) + 4. * a.dot(b).powi(2)).sqrt();
        let major_sq = ((a.length_sq() + b.length_sq() + spread) * 0.5).max(1e-8);
        let u = if g.line.length_sq() > 1e-6 {
            g.line.normalized().rot90()
        } else {
            vec2(1., 0.)
        };
        let v = u.rot90() * if det > 0. { 1. } else { -1. };
        g.u = u * radius;
        g.v = v * radius * (det.abs() / major_sq).clamp(0.40, 1.);
        g
    }

    pub(super) fn on_ring(self, angle: f32) -> Pos2 {
        self.center + self.u * angle.cos() + self.v * angle.sin()
    }
    pub(super) fn ring_distance(self, p: Pos2) -> f32 {
        // A labelled grab takes priority at crossings.
        let tab = self.tip.distance(p);
        if tab <= 13. {
            return tab - 14.;
        }
        let angle = self.angle_at(p);
        p.distance(self.on_ring(angle)) + 4.
    }
    pub(super) fn draw_ring(self, p: &Painter, j: usize, active: bool, drag: bool) {
        let color = motion::AXIS_COLORS[j];
        let stroke = if drag {
            3.4
        } else if active {
            2.1
        } else {
            1.35
        };
        let points = (0..=96)
            .map(|i| self.on_ring(std::f32::consts::TAU * i as f32 / 96.))
            .collect::<Vec<_>>();
        p.add(Shape::line(
            points.clone(),
            Stroke::new(stroke + 2., Color32::WHITE),
        ));
        p.add(Shape::line(points, Stroke::new(stroke, color)));
        let dot = self.on_ring(self.angle);
        p.circle_filled(dot, if drag { 6. } else { 4. }, color);
        p.circle_stroke(
            dot,
            if drag { 6. } else { 4. },
            Stroke::new(1.3, Color32::WHITE),
        );
        p.circle_filled(self.tip, 12., color);
        p.circle_stroke(self.tip, 12., Stroke::new(1.7, Color32::WHITE));
        p.text(
            self.tip,
            eframe::egui::Align2::CENTER_CENTER,
            if self.paired {
                planar::NAMES[j]
            } else {
                spherical::NAMES[j]
            },
            FontId::proportional(14.),
            Color32::WHITE,
        );
        if j == 2 {
            p.circle_filled(self.center, 5., Color32::WHITE);
            p.circle_filled(self.center, 3., ACCENT);
        }
    }
}

#[cfg(test)]
impl Editor {
    pub(in crate::editor) fn test_channel_handle(
        &self,
        r: Rect,
        j: usize,
        delta: f32,
    ) -> Option<(Pos2, Pos2, Pos2)> {
        let proj = self.scene_projection(r)?;
        let g = if let Some(w) = &self.assembly.placement.wizard {
            Grip::at_pivot(w.reference()?, w.kind?, r, &proj)
                .into_iter()
                .find(|g| g.channel == Some(j))?
        } else {
            self.markers(r, &proj)
                .into_iter()
                .map(|(_, _, g)| g)
                .find(|g| g.channel == Some(j))?
        };
        Some((
            g.tip,
            if let Some(slide) = g.slide {
                if slide.end_on {
                    g.tip + g.line * delta
                } else {
                    let end = add(
                        slide.origin,
                        mul(sub(slide.end, slide.origin), delta as f64 / slide.span),
                    );
                    g.tip + (project(r, &proj, end) - g.center)
                }
            } else {
                g.on_ring(g.angle_at(g.tip) + delta.to_radians())
            },
            g.center,
        ))
    }
}

#[cfg(test)]
#[test]
fn spherical_grabs_are_distinct_at_every_view_angle() {
    let r = Rect::from_min_size(pos2(0., 0.), vec2(920., 680.));
    for lens in [view::Lens::Parallel, view::Lens::Perspective] {
        for tilt in [0., 0.6, std::f32::consts::FRAC_PI_2] {
            for yaw in [0., 0.6, std::f32::consts::FRAC_PI_2] {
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
                let handles = Grip::rings([0.; 3], BASIS, [5., 18., 73.], r, &proj);
                for (j, g) in handles.iter().enumerate() {
                    let nearest = handles
                        .iter()
                        .min_by(|a, b| a.distance(g.tip).total_cmp(&b.distance(g.tip)))
                        .unwrap();
                    assert_eq!(nearest.channel, Some(j));
                    let t = g.angle_at(g.tip);
                    for rad in [-1.4, -0.1, 0., 0.3, 1.3] {
                        let offset = g.angle_at(g.on_ring(t + rad)) - t - rad;
                        assert!(offset.sin().abs() < 1e-4 && offset.cos() > 0.999);
                    }
                }
            }
        }
    }
}
