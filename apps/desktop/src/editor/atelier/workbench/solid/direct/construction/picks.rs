use super::*;
use solidcraft_engine::kernel::{self, FaceSurface, api::body_values::EdgeCurveKind};

fn body_name(e: &Editor, i: usize) -> String {
    format!("B{}", e.doc.parts[i].spec.model_id)
}
pub(super) fn face(e: &Editor, h: viewport::Hit) -> Anchor {
    let mut a = Anchor::new(
        json!({"body":body_name(e,h.body),"face":h.point}),
        h.point,
        h.normal.unwrap_or_default(),
    );
    a.face = Some(h.id);
    // Preserve the actual surface U tangent on rotated and curved supports.
    if let Ok(b) = e.doc.parts[h.body].pick_geometry() {
        let query = kernel::query::Query::of(b);
        let id = h.id as usize;
        if let Some([u, v]) = query.face_uv(id, h.point.into(), 1e-4)
            && let Some(l) = query.face_point(id, [u - 1e-5, v])
            && let Some(r) = query.face_point(id, [u + 1e-5, v])
        {
            a.tangent = Some(norm([r.x - l.x, r.y - l.y, r.z - l.z]));
        }
    }
    a
}
pub(super) fn restore(e: &Editor, a: &mut Anchor) {
    let Some(part) = e
        .doc
        .parts
        .iter()
        .find(|p| a.value["body"] == format!("B{}", p.spec.model_id))
    else {
        return;
    };
    let Ok(b) = part.pick_geometry() else { return };
    let query = kernel::query::Query::of(b);
    if a.value.get("face").is_some() && a.face.is_none() {
        if let Some((_, index)) = query.faces_at(a.at.into(), 1e-4).first()
            && let Ok(Some(v)) = b.face_normal_at(*index, a.at.into())
        {
            a.face = Some(*index as u32);
            a.dir = [v.x, v.y, v.z];
        }
    } else if a.value.get("edge").is_some() {
        for (j, (_, points)) in b.edge_faces_and_points().into_iter().enumerate() {
            if points.len() > 1
                && query
                    .edge_distance(j, a.at.into(), 1e-4)
                    .is_some_and(|d| d < 1e-4)
            {
                a.line = points.iter().map(|p| [p.x, p.y, p.z]).collect();
                a.dir = norm(sub(a.line[1], a.line[0]));
                break;
            }
        }
    }
}
fn plane_patch(a: &mut Anchor, x: Q, y: Q, [x0, y0, x1, y1]: [f64; 4]) {
    a.line = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
        .map(|(s, t)| add(add(a.at, x, s), y, t))
        .to_vec();
}
pub(super) fn base(e: &Editor, k: Need, j: usize) -> Anchor {
    let (o, b) = e.doc.local_frame();
    let world = o == [0.; 3] && b == XYZ;
    match k {
        Plane => {
            let (x, y) = [(0, 1), (0, 2), (1, 2)][j];
            let name = ["XY", "XZ", "YZ"][j];
            let v = if world {
                json!({"plane":name})
            } else {
                json!({"plane":{"origin":o,"x_dir":b[x],"y_dir":b[y]}})
            };
            Anchor {
                tangent: Some(b[x]),
                ..Anchor::new(v, o, cross3(b[x], b[y]))
            }
        }
        Line | Direction | Curve => {
            let v = if world {
                json!({"axis":(["X","Y","Z"][j])})
            } else {
                json!({"origin":o,"dir":b[j]})
            };
            Anchor::new(v, o, b[j])
        }
        _ => Anchor::new(json!({"point":o}), o, [0.; 3]),
    }
}
fn segment(p: Pos2, a: Pos2, b: Pos2) -> (f32, f64) {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_sq().max(1e-8)).clamp(0., 1.);
    (p.distance(a + t * d), t as f64)
}
fn contains(line: &[Q], xy: impl Fn(Q) -> Pos2, pt: Pos2) -> bool {
    let mut inside = false;
    for pair in line.windows(2) {
        let (a, b) = (xy(pair[0]), xy(pair[1]));
        if (a.y > pt.y) != (b.y > pt.y) && pt.x < a.x + (b.x - a.x) * (pt.y - a.y) / (b.y - a.y) {
            inside ^= true;
        }
    }
    inside
}
// Only edges of the actual ray-hit face can snap. Never substitute a remote
// edge or a back-side vertex for a click in the middle of a face.
fn body_pick(
    e: &Editor,
    h: viewport::Hit,
    k: Need,
    key: &str,
    pt: Pos2,
    xy: impl Fn(Q) -> Pos2,
    proj: Projection,
) -> Option<Anchor> {
    let b = e.doc.parts[h.body].pick_geometry().ok()?;
    let name = body_name(e, h.body);
    let surf = kernel::face_surface(b, h.id as usize);
    if matches!(k, Plane | Face) {
        let accept = match key {
            "axis.through_cylinder" => matches!(
                surf,
                Some(
                    FaceSurface::Cone { .. }
                        | FaceSurface::Cylinder { .. }
                        | FaceSurface::Torus { .. }
                )
            ),
            "plane.tangent" => !matches!(surf, Some(FaceSurface::Plane { .. })),
            "plane.perpendicular" | "axis.normal_to_face" => true,
            _ => matches!(surf, Some(FaceSurface::Plane { .. })),
        };
        return accept.then(|| face(e, h));
    }
    let mut candidate = None;
    let mut min = 10.;
    for (j, (faces, pts)) in b.edge_faces_and_points().into_iter().enumerate() {
        if pts.len() < 2 || !faces.contains(&h.id) {
            continue;
        }
        let first = pts.first()?;
        let last = pts.last()?;
        if matches!(k, Vertex | Location) {
            for q in [first, last] {
                let p = [q.x, q.y, q.z];
                let dist = xy(p).distance(pt);
                if dist < min {
                    min = dist;
                    candidate = Some(Anchor::new(json!({"body":name,"vertex":p}), p, [0.; 3]));
                }
            }
            continue;
        }
        let kind = b.edge_curve_kind(j);
        let straight = matches!(kind, EdgeCurveKind::Line);
        if k == Center && !matches!(kind, EdgeCurveKind::Circle { .. }) {
            continue;
        }
        if matches!(k, Line | Direction) && !straight {
            continue;
        }
        let points = pts.iter().map(|q| [q.x, q.y, q.z]).collect::<Vec<_>>();
        let mut closest = None;
        for (i, pair) in points.windows(2).enumerate() {
            let (dist, t) = segment(pt, xy(pair[0]), xy(pair[1]));
            if dist >= min {
                continue;
            }
            let dir = sub(pair[1], pair[0]);
            let p = if straight {
                add(
                    pair[0],
                    dir,
                    proj.world_fraction(pair[0], pair[1], t).clamp(0.01, 0.99),
                )
            } else if points.len() > 2 {
                // Pick on the B-rep curve, never on a chord or its seam.
                points[(i + usize::from(t > 0.5)).clamp(1, points.len() - 2)]
            } else {
                continue;
            };
            min = dist;
            closest = Some(Anchor::new(json!({"body":name,"edge":p}), p, norm(dir)));
        }
        if let Some(mut a) = closest {
            a.line = points;
            candidate = Some(a);
        }
    }
    candidate.or_else(|| match k {
        Direction => Some(face(e, h)),
        Location => Some(Anchor::new(json!({"point":h.point}), h.point, [0.; 3])),
        Center
            if matches!(
                surf,
                Some(FaceSurface::Sphere { .. } | FaceSurface::Torus { .. })
            ) =>
        {
            Some(face(e, h))
        }
        _ => None,
    })
}
pub(super) fn origin(e: &Editor, proj: Projection, k: Need) -> Vec<Anchor> {
    let (_, b) = e.doc.local_frame();
    let l = 78. / proj.scale.max(1e-5) as f64;
    let mut out = vec![];
    if k == Plane {
        for (j, (x, y)) in [(0, 1), (0, 2), (1, 2)].into_iter().enumerate() {
            let mut a = base(e, k, j);
            plane_patch(&mut a, b[x], b[y], [0., 0., l, l]);
            out.push(a);
        }
    } else if matches!(k, Line | Direction | Curve) {
        for j in 0..3 {
            let mut a = base(e, k, j);
            a.line = vec![a.at, add(a.at, a.dir, l * 1.35)];
            out.push(a);
        }
    } else if matches!(k, Vertex | Location) {
        out.push(base(e, k, 0));
    }
    out
}
// Sketch overlays already provide visible, transformed world-space curves.
// Store an explicit reference for the solid kernel, which has no sketch session.
fn sketch_pick(e: &Editor, k: Need, pt: Pos2, xy: impl Fn(Q) -> Pos2) -> Option<Anchor> {
    if matches!(k, Plane | Face) {
        return None;
    }
    let mut best = 8.;
    let mut selected = None;
    for (points, polygon) in e.sketch_overlay.construction_paths(&e.doc) {
        let Some(first) = points.first() else {
            continue;
        };
        if matches!(k, Vertex | Location) {
            for (i, p) in points.iter().enumerate() {
                if !polygon && i != 0 && i + 1 != points.len() {
                    continue;
                }
                let at = p.map(f64::from);
                let d = xy(at).distance(pt);
                if d < best {
                    best = d;
                    selected = Some(Anchor::new(json!({"point":at}), at, [0.; 3]));
                }
            }
            continue;
        }
        let straight = polygon || points.len() == 2;
        if !straight && k != Curve || k == Center {
            continue;
        }
        for pair in points.windows(2) {
            let start = pair[0].map(f64::from);
            let end = pair[1].map(f64::from);
            let (d, _) = segment(pt, xy(start), xy(end));
            if d >= best || len(sub(end, start)) < 1e-8 {
                continue;
            }
            best = d;
            let dir = norm(sub(end, start));
            let mut a = if straight {
                let mut a = Anchor::new(json!({"origin":start,"dir":dir}), start, dir);
                if k == Curve {
                    a.value["end"] = json!(end);
                }
                a.line = vec![start, end];
                a
            } else {
                let count = (points.len() - 1).min(128);
                let sampled = (0..=count)
                    .map(|i| points[i * (points.len() - 1) / count])
                    .collect::<Vec<_>>();
                let mut a = Anchor::new(json!({"samples":sampled}), first.map(f64::from), dir);
                a.line = points.iter().map(|q| q.map(f64::from)).collect();
                a
            };
            if k != Curve {
                a.at = add(start, sub(end, start), 0.5);
            }
            selected = Some(a);
        }
    }
    selected
}
impl Edit {
    pub(super) fn pick(
        &self,
        e: &Editor,
        r: Rect,
        proj: Projection,
        pt: Pos2,
        slot: usize,
    ) -> Option<Anchor> {
        let k = self.needs()[slot];
        let xy = |q| project(r, proj, q);
        let hit = e.hits_at(r, pt).ok()?.into_iter().find(|h| !h.is_cut());
        if self.key == "axis.normal_to_face" && slot == 1 {
            let a = self.geo.params.refs[0].as_ref()?;
            if let Some(id) = a.face {
                let h = hit.filter(|h| h.id == id && a.value["body"] == body_name(e, h.body))?;
                return body_pick(e, h, k, self.key, pt, xy, proj);
            }
            let (start, dir) = proj.ray((pt - r.min).into());
            let denom = dot(dir, a.dir);
            if denom.abs() < 1e-8 {
                return None;
            }
            let p = add(start, dir, dot(sub(a.at, start), a.dir) / denom);
            return Some(Anchor::new(json!({"point":p}), p, [0.; 3]));
        }
        // Earlier construction geometry can be selected as input. A visible
        // edge of a patch wins over its interior if several patches overlap.
        let mut fallback = None;
        let limit = self.geo.edit.unwrap_or(e.doc.views.active_datums());
        if e.construction_visible(false) {
            for (i, name) in e.doc.views.datum_names().take(limit).enumerate() {
                let Some((kind, [x, y, n, o], ext, true)) =
                    e.doc.construction_geometry(i, proj.scale)
                else {
                    continue;
                };
                match kind {
                    b'p' if matches!(k, Plane | Direction) && e.construction_visible(true) => {
                        let mut a = Anchor::new(json!({"plane":name}), o, n);
                        a.tangent = Some(x);
                        plane_patch(&mut a, x, y, ext);
                        if a.line
                            .windows(2)
                            .any(|s| segment(pt, xy(s[0]), xy(s[1])).0 < 5.)
                        {
                            return Some(a);
                        }
                        if contains(&a.line, xy, pt) {
                            fallback = Some(a);
                        }
                    }
                    b'e' if matches!(k, Line | Direction | Curve) => {
                        let mut a = Anchor::new(json!({"axis":name}), o, x);
                        a.line = vec![add(o, x, -30.), add(o, x, 30.)];
                        if segment(pt, xy(a.line[0]), xy(a.line[1])).0 < 7. {
                            return Some(a);
                        }
                    }
                    b'v' if matches!(k, Vertex | Location) && pt.distance(xy(o)) < 9. => {
                        return Some(Anchor::new(json!({"construct_point":name}), o, [0.; 3]));
                    }
                    _ => {}
                }
            }
        }
        if let Some(a) = sketch_pick(e, k, pt, xy) {
            return Some(a);
        }
        if let Some(h) = hit
            && let Some(a) = body_pick(e, h, k, self.key, pt, xy, proj)
        {
            return Some(a);
        }
        if hit.is_none() && matches!(k, Line | Curve | Vertex | Center | Direction | Location) {
            // A silhouette is just as selectable from its outside.
            for (dx, dy) in [
                (0., 1.),
                (1., 0.),
                (0., -1.),
                (-1., 0.),
                (0.7, 0.7),
                (-0.7, 0.7),
                (0.7, -0.7),
                (-0.7, -0.7),
            ] {
                if let Some(h) = e
                    .hits_at(r, pt + vec2(dx, dy) * 7.)
                    .ok()?
                    .into_iter()
                    .find(|h| !h.is_cut())
                    && let Some(a) = body_pick(e, h, k, self.key, pt, xy, proj)
                {
                    return Some(a);
                }
            }
        }
        if fallback.is_some() {
            return fallback;
        }
        for a in origin(e, proj, k) {
            if (k == Plane && contains(&a.line, xy, pt))
                || (a.line.len() == 2 && segment(pt, xy(a.line[0]), xy(a.line[1])).0 < 7.)
                || (a.line.is_empty() && xy(a.at).distance(pt) < 9.)
            {
                return Some(a);
            }
        }
        None
    }
}
pub(super) fn highlight(e: &Editor, p: &Painter, a: &Anchor, xy: impl Fn(Q) -> Pos2, active: bool) {
    let color = if active {
        Color32::from_rgb(0, 168, 240)
    } else {
        p.colors().accent
    };
    if let Some(face) = a.face
        && let Some(part) = e
            .doc
            .parts
            .iter()
            .find(|part| a.value["body"] == format!("B{}", part.spec.model_id))
    {
        let m = &part.mesh;
        let mut overlay = eframe::egui::Mesh::default();
        for (t, &id) in m.triangles.iter().zip(&m.tri_face) {
            if id != face {
                continue;
            }
            let n = overlay.vertices.len() as u32;
            for &j in t {
                let q = m.positions[j as usize];
                overlay.colored_vertex(
                    xy([q.x as f64, q.y as f64, q.z as f64]),
                    color.gamma_multiply(if active { 0.42 } else { 0.63 }),
                );
            }
            overlay.add_triangle(n, n + 1, n + 2);
        }
        p.add(Shape::mesh(overlay));
    }
    if a.line.len() > 1 {
        let points = a.line.iter().copied().map(xy).collect::<Vec<_>>();
        p.add(Shape::line(points.clone(), Stroke::new(4.5, WHITE)));
        p.add(Shape::line(points, Stroke::new(2.6, color)));
    }
}
