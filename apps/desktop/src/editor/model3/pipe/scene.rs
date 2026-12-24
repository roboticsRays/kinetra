use super::*;

fn distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let v = b - a;
    let u = ((p - a).dot(v) / v.length_sq().max(1e-10)).clamp(0., 1.);
    (a + u * v).distance(p)
}

impl Editor {
    pub(in crate::editor) fn pipe_scene(
        &mut self,
        ui: &mut Ui,
        paint: &Painter,
        r: Rect,
        res: &Response,
    ) {
        let Some(panel) = self.model_tool.as_mut() else {
            return;
        };
        let Some(state) = panel.pipe.as_mut() else {
            return;
        };
        let op = &mut panel.op;
        let doc = if state.preview {
            state.trial.as_deref().unwrap_or(&self.doc)
        } else {
            &self.doc
        };
        let parts = doc
            .parts
            .iter()
            .enumerate()
            .filter(|(i, _)| !doc.hidden.contains(i))
            .map(|(_, p)| (&p.mesh, false))
            .collect::<Vec<_>>();
        let current = op.sections.first().map(|s| s.id);
        let visible = state
            .sketches
            .iter()
            .filter(|s| Some(s.id) == current || self.sketch_overlay.visible(&self.doc, s.id));
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let mut add = |q: [f32; 3]| {
            for i in 0..3 {
                lo[i] = lo[i].min(q[i]);
                hi[i] = hi[i].max(q[i]);
            }
        };
        for s in visible.clone() {
            for &q in s.lines.iter().flatten() {
                add(q);
            }
        }
        for (mesh, _) in &parts {
            for q in &mesh.positions {
                add([q.x as f32, q.y as f32, q.z as f32]);
            }
        }
        if !lo[0].is_finite() || r.width() < 2. || r.height() < 2. {
            return;
        }
        let mut cam = self.camera;
        cam.zoom *= 1.32;
        let (size, cam) = preview_frame(ui, r, self.nav.fast, cam, self.nav.motion_until, false);
        let proj = view::Projection::new(cam, r.size().into(), lo, hi);
        let screen = |q| {
            let [x, y, _] = proj.point(q);
            r.min + vec2(x, y)
        };
        if !parts.is_empty() {
            if state
                .render
                .as_ref()
                .is_none_or(|(c, s, _)| *c != cam || *s != size)
            {
                let (img, _) = view::scene_framed(&parts, cam, size, None, None, Some((lo, hi)));
                state.render = Some((
                    cam,
                    size,
                    ui.ctx()
                        .load_texture("pipe-view", img, TextureOptions::LINEAR),
                ));
            }
            if let Some((_, _, tex)) = &state.render {
                paint.image(
                    tex.id(),
                    r,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    WHITE,
                );
            }
        }

        let mut hover = None;
        let mut best = 9.;
        let mut highlight = None;
        for sk in visible {
            for (i, line) in sk.lines.iter().enumerate() {
                let points = line.iter().copied().map(screen).collect::<Vec<_>>();
                if let Some(pos) = res.hover_pos() {
                    for w in points.windows(2) {
                        let d = distance(pos, w[0], w[1]);
                        if d < best {
                            best = d;
                            hover = Some((sk.index, i));
                        }
                    }
                    if hover == Some((sk.index, i)) {
                        highlight = Some(points.clone());
                    }
                }
                let selected = Some(sk.id) == current
                    && op.args["curves"]
                        .as_array()
                        .is_some_and(|ids| ids.iter().any(|id| id == &sk.curves[i].id));
                if selected && !state.guide.is_empty() {
                    paint.extend(Shape::dashed_line(&points, Stroke::new(1.4, BLUE), 5., 5.));
                } else {
                    paint.add(Shape::line(
                        points,
                        Stroke::new(
                            2.,
                            if selected {
                                ui.colors().accent
                            } else {
                                Color32::from_rgb(66, 125, 170)
                            },
                        ),
                    ));
                }
            }
        }
        let guide = state.guide.iter().copied().map(screen).collect::<Vec<_>>();
        if let [start, .., end] = guide.as_slice() {
            paint.add(Shape::line(guide.clone(), Stroke::new(2.5, BLUE)));
            for &p in [start, end] {
                paint.circle(p, 4., WHITE, Stroke::new(2., BLUE));
            }
            if let Some(prev) = guide.iter().rev().find(|p| p.distance(*end) > 10.) {
                let dir = (*end - *prev).normalized();
                paint.arrow(*end - dir * 21., dir * 21., Stroke::new(2.5, BLUE));
            }
            if let Some(mut n) = op.args["diameter"].as_f64()
                && r.width() > 200.
                && r.height() > 110.
                && r.contains(*start)
            {
                let dim = vec2(144., 30.);
                let offset = if start.x < r.center().x {
                    -dim.x - 22.
                } else {
                    22.
                };
                let at = (*start + vec2(offset, 27.))
                    .clamp(r.min + vec2(10., 10.), r.max - dim - vec2(10., 10.));
                let field = Rect::from_min_size(at, dim);
                paint.line_segment([*start, field.clamp(*start)], Stroke::new(1., BLUE));
                let before = n;
                ui.push_id("pipe-size", |ui| {
                    settings::value_box(ui, field, &mut n, false, true, true)
                });
                if before != n {
                    op.args["diameter"] = json!(n);
                    ui.ctx().request_repaint();
                }
            }
        }
        if let Some(points) = highlight {
            paint.add(Shape::line(
                points,
                Stroke::new(3., Color32::from_rgb(244, 146, 27)),
            ));
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if res.clicked()
            && let Some((index, i)) = hover
        {
            let extend = ui.input(|s| s.modifiers.command || s.modifiers.ctrl);
            if let Err(err) = state.select(op, &self.doc, index, i, extend) {
                panel.error = err.to_string();
            }
            ui.ctx().request_repaint();
        }
    }
}
