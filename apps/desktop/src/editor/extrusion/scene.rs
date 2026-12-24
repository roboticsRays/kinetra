use super::*;
pub(super) fn bounds(doc: &Document, paths: &[Vec<Vec<Pt>>], frame: Frame) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    let mut add = |q: V3| {
        for k in 0..3 {
            lo[k] = lo[k].min(q[k] as f32);
            hi[k] = hi[k].max(q[k] as f32);
        }
    };
    for p in paths.iter().flatten().flatten() {
        add(point(frame, p[0], p[1], 0.));
    }
    for (i, p) in doc.parts.iter().enumerate() {
        if !doc.hidden.contains(&i) {
            for q in &p.mesh.positions {
                add([q.x, q.y, q.z]);
            }
        }
    }
    if !lo[0].is_finite() {
        return ([-10.; 3], [10.; 3]);
    }
    (lo, hi)
}
pub(in crate::editor) fn tint(p: &Painter, r: Rect, loops: &[Vec<Pos2>], color: Color32) {
    let mut bbox = Rect::NOTHING;
    for q in loops.iter().flatten() {
        bbox.extend_with(*q);
    }
    let area = bbox.intersect(r);
    let mut y = area.top();
    let mut hits = vec![];
    let mut mesh = epaint::Mesh::default();
    while y < area.bottom() {
        hits.clear();
        for path in loops {
            for edge in path.windows(2) {
                let (a, b) = (edge[0], edge[1]);
                if (a.y > y) != (b.y > y) {
                    hits.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
                }
            }
        }
        hits.sort_by(f32::total_cmp);
        for span in hits.chunks_exact(2) {
            let a = pos2(span[0], y);
            let b = pos2(span[1], y + 1.);
            mesh.add_colored_rect(Rect::from_min_max(a, b), color);
        }
        y += 1.;
    }
    if !mesh.is_empty() {
        p.add(Shape::mesh(mesh));
    }
}
impl Command {
    // Use the camera at the time of the click, before opening the extrusion panel changes the fit.
    fn profile_at(&self, projection: &view::Projection, pixel: [f32; 2], offset: f64) -> Option<usize> {
        let b = self.source.book.as_ref()?;
        let frame = self.frame;
        let (eye, ray) = projection.ray(pixel);
        let denom = dot(ray, frame[2]);
        if denom.abs() < 1e-7 {
            return None;
        }
        let t = (dot(minus(frame[3], eye), frame[2]) + offset) / denom;
        let d = minus(std::array::from_fn(|i| eye[i] + ray[i] * t), frame[3]);
        let [ox, oy] = b.placed([0., 0.]);
        let [ux, uy] = b.placed([1., 0.]);
        let [vx, vy] = b.placed([0., 1.]);
        let x = dot(d, frame[0]) - ox;
        let y = dot(d, frame[1]) - oy;
        let q = cad_values::Vec2::new(
            x * (ux - ox) + y * (uy - oy),
            x * (vx - ox) + y * (vy - oy),
        );
        sketch::profile_at_point(&self.profiles, q)
    }
    pub(in crate::editor) fn select_at(&mut self, projection: &view::Projection, pixel: [f32; 2]) {
        if let Some(i) = self.profile_at(projection, pixel, self.source.offset) {
            self.toggle(i);
        }
    }
    pub(super) fn pick_surface(
        &mut self,
        doc: &Document,
        projection: &view::Projection,
        style: view::Style,
        pixel: [f32; 2],
    ) -> Result<()> {
        let hit = doc
            .projected_hits(projection, style, pixel, |i| !doc.hidden.contains(&i))?
            .into_iter()
            .next()
            .ok_or("Выберите видимую грань тела")?;
        if hit.is_cut() {
            return Err("Сечение не является гранью тела. Выберите поверхность модели".into());
        }
        match self.pick {
            Pick::End(side) => self.face_pick_at(doc, hit.body, hit.id, side, Some(hit.point))?,
            Pick::Target => {
                if self.targets.is_empty() {
                    self.input.target = Some(hit.body);
                    self.input.automatic = false;
                } else if self.targets.contains(&hit.body) {
                    let checked = self.includes(doc, hit.body);
                    self.input.set_included(doc, hit.body, !checked);
                } else {
                    return Err("Выберите тело из списка операции".into());
                }
                self.pick = Pick::Contours;
            }
            Pick::Contours | Pick::Axis => {}
        }
        Ok(())
    }
}
impl Editor {
    pub(in crate::editor) fn pull_scene(
        &mut self,
        ui: &mut Ui,
        painter: &Painter,
        r: Rect,
        res: &Response,
    ) {
        let Some(cmd) = &mut self.pull else { return };
        if r.width() < 1. || r.height() < 1. {
            return;
        }
        cmd.ensure_axes(&self.doc);
        let contours = cmd.pick == Pick::Contours;
        let orbit = cmd.orbit().filter(|_| contours);
        let preview = contours && cmd.show_preview && !cmd.delay.pending() && cmd.preview.is_some();
        let shown = if preview {
            cmd.preview.as_ref().unwrap_or(&self.doc)
        } else {
            &self.doc
        };
        let indices = (0..shown.parts.len())
            .filter(|i| !shown.hidden.contains(i))
            .collect::<Vec<_>>();
        let (mut lo, mut hi) = cmd.bounds;
        if let Some(orbit) = &orbit {
            orbit.extend(&mut lo, &mut hi);
        } else if preview
            && let Some(part) = cmd
                .preview
                .as_ref()
                .and_then(|d| d.selected.map(|i| &d.parts[i]))
        {
            for q in &part.mesh.positions {
                for (i, x) in [q.x as f32, q.y as f32, q.z as f32].into_iter().enumerate() {
                    lo[i] = lo[i].min(x);
                    hi[i] = hi[i].max(x);
                }
            }
        }
        if let Some(grip) = &cmd.grip {
            (lo, hi) = grip.bounds;
        }
        let mut cam = self.camera;
        if (contours || cmd.pick == Pick::Axis) && !cmd.faces_only && !cmd.using_faces() {
            cam.zoom *= 1.32;
        }
        let projection = crate::view::Projection::new(cam, [r.width(), r.height()], lo, hi);
        let frame = cmd.frame;
        let screen = |xy: Pt| {
            let world = point(frame, xy[0], xy[1], 0.);
            let [x, y, _] = projection.point(world.map(|x| x as f32));
            r.min + vec2(x, y)
        };
        let (size, cam) = preview_frame(
            ui,
            r,
            self.nav.fast,
            cam,
            self.nav.motion_until,
            cmd.dragging(),
        );
        if !indices.is_empty() {
            if cmd
                .render
                .as_ref()
                .is_none_or(|(c, s, f, _)| *c != cam || *s != size || *f != preview)
            {
                let items = indices
                    .iter()
                    .map(|&i| {
                        let highlighted = if preview && cmd.input.mode == Mode::Cut {
                            cmd.targets.contains(&i) && cmd.includes(shown, i)
                        } else {
                            Some(i) == shown.selected
                        };
                        (&shown.parts[i].mesh, highlighted)
                    })
                    .collect::<Vec<_>>();
                let (mut img, hits) =
                    view::scene_framed(&items, cam, size, None, None, Some((lo, hi)));
                if preview && !cmd.input.mode.boolean() {
                    for (color, &(idx, _)) in img.pixels.iter_mut().zip(&hits) {
                        if let Some(&i) = indices.get(idx as usize)
                            && Some(i) == shown.selected
                        {
                            let [red, green, blue, _] = color.to_array();
                            if [red, green, blue] != [59, 85, 121] && blue > 80 {
                                // Keep the grid visible through the preview while preserving
                                // the kernel's silhouette, face boundaries and lighting.
                                let light = (blue as f32 / 255.).clamp(0., 1.);
                                let c = |v: f32| ((v * 0.67 + light * 82.) * 0.68) as u8;
                                *color = Color32::from_rgba_premultiplied(
                                    c(145.),
                                    c(184.),
                                    c(224.),
                                    173,
                                );
                            }
                        }
                    }
                }
                cmd.render = Some((
                    cam,
                    size,
                    preview,
                    ui.ctx()
                        .load_texture("extrude-view", img, TextureOptions::LINEAR),
                ));
            }
            if let Some((_, _, _, tex)) = &cmd.render {
                painter.image(
                    tex.id(),
                    r,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            }
        }
        let mut hover = None;
        if contours {
            let faces = cmd.using_faces();
            let show_sketch = !cmd.faces_only || faces || cmd.is_revolve();
            let pos = res.hover_pos().filter(|_| !cmd.dragging());
            if show_sketch && let Some(pos) = pos {
                hover = cmd.profile_at(&projection, (pos - r.min).into(), 0.);
            }
            // Ray-cast in the pull camera, not the normal viewport. A selected
            // face's profile remains clickable on top of its preview.
            if let Some(pos) = pos
                && hover.is_none()
                && !cmd.is_revolve()
                && cmd.edit.is_none()
                && (faces || cmd.input.selected.is_empty() || cmd.faces_only)
                && let Ok(hits) =
                    self.doc
                        .projected_hits(&projection, cam.style, (pos - r.min).into(), |i| {
                            !self.doc.hidden.contains(&i)
                        })
                && let Some(hit) = hits.first().filter(|h| !h.is_cut())
            {
                let flat = self.doc.parts[hit.body]
                    .pick_geometry()
                    .is_ok_and(|b| b.planar_face(hit.id as usize).is_some());
                if flat {
                    self.doc.preview_projected_hit(res, *hit, projection);
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                } else {
                    ui.ctx().set_cursor_icon(CursorIcon::NotAllowed);
                }
                if res.clicked() {
                    let result = cmd.select_face(&self.doc, hit.body, hit.id);
                    cmd.pick_message = result.err().map(|err| err.to_string()).unwrap_or_default();
                    self.message = cmd.pick_message.clone();
                    ui.ctx().request_repaint();
                    return;
                }
            }
            if let Some(i) = hover {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if res.clicked() {
                    cmd.pick_message.clear();
                    self.message.clear();
                    cmd.toggle(i);
                    ui.ctx().request_repaint();
                }
            }
        } else if cmd.pick != Pick::Axis
            && res.clicked()
            && let Some(pos) = res.interact_pointer_pos()
        {
            self.message = cmd
                .pick_surface(&self.doc, &projection, cam.style, (pos - r.min).into())
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            ui.ctx().request_repaint();
        }
        for (i, area) in cmd.paths.iter().enumerate() {
            if cmd.faces_only && !cmd.using_faces() {
                continue;
            }
            let selected = cmd.input.selected.contains(&i);
            let hot = hover == Some(i);
            let rings: Vec<Vec<_>> = area
                .iter()
                .map(|path| path.iter().copied().map(screen).collect())
                .collect();
            let color = if hot {
                Color32::from_rgb(241, 140, 21)
            } else if selected {
                ui.colors().accent
            } else {
                ui.colors().accent
            };
            if contours && (selected || hot) {
                tint(
                    painter,
                    r,
                    &rings,
                    color.linear_multiply(if selected { 0.64 } else { 0.25 }),
                );
            }
            for path in rings {
                painter.add(Shape::line(
                    path,
                    Stroke::new(if selected || hot { 2.8 } else { 1.4 }, color),
                ));
            }
        }
        #[cfg(test)]
        {
            cmd.handle_positions = [None; 2];
        }
        // Zero depth, a temporary invalid cut, or passing through an edge
        // must never drop the captured handle mid-drag.
        if cmd.delay.pending() && cmd.show_preview {
            cmd.sweep_outline(painter, r, projection, orbit.as_ref());
        }
        if cmd.pick == Pick::Axis {
            cmd.pick_axis(ui, painter, res, |q| {
                let [x, y, _] = projection.point(q.map(|v| v as f32));
                r.min + vec2(x, y)
            });
        } else if let Some(orbit) = &orbit {
            cmd.turn_handle(ui, painter, r, projection, orbit);
        } else if !cmd.is_revolve()
            && contours
            && cmd.show_preview
            && !cmd.input.selected.is_empty()
        {
            cmd.manipulators(ui, painter, r, projection, (lo, hi));
        } else {
            cmd.grip = None;
        }
        if contours && !cmd.input.selected.is_empty() {
            return;
        }
        let label: String = match cmd.pick {
            Pick::Axis => "Выберите прямое ребро или ось в плоскости эскиза".into(),
            Pick::Target => "Укажите целевое тело".to_owned(),
            Pick::End(_) => "Выберите плоскую грань окончания".to_owned(),
            Pick::Contours
                if !cmd.is_revolve() && cmd.edit.is_none() && !self.doc.parts.is_empty() =>
            {
                if cmd.faces_only || cmd.using_faces() {
                    "Выберите плоскую грань".into()
                } else {
                    "Выберите контур эскиза или плоскую грань".into()
                }
            }
            Pick::Contours if cmd.profiles.is_empty() => "Нет замкнутых областей".into(),
            Pick::Contours if cmd.input.selected.is_empty() => "Выберите замкнутые области".into(),
            _ => return,
        };
        painter.text(
            r.center_bottom() - vec2(0., 22.),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(15.),
            ui.colors().ink,
        );
    }
}

// Keep the projection fixed from press to release. Re-fitting the changing body on
// every pointer move makes the handle run away from the mouse.
pub(super) struct Grip {
    bounds: ([f32; 3], [f32; 3]),
    side: usize,
    press: Pos2,
    initial: f64,
    reverse_at_press: bool,
    // Handle centre measured from the projected start plane, in pixels.
    center_at_press: f32,
    padding: f32,
    screen_axis: Vec2,
    // Projected distance for an object displacement t is axis * t / (1 - slope*t).
    slope: f64,
}
impl Grip {
    fn moved(&self, at: Pos2) -> f64 {
        let delta = (at - self.press).dot(self.screen_axis.normalized());
        // Near zero the arrow centre is placed twice as far out as the end.
        // Invert this mapping so it stays under the pointer across the flip.
        let end = |center: f32| center - (center * 0.5).clamp(-self.padding, self.padding);
        let pixels = end(self.center_at_press + delta) - end(self.center_at_press);
        let d = (pixels / self.screen_axis.length()) as f64;
        let moved = self.initial + d / (1. + self.slope * d).max(0.01);
        // Keep the basis frozen even when the displayed arrow changes sign.
        (if self.reverse_at_press { -moved } else { moved }).clamp(-100000., 100000.)
    }
}
pub(super) fn arrow(p: &Painter, base: Pos2, axis: Vec2, size: f32, hot: bool) {
    let dir = axis.normalized();
    let n = vec2(-dir.y, dir.x);
    let at = |x: f32, y: f32| base + (dir * x + n * y) * size;
    let color = if hot {
        Color32::from_rgb(0, 83, 196)
    } else {
        p.colors().accent
    };
    let pts = vec![
        at(0., -0.14),
        at(0.53, -0.14),
        at(0.53, -0.38),
        at(1., 0.),
        at(0.53, 0.38),
        at(0.53, 0.14),
        at(0., 0.14),
    ];
    p.add(Shape::closed_line(pts.clone(), Stroke::new(5.5, WHITE)));
    p.add(Shape::convex_polygon(
        vec![pts[0], pts[1], pts[5], pts[6]],
        color,
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![pts[2], pts[3], pts[4]],
        color,
        Stroke::NONE,
    ));
    p.add(Shape::closed_line(
        pts,
        Stroke::new(1.3, Color32::from_rgb(0, 70, 173)),
    ));
    p.line_segment(
        [at(0.61, -0.23), at(0.88, 0.)],
        Stroke::new(1.5, Color32::from_rgb(136, 220, 255)),
    );
}
impl Command {
    pub(in crate::editor) fn dragging(&self) -> bool {
        self.grip.is_some() || self.spin.grip.is_some()
    }
    // During a drag, draw the moving profiles and their generators over the
    // unmodified stock. No proxy mesh enters the history or intersection tests.
    fn sweep_outline(
        &self,
        painter: &Painter,
        r: Rect,
        proj: view::Projection,
        orbit: Option<&revolution::Orbit>,
    ) {
        let params = &self.input.params;
        let angle = params.angle().unwrap_or_default();
        let steps = if orbit.is_some() {
            (angle.abs() / 12.).ceil().clamp(1., 30.) as usize
        } else {
            1
        };
        let poses = (0..=steps)
            .map(|k| orbit.map(|o| o.turn_pose(angle * k as f64 / steps as f64)))
            .collect::<Vec<_>>();
        let screen = |xy: Pt, k: usize| {
            let world = if let Some(pose) = poses[k] {
                pose.point(point(self.frame, xy[0], xy[1], 0.))
            } else {
                let z = match params.direction {
                    Direction::Symmetric => {
                        params.start + (if k == 0 { -0.5 } else { 0.5 }) * params.distance[0]
                    }
                    Direction::Two => params.end(1 - k, xy),
                    Direction::One if k == 0 => params.start,
                    _ => params.end(0, xy),
                };
                point(self.frame, xy[0], xy[1], z)
            };
            let [x, y, _] = proj.point(world.map(|v| v as f32));
            r.min + vec2(x, y)
        };
        let mut sides = epaint::Mesh::default();
        for &idx in &self.input.selected {
            for path in &self.paths[idx] {
                let stride = path.len().div_ceil(480).max(1);
                let mut contour = path.iter().copied().step_by(stride).collect::<Vec<_>>();
                if contour.last() != path.last()
                    && let Some(&v) = path.last()
                {
                    contour.push(v);
                }
                if contour.len() < 2 {
                    continue;
                }
                let lines = contour.len().div_ceil(8).max(1);
                for k in 0..=steps {
                    let end = k == 0 || k == steps;
                    let outline = contour.iter().map(|&xy| screen(xy, k)).collect::<Vec<_>>();
                    if end {
                        painter.add(Shape::line(outline.clone(), Stroke::new(1.7, BLUE)));
                    }
                    let base = sides.vertices.len() as u32;
                    for (i, &p) in outline.iter().enumerate() {
                        sides.colored_vertex(p, Color32::from_rgba_unmultiplied(35, 128, 245, 32));
                        if k > 0 && i > 0 {
                            let q = base + i as u32;
                            let prev = q - contour.len() as u32;
                            sides.add_triangle(prev - 1, prev, q);
                            sides.add_triangle(prev - 1, q, q - 1);
                        }
                    }
                }
                for &xy in contour.iter().step_by(lines) {
                    painter.add(Shape::line(
                        (0..=steps).map(|k| screen(xy, k)).collect(),
                        Stroke::new(1.2, BLUE),
                    ));
                }
            }
        }
        painter.add(Shape::mesh(sides));
    }
    fn manipulators(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        r: Rect,
        proj: view::Projection,
        bounds: ([f32; 3], [f32; 3]),
    ) {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        let mut hull = Rect::NOTHING;
        let frame = self.frame;
        let project = |xy: Pt, z: f64| {
            let [x, y, _] = proj.point(point(frame, xy[0], xy[1], z).map(|v| v as f32));
            r.min + vec2(x, y)
        };
        let mut params = self.input.params.clone();
        if !self.delay.pending() && let Some(next) = &self.preview
            && let Some(part) = next.selected.map(|i| &next.parts[i])
        {
            let actual = if self.input.mode.boolean() {
                let features = &part.spec.features;
                next.selected
                    .and_then(|i| self.edited_slots.get(&i))
                    .and_then(|&k| features.get(k))
                    .or_else(|| features.last())
                    .and_then(|f| f.pull.as_ref())
            } else {
                part.spec.pull.as_ref()
            };
            if let Some(a) = actual {
                params = a.clone();
            }
        }
        for &idx in &self.input.selected {
            for &xy in &self.paths[idx][0] {
                for j in 0..2 {
                    min[j] = min[j].min(xy[j]);
                    max[j] = max[j].max(xy[j]);
                }
                hull.extend_with(project(xy, params.start));
            }
        }
        if !hull.is_finite() {
            return;
        }
        let xy = std::array::from_fn(|j| (min[j] + max[j]) * 0.5);
        let origin = project(xy, params.start);
        let symmetric = params.direction == Direction::Symmetric;
        let factor = if symmetric { 0.5 } else { 1. };
        let count = if params.direction == Direction::One {
            1
        } else {
            2
        };
        p.circle(origin, 4.4, BLUE, Stroke::new(2., WHITE));
        let short = r.height() < 480. || r.width() < 500.;
        let size = if short { 27. } else { 39. };
        let mut changed = false;
        for side in 0..count {
            let i = if symmetric { 0 } else { side };
            let sign = params.sign(side);
            let z = if symmetric {
                params.start + sign * params.distance[0] * 0.5
            } else {
                params.end(i, xy)
            };
            let end = project(xy, z);
            let delta = end - origin;
            let delta = if delta.length() < 0.001 {
                project(xy, params.start + sign) - origin
            } else {
                delta
            };
            let edge_on = delta.length() < 0.02 * (z - params.start).abs() as f32 * proj.scale
                || delta.length() < 0.001;
            let axis = if edge_on {
                vec2(0., -sign as f32)
            } else {
                delta.normalized()
            };
            let end = if edge_on { origin + axis * 16. } else { end };
            p.line_segment([origin, end], Stroke::new(2.6, WHITE));
            p.extend(Shape::dashed_line(
                &[origin, end],
                Stroke::new(1.45, BLUE),
                7.,
                4.,
            ));
            if params.limits[i].is_some()
                || (i == 0 && !self.input.expressions[0].trim().is_empty())
            {
                p.circle(end, 4., WHITE, Stroke::new(1.8, BLUE));
                continue;
            }
            let pad = size * 0.52;
            let continuous = params.direction == Direction::One && !edge_on;
            let extension = if continuous {
                end.distance(origin).min(pad)
            } else {
                pad
            };
            let center = end + axis * extension;
            #[cfg(test)]
            {
                self.handle_positions[side] = Some(center);
            }
            let handle = ui.interact(
                Rect::from_center_size(center, Vec2::splat(size + 6.)).intersect(r),
                ui.id().with(("extrusion-arrow", side)),
                Sense::click_and_drag(),
            );
            let hot = handle.hovered() || handle.dragged();
            if hot {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
            if params.direction == Direction::One && !handle.dragged() {
                handle
                    .clone()
                    .on_hover_text("Тяните через плоскость начала, чтобы изменить направление");
            }
            arrow(p, center - axis * pad, axis, size, hot);
            if handle.drag_started_by(PointerButton::Primary)
                && let Some(press) = ui.input(|s| s.pointer.press_origin())
            {
                // Two local samples recover the perspective divisor as well as px/mm.
                let step = (1. / proj.scale.max(1e-6) as f64).max(0.001);
                let plus =
                    (project(xy, z + sign * factor * step) - project(xy, z)).dot(axis) as f64;
                let minus =
                    (project(xy, z) - project(xy, z - sign * factor * step)).dot(axis) as f64;
                let (speed, slope) = if !edge_on && plus > 0.005 && minus > 0.005 {
                    (
                        2. * plus * minus / ((plus + minus) * step),
                        (plus - minus) / ((plus + minus) * step),
                    )
                } else {
                    (proj.scale as f64 * factor, 0.)
                };
                self.grip = Some(Grip {
                    bounds,
                    side,
                    press,
                    initial: params.distance[i],
                    reverse_at_press: params.direction == Direction::One && params.reverse,
                    center_at_press: center.distance(origin),
                    padding: if continuous { pad } else { 0. },
                    screen_axis: axis * speed as f32,
                    slope,
                });
            }
            if let Some(g) = self.grip.as_ref().filter(|g| g.side == side)
                && let Some(at) = ui.input(|s| s.pointer.interact_pos())
            {
                let quantum = if ui.input(|s| s.modifiers.shift) {
                    0.01
                } else {
                    0.1
                };
                let mut distance = (g.moved(at) / quantum).round() * quantum;
                if params.direction != Direction::One {
                    distance = distance.max(0.001);
                }
                if self.input.params.displayed_distance(i) != distance {
                    self.input.params.set_distance(i, distance);
                    changed = true;
                }
            }
            if symmetric && side == 1 {
                continue;
            }
            if r.width() < 170. || r.height() < 155. {
                continue;
            }
            let mut n = vec2(-axis.y, axis.x);
            if n.x < 0. {
                n = -n;
            }
            if side == 1 {
                n = -n;
            }
            let start = if symmetric {
                project(xy, params.start - sign * params.distance[0] * 0.5)
            } else {
                origin
            };
            let half = 0.5 * (hull.width() * n.x.abs() + hull.height() * n.y.abs());
            let offset = if edge_on {
                62.
            } else {
                half + if short { 37. } else { 72. }
            };
            let anchor = start.lerp(end, 0.5) + n * offset;
            let margin = vec2(60., 23.);
            let mut at = anchor.clamp(r.min + margin, r.max - margin);
            if at.x > r.right() - 106. && at.y > r.bottom() - 223. {
                at.x = r.right() - 107.;
            }
            if at.x > r.right() - 143. && at.y < r.top() + 119. {
                at.y = r.top() + 120.;
            }
            let dim = Stroke::new(1.15, Color32::from_rgb(79, 134, 202));
            if !edge_on && at.distance(anchor) < 2. && start.distance(end) > 42. {
                let a = start + n * offset;
                let b = end + n * offset;
                for (o, dir) in [(a, axis), (b, -axis)] {
                    p.line_segment([o - n * (offset - half - 5.), o + n * 9.], dim);
                    p.add(Shape::convex_polygon(
                        vec![o, o + dir * 10. + n * 3., o + dir * 10. - n * 3.],
                        dim.color,
                        Stroke::NONE,
                    ));
                }
                p.line_segment([a, b], dim);
            }
            let rect = Rect::from_center_size(
                at,
                vec2(
                    if short { 96. } else { 111. },
                    if short { 29. } else { 35. },
                ),
            );
            let before = self.input.params.displayed_distance(i);
            let mut distance = before;
            ui.push_id(("in-place-distance", side), |ui| {
                super::panel::value_box(
                    ui,
                    rect,
                    &mut distance,
                    false,
                    params.direction != Direction::One,
                    true,
                );
            });
            if distance != before {
                self.input.params.set_distance(i, distance);
                changed = true;
            }
        }
        if self.grip.is_some() && !ui.input(|i| i.pointer.primary_down()) {
            self.grip = None;
            self.render = None;
            changed = true;
        }
        if changed {
            ui.ctx().request_repaint();
        }
    }
}
