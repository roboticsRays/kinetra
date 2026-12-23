use super::*;
use kernel::api::body_values::EdgeCurveKind;
use modify::{screen, segment};

fn poly_distance(line: &[P], pt: Pos2, xy: impl Fn(P) -> Pos2) -> f32 {
    line.windows(2)
        .map(|w| segment(pt, xy(w[0]), xy(w[1])))
        .fold(f32::INFINITY, f32::min)
}
fn body_guide(
    e: &Editor,
    h: crate::editor::viewport::Hit,
    pt: Pos2,
    xy: impl Fn(P) -> Pos2,
    path: bool,
    proj: Projection,
) -> Option<Guide> {
    let part = &e.doc.parts[h.body];
    let b = part.pick_geometry().ok()?;
    let name = e.doc.name(h.body);
    let mut best = 9.;
    let mut found = None;
    for (j, (faces, pts)) in b.edge_faces_and_points().into_iter().enumerate() {
        if !faces.contains(&h.id) || pts.len() < 2 || part.mesh.seams.get(j) == Some(&true) {
            continue;
        }
        let line: Vec<_> = pts.iter().map(|q| [q.x, q.y, q.z]).collect();
        // The rear rim of a cylinder can project onto its front wall.
        // Compare depth at the closest spot on each projected segment.
        let z = |q: P| proj.point(q.map(|v| v as f32))[2];
        let depth = z(h.point);
        let d = line
            .windows(2)
            .map(|w| {
                let (a, b) = (xy(w[0]), xy(w[1]));
                let v = b - a;
                let t = ((pt - a).dot(v) / v.length_sq().max(1e-8)).clamp(0., 1.);
                let dz = depth - (z(w[0]) * (1. - t) + z(w[1]) * t);
                if dz > 16. {
                    f32::INFINITY
                } else {
                    pt.distance(a + v * t)
                }
            })
            .fold(f32::INFINITY, f32::min);
        if d >= best {
            continue;
        }
        let kind = b.edge_curve_kind(j);
        let mut origin = line[0];
        let mut dir = unit(add(line[1], origin, -1.));
        let mut label = "Ребро";
        let circle = match kind {
            EdgeCurveKind::Circle {
                center,
                axis,
                radius,
                span,
            } => {
                origin = [center.x, center.y, center.z];
                dir = Some([axis.x, axis.y, axis.z]);
                if !path {
                    label = "Ось дуги";
                }
                Some((radius, span))
            }
            EdgeCurveKind::Line => None,
            _ if path => None,
            _ => continue,
        };
        let Some(dir) = dir else { continue };
        best = d;
        found = Some(Guide {
            binding: Some(Binding::edge(part, j, &faces, kind, &line)),
            title: format!("{label} · {name}"),
            dir,
            origin,
            line,
            circle,
        });
    }
    if found.is_some() || path {
        return found;
    }
    Guide::surface_axis(&e.doc, h.body, h.id as usize, h.point)
}

pub(super) fn find(
    e: &Editor,
    r: Rect,
    proj: Projection,
    pt: Pos2,
    path: bool,
    pattern: &Pattern,
) -> Option<Guide> {
    let xy = |q| screen(q, proj, r);
    if !path && e.construction_visible(false) {
        for (i, name) in e
            .doc
            .views
            .datum_names()
            .take(e.doc.views.active_datums())
            .enumerate()
        {
            let Some((b'e', [dir, _, _, origin], _, true)) =
                e.doc.construction_geometry(i, proj.scale)
            else {
                continue;
            };
            let line = vec![add(origin, dir, -30.), add(origin, dir, 30.)];
            if poly_distance(&line, pt, xy) < 7. {
                return Some(Guide {
                    binding: Some(Binding::datum()),
                    title: name.into(),
                    origin,
                    dir,
                    line,
                    circle: None,
                });
            }
        }
    }
    let mut best = 8.;
    let mut found = None;
    for (id, curve, points, polygon) in e.sketch_overlay.pattern_curves(&e.doc) {
        if !polygon && points.len() != 2 && !path {
            continue;
        }
        for (index, w) in points.windows(2).enumerate() {
            let (origin, end) = (w[0].map(f64::from), w[1].map(f64::from));
            let d = segment(pt, xy(origin), xy(end));
            if d >= best {
                continue;
            }
            let Some(dir) = unit(add(end, origin, -1.)) else {
                continue;
            };
            best = d;
            let line = if polygon {
                vec![origin, end]
            } else {
                points.iter().map(|q| q.map(f64::from)).collect()
            };
            found = Some(Guide {
                binding: Some(Binding::curve(
                    id,
                    curve.to_owned(),
                    polygon.then_some(index),
                )),
                title: "Линия эскиза".into(),
                dir,
                origin,
                line,
                circle: None,
            });
        }
    }
    if found.is_some() {
        return found;
    }
    let hit = |q| {
        e.hits_at(r, q)
            .ok()?
            .into_iter()
            .find(|h| !h.is_cut() && pattern.eligible(e, h.body))
    };
    if let Some(h) = hit(pt) {
        return body_guide(e, h, pt, xy, path, proj);
    }
    // Allow selection on either side of the silhouette, without picking through a face.
    for d in [vec2(6., 0.), vec2(-6., 0.), vec2(0., 6.), vec2(0., -6.)] {
        if let Some(h) = hit(pt + d)
            && let Some(g) = body_guide(e, h, pt, xy, path, proj)
        {
            return Some(g);
        }
    }
    None
}
impl Form {
    pub(super) fn choose_guide(
        &mut self,
        slot: usize,
        mut g: Guide,
        center: Option<P>,
    ) -> Result<()> {
        let p = &mut self.pattern;
        match self.key {
            "pattern.path" => {
                if let Some(c) = center
                    && let (Some(a), Some(b)) = (g.line.first(), g.line.last())
                    && length(add(*b, c, -1.)) + 1e-6 < length(add(*a, c, -1.))
                {
                    g.line.reverse();
                    if let Some(binding) = &mut g.binding {
                        binding.reverse();
                    }
                }
                let route = Route::new(&g)?;
                p.start = if p.both[0] { route.length * 0.5 } else { 0. };
                p.extent = true;
                self.v[0] = route.available(p.start, false, p.both[0]);
                p.route = Some(route);
                p.refs[0] = Some(g);
            }
            "radial" => {
                p.refs[0] = Some(g);
            }
            _ => {
                p.set_axis(slot, g)?;
                if slot == 1 {
                    self.count_y = self.count_y.max(2);
                }
            }
        }
        p.confirmed = true;
        p.pick = Pick::Ready;
        p.fit = true;
        self.error.clear();
        Ok(())
    }
}
