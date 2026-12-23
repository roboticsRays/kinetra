use super::*;
use solidcraft_engine::kernel;

pub(super) const TIE_MM: f64 = 1e-8;

// Input is sorted by distance along a unit ray. Compare with the first
// surface of each group so a chain of tiny gaps cannot hide a closer face.
pub(super) fn prefer_coincident<T>(
    hits: &mut [T],
    depth: impl Fn(&T) -> f64,
    preferred: impl Fn(&T) -> bool,
) {
    let mut first = 0;
    while first < hits.len() {
        let mut end = first + 1;
        while end < hits.len() && depth(&hits[end]) - depth(&hits[first]) <= TIE_MM {
            end += 1;
        }
        if let Some(index) = hits[first..end].iter().position(&preferred) {
            hits[first..=first + index].rotate_right(1);
        }
        first = end;
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::editor) struct Hit {
    pub body: usize,
    pub id: u32,
    pub point: [f64; 3],
    pub normal: Option<[f64; 3]>,
    area: Option<f64>,
    curvature: Option<[f64; 2]>,
    depth: f64,
}
impl Hit {
    pub(super) fn surface(
        i: usize,
        b: &kernel::Body,
        face: usize,
        point: [f64; 3],
        depth: f64,
    ) -> Self {
        let at = point.into();
        let normal = b
            .face_normal_at(face, at)
            .ok()
            .flatten()
            .map(|q| [q.x, q.y, q.z]);
        Hit {
            body: i,
            id: face as u32,
            point: point,
            normal,
            depth: depth,
            area: b.face_area(face).ok().flatten(),
            curvature: b.face_principal_curvatures_at(face, at).ok().flatten(),
        }
    }

    pub(in crate::editor) fn is_cut(self) -> bool {
        self.id == crate::view::CAP
    }
    pub(in crate::editor) fn caption(self) -> String {
        if self.is_cut() {
            let [x, y, z] = self.point;
            format!("сечение ({x:.3}, {y:.3}, {z:.3}) мм")
        } else {
            format!("грань {}", self.id + 1)
        }
    }

    pub(super) fn info(self, ui: &mut Ui, mark: &mut Option<[f64; 3]>) {
        let [x, y, z] = self.point;
        ui.label(format!("Точка    {x:.4}   {y:.4}   {z:.4} мм"));
        if let Some(area) = self.area {
            ui.label(format!("Грань {}   {area:.4} мм²", self.id + 1));
        }
        if let Some([a, b]) = self.curvature {
            ui.label(format!("Кривизна   {a:.6}   {b:.6} 1/мм"));
            if a.abs().min(b.abs()) < 1e-10 && a.abs().max(b.abs()) > 1e-10 {
                ui.label(format!(
                    "Радиус кривизны   {:.4} мм",
                    1. / a.abs().max(b.abs())
                ));
            }
        }
        if let Some(q) = *mark {
            let [a, b, c] = std::array::from_fn(|i| self.point[i] - q[i]);
            ui.label(format!("Между точками  {:.5} мм", a.hypot(b).hypot(c)));
            ui.label(format!("ΔXYZ   {a:.4}   {b:.4}   {c:.4} мм"));
            if ui.small_button("Сбросить точку").clicked() {
                *mark = None;
            }
        }
        if ui.button("Отсчёт от точки").clicked() {
            *mark = Some(self.point);
        }
    }
}
impl Part {
    // The part is immutable, including its world transform. Rebuilding the
    // part allocates a fresh cell. Undo reuses the original exact geometry.
    pub(in crate::editor) fn pick_geometry(&self) -> Result<&kernel::Body> {
        if let Some(b) = self.pick_body.get() {
            return Ok(b);
        }
        let body = kernel::Body::from_record(self.body()?.to_record()?.0)?;
        Ok(self.pick_body.get_or_init(|| body))
    }
}
impl Editor {
    pub(super) fn selected_surface(&self) -> Option<Hit> {
        self.nav.hit.filter(|h| {
            Some(h.body) == self.doc.selected
                && self.in_scene(h.body)
                && self.nav.filter == PickFilter::Face
                && (!h.is_cut() || self.camera.section.is_some())
        })
    }
    pub(in crate::editor) fn current_hit(&self) -> Option<Hit> {
        self.selected_surface().filter(|h| !h.is_cut())
    }
    pub(in crate::editor) fn hits_at(&self, r: Rect, point: Pos2) -> Result<Vec<Hit>> {
        let Some(projection) = self.scene_projection(r) else {
            return Ok(Vec::new());
        };
        self.doc.projected_hits(
            &projection,
            self.camera.style,
            (point - r.min).into(),
            |i| {
                self.in_scene(i)
                    && (!self.solo || self.nav.pick_others || Some(i) == self.doc.selected)
            },
        )
    }
    pub(in crate::editor) fn select_hit(&mut self, hit: Hit) {
        self.doc.selected = Some(hit.body);
        self.texture = None;
        self.nav.filter = PickFilter::Face;
        self.nav.hit = Some(hit);
        self.face = if hit.is_cut() {
            None
        } else {
            Support::pick(self.doc.parts[hit.body].local(), hit.id).ok()
        };
    }
    pub(in crate::editor) fn preview_hit(&self, res: &Response, h: Hit) {
        let Some(proj) = self.scene_projection(res.rect) else {
            return;
        };
        self.doc.preview_projected_hit(res, h, proj);
    }
}
impl Document {
    pub(in crate::editor) fn preview_projected_hit(
        &self,
        res: &Response,
        h: Hit,
        proj: crate::view::Projection,
    ) {
        if h.is_cut() {
            let [x, y, _] = proj.point(h.point.map(|v| v as f32));
            let paint = Painter::new(res.ctx.clone(), res.layer_id, res.rect);
            paint.circle_stroke(
                res.rect.min + vec2(x, y),
                6.,
                Stroke::new(2., Color32::from_rgb(240, 130, 16)),
            );
            return;
        }
        let m = &self.parts[h.body].mesh;
        let paint = Painter::new(res.ctx.clone(), res.layer_id, res.rect);
        // Show the whole candidate through occluding faces. No document mutation on hover.
        let mut overlay = eframe::egui::Mesh::default();
        for (t, &id) in m.triangles.iter().zip(&m.tri_face) {
            if id != h.id {
                continue;
            }
            let n = overlay.vertices.len() as u32;
            for &j in t {
                let p = m.positions[j as usize];
                let [x, y, _] = proj.point([p.x as f32, p.y as f32, p.z as f32]);
                overlay.colored_vertex(
                    res.rect.min + vec2(x, y),
                    Color32::from_rgba_unmultiplied(255, 154, 25, 120),
                );
            }
            overlay.add_triangle(n, n + 1, n + 2);
        }
        paint.add(Shape::mesh(overlay));
    }
}

impl Document {
    // The operation viewport has a different frame, zoom and visible set.
    // Always use the actual projection that produced the displayed scene.
    pub(in crate::editor) fn projected_hits(
        &self,
        projection: &Projection,
        style: Style,
        pixel: [f32; 2],
        visible: impl Fn(usize) -> bool,
    ) -> Result<Vec<Hit>> {
        let mut hits = Vec::new();
        let (origin, dir) = projection.ray(pixel);
        for (i, p) in self.parts.iter().enumerate() {
            if !visible(i) {
                continue;
            }
            if let Some(bounds) = p.world_box()
                && !ray_may_hit(bounds, origin, dir)
            {
                continue;
            }
            let b = p.pick_geometry()?;
            // The plane itself is a pick target only when we enter kept
            // material. A point on a hole or on the outside is not a cap.
            if style != crate::view::Style::Wire
                && let Some((axis, pos, reverse)) = projection.clip
            {
                let sign = if reverse { -1. } else { 1. };
                if dir[axis] * sign < -1e-10 {
                    let dist = (pos - origin[axis]) / dir[axis];
                    let q = std::array::from_fn::<_, 3, _>(|k| origin[k] + dir[k] * dist);
                    if dist > 0.
                        && p.world_box().is_none_or(|(lo, hi)| {
                            (0..3).all(|k| q[k] >= lo[k] - 1e-6 && q[k] <= hi[k] + 1e-6)
                        })
                        && matches!(b.classify_point(q.into()), Ok(kernel::PointClass::Inside))
                    {
                        let mut normal = [0.; 3];
                        normal[axis] = sign;
                        hits.push(Hit {
                            body: i,
                            id: crate::view::CAP,
                            point: q,
                            normal: Some(normal),
                            area: None,
                            curvature: None,
                            depth: dist,
                        });
                    }
                }
            }
            for hit in b.face_hits_by_ray(origin, dir)? {
                if projection.clip.is_some_and(|(k, pos, reverse)| {
                    if reverse {
                        hit.point[k] < pos
                    } else {
                        hit.point[k] > pos
                    }
                }) {
                    continue;
                }
                hits.push(Hit::surface(i, b, hit.face, hit.point, hit.distance));
            }
        }
        hits.sort_by(|a, b| a.depth.total_cmp(&b.depth));
        // Preserve the full depth list for "select through", but a click on
        // coincident planar surfaces should keep the visibly selected part.
        if let Some(selected) = self.selected {
            prefer_coincident(&mut hits, |h| h.depth, |h| h.body == selected);
        }
        let mut seen = std::collections::BTreeSet::new();
        hits.retain(|h| seen.insert((h.body, h.id)));
        Ok(hits)
    }
}

// Conservative slab rejection only. Never reject a grazing ray just because
// a screen-space f32 coordinate rounded slightly outside the exact box.
fn ray_may_hit((lo, hi): BodyBox, o: [f64; 3], d: [f64; 3]) -> bool {
    let (mut near, mut far) = (0.0f64, f64::INFINITY);
    for k in 0..3 {
        let scale = o[k].abs().max(lo[k].abs()).max(hi[k].abs()).max(1.);
        let eps = scale * 8. * f32::EPSILON as f64 + 1e-6;
        let a = lo[k] - eps - o[k];
        let b = hi[k] + eps - o[k];
        if d[k] == 0. {
            if a > 0. || b < 0. {
                return false;
            }
        } else {
            let (t, u) = (a / d[k], b / d[k]);
            near = near.max(t.min(u));
            far = far.min(t.max(u));
            if near > far {
                return false;
            }
        }
    }
    true
}

#[test]
fn slabs_keep_tangencies_and_inside_origins() {
    let b = ([-4., -4., -1.], [4., 4., 1.]);
    let down = [0., 0., -1.];
    assert!(ray_may_hit(b, [4., 0., 60.], down));
    assert!(ray_may_hit(b, [4.000001, 0., 60.], down));
    assert!(ray_may_hit(b, [0.; 3], down));
    assert!(!ray_may_hit(b, [4.1, 0., 60.], down));
    assert!(!ray_may_hit(b, [0., 0., -2.], down));
    assert!(!ray_may_hit(b, [6., 0., 30.], [-0.7, 0., -0.7]));
}
