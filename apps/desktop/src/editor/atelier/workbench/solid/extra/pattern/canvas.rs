use super::*;
use modify::{screen, segment};

#[derive(PartialEq)]
struct Key {
    camera: view::Camera,
    size: [usize; 2],
    revision: u64,
    sources: Vec<usize>,
    poses: Vec<Pose>,
}
pub(super) struct Preview {
    key: Key,
    image: TextureHandle,
}
fn box_points(e: &Editor, ids: &[usize]) -> Option<[P; 8]> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &i in ids {
        let (a, b) = e.doc.parts[i].world_box()?;
        for j in 0..3 {
            lo[j] = lo[j].min(a[j]);
            hi[j] = hi[j].max(b[j]);
        }
    }
    (!ids.is_empty()).then(|| {
        std::array::from_fn(|mask| {
            std::array::from_fn(|j| if mask & (1 << j) == 0 { lo[j] } else { hi[j] })
        })
    })
}

fn fit_scene(e: &mut Editor, r: Rect, proj: Projection, corners: &[P; 8], poses: &[Pose]) {
    let mut bounds = Rect::NOTHING;
    if let Some((lo, hi)) = e.doc.body_bounds(if e.solo && !e.has_neighbors() {
        e.doc.selected
    } else {
        None
    }) {
        for mask in 0..8 {
            let q = std::array::from_fn(|j| {
                f64::from(if mask & (1 << j) == 0 { lo[j] } else { hi[j] })
            });
            bounds.extend_with(screen(q, proj, r));
        }
    }
    for pose in poses.iter().copied().chain([Pose::default()]) {
        for &q in corners {
            bounds.extend_with(screen(pose.point(q), proj, r));
        }
    }
    let factor = ((r.width() - 110.).max(40.) / bounds.width().max(1.))
        .min((r.height() - 160.).max(40.) / bounds.height().max(1.));
    let zoom = (e.camera.zoom * factor).clamp(0.01, 128.);
    let origin = r.min + Vec2::from(proj.origin);
    e.camera.pan = ((origin - bounds.center())
        * (zoom / e.camera.zoom / r.width().min(r.height()).max(1.)))
    .clamp(Vec2::splat(-256.), Vec2::splat(256.))
    .into();
    e.camera.zoom = zoom;
    e.texture = None;
}
impl Pattern {
    // Keep a separate translucent layer. It never affects the camera frame,
    // the depth queries against real bodies, or the document's undo stack.
    fn paint_copies(
        &mut self,
        e: &Editor,
        p: &Painter,
        r: Rect,
        proj: Projection,
        ids: &[usize],
        poses: Vec<Pose>,
        moving: bool,
    ) {
        if !self.preview || poses.is_empty() {
            return;
        }
        let cost = ids
            .iter()
            .map(|&i| e.doc.parts[i].mesh.positions.len())
            .sum::<usize>()
            * poses.len();
        if cost > 600_000 {
            for &i in ids {
                if let Some(q) = box_points(e, &[i]) {
                    for pose in &poses {
                        let pts = q.map(|a| screen(pose.point(a), proj, r));
                        for j in 0..8 {
                            for k in [1, 2, 4] {
                                if j & k == 0 {
                                    p.line_segment([pts[j], pts[j + k]], Stroke::new(1.5, p.colors().accent));
                                }
                            }
                        }
                    }
                }
            }
            return;
        }
        let (size, mut camera) = crate::editor::motion_frame(r, moving, e.camera);
        camera.zoom *= 1.14;
        camera.ground = view::Ground::Off;
        let key = Key {
            camera,
            size,
            revision: e.doc.revision,
            sources: ids.to_vec(),
            poses,
        };
        if self.cache.as_ref().is_none_or(|c| c.key != key) {
            let mut meshes = vec![];
            for transform in &key.poses {
                for &i in ids {
                    let mut mesh = e.doc.parts[i].mesh.clone();
                    for q in mesh
                        .positions
                        .iter_mut()
                        .chain(mesh.edges.iter_mut().flatten())
                    {
                        *q = transform.point([q.x, q.y, q.z]).into();
                    }
                    for q in &mut mesh.normals {
                        *q = transform.dir([q.x, q.y, q.z]).into();
                    }
                    meshes.push(mesh);
                }
            }
            let parts = meshes.iter().map(|m| (m, false)).collect::<Vec<_>>();
            let frame = e.doc.body_bounds(if e.solo && !e.has_neighbors() {
                e.doc.selected
            } else {
                None
            });
            let styles = vec![
                view::Finish {
                    base: Some([92, 170, 253, 255]),
                    ..Default::default()
                };
                parts.len()
            ];
            let img = view::scene_finished(&parts, camera, size, None, None, frame, &styles).0;
            let image = p
                .ctx()
                .load_texture("pattern-preview", img, TextureOptions::LINEAR);
            self.cache = Some(Preview { key, image });
        }
        if let Some(c) = &self.cache {
            p.image(
                c.image.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::from_white_alpha(160),
            );
        }
    }
}

fn draw_line(p: &Painter, line: &[P], xy: impl Fn(P) -> Pos2, highlight: bool) {
    if line.len() < 2 {
        return;
    }
    let v = line.iter().copied().map(xy).collect::<Vec<_>>();
    p.add(Shape::line(v.clone(), Stroke::new(5., Color32::WHITE)));
    p.add(Shape::line(
        v,
        Stroke::new(
            2.8,
            if highlight {
                Color32::from_rgb(0, 177, 229)
            } else {
                p.colors().accent
            },
        ),
    ));
}

fn axis_line(p: &Painter, g: &Guide, xy: impl Fn(P) -> Pos2, proj: Projection, hover: bool) {
    let s = 92. / proj.scale.max(1e-5) as f64;
    p.extend(Shape::dashed_line(
        &[xy(add(g.origin, g.dir, -s)), xy(add(g.origin, g.dir, s))],
        Stroke::new(
            2.,
            if hover {
                p.colors().accent
            } else {
                Color32::from_rgb(227, 139, 27)
            },
        ),
        6.,
        4.,
    ));
    p.circle(xy(g.origin), 4., p.colors().accent, Stroke::new(1.5, WHITE));
}

// The small orientation triad stays reachable when the model origin is offscreen.
fn compass_axis(e: &Editor, p: &Painter, r: Rect, pt: Pos2) -> Option<Guide> {
    if !e.nav.compass {
        return None;
    }
    let c = r.left_bottom() + vec2(60., -60.);
    let mut best = 9.;
    let mut choice = None;
    for (j, a) in XYZ.iter().enumerate() {
        let [u, v, _] = e.camera.project(a.map(|x| x as f32));
        let d = vec2(u, v);
        if d.length() < 0.05 {
            continue;
        }
        let dist = segment(pt, c + d * 10., c + d * 48.);
        if dist < best {
            best = dist;
            choice = Some((j, d));
        }
    }
    let (j, d) = choice?;
    p.line_segment(
        [c, c + d * 36.],
        Stroke::new(6., Color32::from_rgb(141, 217, 255)),
    );
    Some(Guide::axis(j))
}
fn base_axes(p: &Painter, e: &Editor, r: Rect, proj: Projection, q: Option<Pos2>) -> Option<Guide> {
    let (o, b) = e.doc.local_frame();
    let a = screen(o, proj, r);
    let mut hit = None;
    let mut best = 8.;
    for (j, dir) in b.into_iter().enumerate() {
        let projected = screen(add(o, dir, 1.), proj, r) - a;
        if projected.length() < 0.01 {
            continue;
        }
        let dir2 = projected.normalized();
        let end = a + dir2 * 96.;
        let name = ["X", "Y", "Z"][j];
        let hover = q.is_some_and(|q| {
            let d = segment(q, a + dir2 * 12., end).min(q.distance(end + dir2 * 12.) * 0.5);
            if d < best {
                best = d;
                true
            } else {
                false
            }
        });
        if hover {
            hit = Some(Guide {
                binding: Some(Binding::frame(j)),
                title: name.into(),
                origin: o,
                dir,
                line: vec![],
                circle: None,
            });
        }
        let color = if hover {
            p.colors().accent
        } else {
            [
                Color32::from_rgb(218, 65, 84),
                Color32::from_rgb(0, 150, 108),
                Color32::from_rgb(54, 114, 221),
            ][j]
        };
        p.line_segment([a, end], Stroke::new(4.5, WHITE));
        p.line_segment([a, end], Stroke::new(if hover { 3.5 } else { 2. }, color));
        p.circle_filled(end + dir2 * 11., 10., WHITE);
        p.text(
            end + dir2 * 11.,
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(14.),
            color,
        );
    }
    hit
}

impl Form {
    fn quantity_grip(&mut self, ui: &Ui, res: &Response, i: usize, at: Pos2, dir: Vec2) -> bool {
        let p = ui.painter_at(res.rect);
        let hit = !self.dimension.dragging()
            && !self.pattern.second.dragging()
            && self.pattern.quantity.is_none_or(|(j, ..)| j == i)
            && res
                .hover_pos()
                .is_some_and(|q| Rect::from_center_size(at, vec2(36., 24.)).contains(q));
        let n = if i == 0 {
            &mut self.count
        } else {
            &mut self.count_y
        };
        if hit
            && ui.input(|s| s.pointer.primary_pressed())
            && let Some(q) = res.hover_pos()
        {
            self.pattern.quantity = Some((i, q, dir, *n));
        }
        let mut active = hit;
        if let Some((id, q, d, first)) = self.pattern.quantity
            && id == i
        {
            active = true;
            if let Some(mouse) = ui.input(|s| s.pointer.interact_pos()) {
                let delta = ((mouse - q).dot(d) / 18.).round() as i32;
                *n = (first as i32 + delta).clamp(if i == 0 { 2 } else { 1 }, 100) as usize;
            }
            if !ui.input(|s| s.pointer.primary_down()) {
                self.pattern.quantity = None;
            }
        }
        if active {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        let rect = Rect::from_center_size(at, vec2(36., 23.));
        p.rect(
            rect,
            5.,
            if active { BLUE } else { WHITE },
            Stroke::new(1.5, ui.colors().accent),
            StrokeKind::Inside,
        );
        p.text(
            at,
            Align2::CENTER_CENTER,
            format!("×{n}"),
            FontId::proportional(13.),
            if active { WHITE } else { ui.colors().accent },
        );
        active
    }
    fn grips(&mut self, ui: &mut Ui, res: &Response, proj: Projection, center: P) -> bool {
        let r = res.rect;
        let xy = |q| screen(q, proj, r);
        let mut captured = false;
        let angular = self.key == "radial";
        let path = self.key == "pattern.path";
        let anchor = if angular {
            let o = self.axis_origin();
            let d = self.direction(0);
            let pivot = add(o, d, dot(d, add(center, o, -1.)));
            axis_line(
                &ui.painter_at(r),
                &Guide {
                    binding: None,
                    title: String::new(),
                    origin: pivot,
                    dir: d,
                    line: vec![],
                    circle: None,
                },
                xy,
                proj,
                false,
            );
            pivot
        } else {
            center
        };
        let mut c = xy(anchor);
        let mut tangent = None;
        if path && let Some(route) = &self.pattern.route {
            let start = route.at(self.pattern.start).t;
            let q = xy(start);
            let p = ui.painter_at(r);
            let hot = res.hover_pos().is_some_and(|pos| pos.distance(q) < 10.);
            p.circle(q, 7., if hot { ui.colors().accent } else { WHITE }, Stroke::new(2., ui.colors().accent));
            if hot && ui.input(|s| s.pointer.primary_pressed()) {
                self.pattern.moving_start = true;
            }
            if self.pattern.moving_start {
                if let Some(pos) = ui.input(|s| s.pointer.interact_pos()) {
                    let mut best = f32::INFINITY;
                    for pair in route.samples.windows(2) {
                        let [(d0, a, _), (d1, b, _)] = [pair[0], pair[1]];
                        let line = xy(b) - xy(a);
                        let t =
                            ((pos - xy(a)).dot(line) / line.length_sq().max(1e-8)).clamp(0., 1.);
                        let dist = pos.distance(xy(a) + line * t);
                        if dist < best {
                            best = dist;
                            self.pattern.start =
                                d0 + (d1 - d0) * proj.world_fraction(a, b, t as f64);
                        }
                    }
                    let lim =
                        route.available(self.pattern.start, self.v[0] < 0., self.pattern.both[0]);
                    let cap = if self.pattern.extent {
                        lim
                    } else {
                        lim / (self.count - 1) as f64
                    };
                    self.v[0] = self.v[0].clamp(-cap, cap);
                }
                self.pattern.moving_start = ui.input(|s| s.pointer.primary_down());
                return true;
            }
            let advance = route.length * 0.001;
            let d = unit(add(
                route.at(self.pattern.start + advance).t,
                route.at(self.pattern.start - advance).t,
                -1.,
            ))
            .unwrap_or(XYZ[0]);
            tangent = Some(xy(add(start, d, 1.)) - q);
            c = q;
        }
        let margin = if angular { 88. } else { 78. };
        if r.width() > margin * 2. && r.height() > margin * 2. {
            let grip = r.shrink(margin).clamp(c);
            if grip.distance(c) > 2. {
                ui.painter_at(r)
                    .line_segment([c, grip], Stroke::new(1., ui.colors().accent));
            }
            c = grip;
        }
        let mut previous = None;
        for i in 0..if self.key == "array" { 2 } else { 1 } {
            let mut axis =
                tangent.unwrap_or_else(|| xy(add(center, self.direction(i), 1.)) - xy(center));
            if axis.length() < 0.02 {
                axis = vec2(0., -1.);
            }
            let dir = axis.normalized();
            let offset = if previous.is_some_and(|v: Vec2| v.dot(dir) > 0.8) {
                vec2(-dir.y, dir.x) * 55.
            } else {
                Vec2::ZERO
            };
            let origin = c + offset;
            previous = Some(dir);
            let side = vec2(-dir.y, dir.x);
            let away = if self.key == "array"
                && side.dot(xy(add(center, self.direction(1 - i), 1.)) - xy(center)) > 0.
            {
                -1.
            } else {
                1.
            };
            let at = if angular {
                c + vec2(0., -32.)
            } else {
                origin + dir * 37. + side * (away * 30.)
            };
            let on_quantity =
                self.quantity_grip(ui, res, i, at, if angular { Vec2::X } else { dir });
            captured |= on_quantity;
            if self.pattern.quantity.is_some() {
                continue;
            }
            let handle = if i == 0 {
                &mut self.dimension
            } else {
                &mut self.pattern.second
            };
            let before = self.v[i];
            let used = ui
                .push_id(("pattern-size", i), |ui| {
                    handle.show(
                        ui,
                        res,
                        origin,
                        axis,
                        &mut self.v[i],
                        if angular { "°" } else { "мм" },
                        if angular { -360. ..=360. } else { -1e6..=1e6 },
                    )
                })
                .inner;
            if i == 1 && before != self.v[i] {
                self.count_y = self.count_y.max(2);
            }
            captured |= used;
        }
        captured
    }
}

impl Form {
    pub(in super::super) fn pattern_overlay(
        &mut self,
        e: &mut Editor,
        ui: &mut Ui,
        res: &Response,
        p: &Painter,
        fit: bool,
        proj: Projection,
    ) {
        let mut ids = self.pattern.sources(e);
        let r = res.rect;
        let xy = |q| screen(q, proj, r);
        let mut captured = false;
        let old = (self.v, self.count, self.count_y, self.pattern.start);
        let corners = box_points(e, &ids);
        let center = corners.map(|a| add(a[0], add(a[7], a[0], -1.), 0.5));
        if ids.is_empty() {
            self.pattern.pick = Pick::Bodies;
        }
        if let (Some(q), Some(mid)) = (corners, center)
            && self.pattern.confirmed
        {
            let mut checks = Vec::new();
            if let Ok(poses) = self.placements(&e.doc, ids.len()) {
                if self.pattern.fit && !fit {
                    self.pattern.fit = false;
                    self.pattern
                        .saved_view
                        .get_or_insert((e.camera.pan, e.camera.zoom));
                    fit_scene(e, r, proj, &q, &poses);
                    ui.ctx().request_repaint();
                    return;
                }
                let moving = fit || self.dimension.dragging() || self.pattern.dragging();
                let cells = self.layout().cells().zip(poses);
                let mut visible = Vec::new();
                for (cell, pose) in cells {
                    if self.pattern.show_checks && self.pattern.pick == Pick::Ready && !fit {
                        checks.push((cell, xy(pose.point(mid))));
                    }
                    if !self.pattern.excluded.contains(&cell) {
                        visible.push(pose);
                    }
                }
                self.pattern
                    .paint_copies(e, p, r, proj, &ids, visible, moving);
            }
            for g in self.pattern.refs.iter().flatten() {
                draw_line(p, &g.line, xy, false);
            }
            if !checks.is_empty() {
                captured = self.paint_checks(ui, res, checks);
            }
            if self.pattern.pick == Pick::Ready && !fit && !self.pattern.show_checks {
                captured = self.grips(ui, res, proj, mid);
            }
        }
        if old != (self.v, self.count, self.count_y, self.pattern.start) {
            self.error.clear();
            ui.ctx().request_repaint();
        }
        if fit || captured {
            return;
        }
        let hover = res.hover_pos();
        let additive = ui.input(|s| s.modifiers.command || s.modifiers.ctrl);
        if let Pick::Axis(i) = self.pattern.pick
            && !additive
            && !ids.is_empty()
        {
            let path = self.key == "pattern.path";
            let origin = if path {
                None
            } else {
                base_axes(p, e, r, proj, hover)
            };
            let Some(pt) = hover else { return };
            let triad = if path {
                None
            } else {
                compass_axis(e, p, r, pt)
            };
            let g = triad
                .or_else(|| pick::find(e, r, proj, pt, path, &self.pattern))
                .or(origin);
            if let Some(g) = g {
                draw_line(p, &g.line, xy, true);
                if !path {
                    axis_line(p, &g, xy, proj, true);
                }
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if res.clicked() {
                    if let Err(err) = self.choose_guide(i, g, center) {
                        self.error = err.to_string();
                    }
                    ui.ctx().request_repaint();
                }
            } else if res.clicked() {
                self.error = if path {
                    "Укажите ребро или линию эскиза"
                } else {
                    "Укажите ось, прямое или круглое ребро"
                }
                .into();
            }
            return;
        }
        if self.pattern.pick == Pick::Ready && !additive {
            return;
        }
        if let Some(pt) = hover
            && let Ok(v) = e.hits_at(r, pt)
            && let Some(h) = v
                .iter()
                .find(|h| !h.is_cut() && self.pattern.eligible(e, h.body))
        {
            // Body selection highlights the complete silhouette, never a single face.
            let mesh = &e.doc.parts[h.body].mesh;
            for (i, line) in mesh.edges.iter().enumerate() {
                if mesh.seams.get(i) == Some(&true) {
                    continue;
                }
                let points = line.iter().map(|q| xy([q.x, q.y, q.z])).collect::<Vec<_>>();
                if points.len() > 1 {
                    p.add(Shape::line(
                        points,
                        Stroke::new(1.7, Color32::from_rgb(0, 164, 235)),
                    ));
                }
            }
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if res.clicked() {
                if ids.contains(&h.body) {
                    ids.retain(|i| *i != h.body);
                } else {
                    ids.push(h.body);
                }
                self.pattern.pick = if ids.is_empty() {
                    Pick::Bodies
                } else if self.pattern.confirmed {
                    Pick::Ready
                } else {
                    Pick::Axis(0)
                };
                e.pick_group(ids);
                self.error.clear();
                ui.ctx().request_repaint();
            }
        }
    }
}
