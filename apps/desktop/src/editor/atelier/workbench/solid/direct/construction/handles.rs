use super::*;
const ORANGE: Color32 = Color32::from_rgb(233, 135, 13);

pub(super) enum Movement {
    Adjust { last: Pos2, value: f64 },
    Replace(usize),
    Origin(usize, Q, Pos2),
}

fn arrow(p: &Painter, from: Pos2, tip: Pos2) {
    let u = (tip - from).normalized();
    let v = u.rot90();
    let neck = tip - u * 16.;
    p.line_segment([from, neck], Stroke::new(9., WHITE));
    p.line_segment([from, neck], Stroke::new(5., p.colors().accent));
    p.add(Shape::convex_polygon(
        vec![neck + v * 9., tip, neck - v * 9.],
        BLUE,
        Stroke::new(1.7, WHITE),
    ));
}
fn patch(p: &Painter, v: Vec<Pos2>, on: bool) {
    p.add(Shape::convex_polygon(
        v,
        Color32::from_rgba_unmultiplied(255, 175, 40, if on { 72 } else { 26 }),
        Stroke::new(if on { 2. } else { 1. }, ORANGE),
    ));
}
fn drag(ui: &Ui, a: Pos2, b: Pos2, id: impl std::hash::Hash) -> Response {
    ui.interact(
        Rect::from_two_pos(a, b).expand(9.),
        ui.id().with(("construction", id)),
        Sense::click_and_drag(),
    )
    .on_hover_cursor(CursorIcon::Grab)
}
impl Edit {
    pub(in super::super) fn construction_overlay(&mut self, e: &Editor, ui: &mut Ui, r: Rect) {
        let proj = self
            .geo
            .projection
            .or_else(|| e.scene_projection(r))
            .unwrap_or_else(|| Projection::new(e.camera, r.size().into(), [-40.; 3], [40.; 3]));
        let p = ui.painter_at(r);
        let xy = |q| project(r, proj, q);
        let response = ui.interact(r, ui.id().with("construction-scene"), Sense::click());
        let pointer = ui
            .input(|s| s.pointer.interact_pos())
            .filter(|pt| r.contains(*pt));
        let replacing = matches!(self.geo.movement, Some(Movement::Replace(_)));
        let slot = if let Some(Movement::Replace(i)) = self.geo.movement {
            Some(i)
        } else {
            self.geo.slot
        };
        if let Some(i) = slot {
            let k = self.needs()[i];
            if !(k == Location && self.key != "ucs") {
                for (j, a) in picks::origin(e, proj, k).iter().enumerate() {
                    if k == Plane {
                        patch(&p, a.line.iter().take(4).copied().map(xy).collect(), false);
                        p.text(
                            xy(a.line[2]),
                            Align2::CENTER_CENTER,
                            ["XY", "XZ", "YZ"][j],
                            font(ui, 12., true),
                            Color32::from_rgb(161, 91, 16),
                        );
                    } else if a.line.len() == 2 {
                        let color = [Color32::from_rgb(237, 66, 92), ui.colors().good, ui.colors().accent][j];
                        let tip = xy(a.line[1]);
                        p.line_segment([xy(a.at), tip], Stroke::new(2., color));
                        p.text(
                            tip,
                            Align2::CENTER_BOTTOM,
                            ["X", "Y", "Z"][j],
                            font(ui, 14., true),
                            color,
                        );
                    } else {
                        p.circle(xy(a.at), 5., ORANGE, Stroke::new(1.5, WHITE));
                    }
                }
            }
            if let Some(pt) = pointer
                && (response.hovered() || response.clicked() || replacing)
            {
                let cache = (r, pt, e.camera, k, i);
                if self.geo.cache != Some(cache) {
                    self.geo.hover = self.pick(e, r, proj, pt, i);
                    self.geo.cache = Some(cache);
                }
                if let Some(a) = self.geo.hover.clone() {
                    picks::highlight(e, &p, &a, xy, true);
                    p.circle(
                        xy(a.at),
                        5.,
                        Color32::from_rgb(0, 175, 244),
                        Stroke::new(1.6, WHITE),
                    );
                    if response.clicked()
                        || (replacing && ui.input(|s| s.pointer.primary_released()))
                    {
                        self.select_anchor(i, a);
                        self.update_construction(e);
                        ui.ctx().request_repaint();
                    }
                }
            }
        }
        let scale = proj.scale.max(0.0001);
        if self.preview
            && let Some(d) = &self.trial
            && self.key != "ucs"
        {
            let idx = self
                .geo
                .edit
                .unwrap_or_else(|| d.views.active_datums().saturating_sub(1));
            if let Some((kind, [x, y, _, o], bounds, _)) = d.construction_geometry(idx, scale) {
                match kind {
                    b'p' => {
                        let [x0, y0, x1, y1] = bounds;
                        patch(
                            &p,
                            [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                                .map(|(s, t)| xy(add(add(o, x, s), y, t)))
                                .to_vec(),
                            true,
                        );
                    }
                    b'e' => {
                        let l = 110. / scale as f64;
                        p.extend(Shape::dashed_line(
                            &[xy(add(o, x, -l)), xy(add(o, x, l))],
                            Stroke::new(2.4, ORANGE),
                            9.,
                            3.,
                        ));
                    }
                    _ => {
                        for v in [Vec2::X, Vec2::Y] {
                            p.line_segment(
                                [xy(o) - v * 11., xy(o) + v * 11.],
                                Stroke::new(2., ORANGE),
                            );
                        }
                        p.circle(xy(o), 6., ORANGE, Stroke::new(2., WHITE));
                    }
                }
            }
        }
        if self.preview && self.geo.path.len() > 1 {
            p.add(Shape::line(
                self.geo.path.iter().copied().map(xy).collect(),
                Stroke::new(2.5, ui.colors().accent),
            ));
        }
        for i in 0..self.needs().len() {
            let Some(a) = &self.geo.params.refs[i] else {
                continue;
            };
            picks::highlight(e, &p, a, xy, false);
            let at = xy(a.at);
            p.circle(at, 5., ui.colors().accent, Stroke::new(1.8, WHITE));
            // Do not steal a second pick at the same position, e.g. a face normal.
            if self.geo.slot.is_none() || replacing {
                let grip = drag(ui, at, at, ("ref", i))
                    .on_hover_text("Щёлкните или перетащите для замены опоры");
                if grip.clicked() {
                    self.geo.slot = Some(i);
                    self.geo.cache = None;
                }
                if grip.drag_started() {
                    self.geo.movement = Some(Movement::Replace(i));
                }
            }
        }
        if self.key == "ucs" {
            self.frame_handles(ui, &p, proj, r);
        } else if self.full()
            && let Some((_, unit)) = self.dimension_type()
        {
            self.dimension_handle(ui, &p, proj, r, unit);
        }
        if ui.input(|s| !s.pointer.primary_down()) {
            self.geo.movement = None;
        }
        if self.dirty {
            self.update_construction(e);
            ui.ctx().request_repaint();
        }
    }

    fn frame_handles(&mut self, ui: &mut Ui, p: &Painter, proj: Projection, r: Rect) {
        let Some(doc) = &self.trial else { return };
        let (o, b) = doc.local_frame();
        let start = project(r, proj, o);
        for (i, u) in b.into_iter().enumerate() {
            let axis = project(r, proj, add(o, u, 1.)) - start;
            if axis.length() < 0.001 {
                continue;
            }
            let end = start + axis.normalized() * 70.;
            let color = [Color32::from_rgb(232, 55, 80), ui.colors().good, ui.colors().accent][i];
            if self.preview {
                p.arrow(start, end - start, Stroke::new(3., color));
                p.text(
                    end + axis.normalized() * 12.,
                    Align2::CENTER_CENTER,
                    ["X", "Y", "Z"][i],
                    font(ui, 13., true),
                    color,
                );
            }
            let grip = drag(ui, end - axis.normalized() * 24., end, ("ucs", i));
            if grip.drag_started()
                && let Some(pos) = ui.input(|s| s.pointer.press_origin())
            {
                self.geo.movement = Some(Movement::Origin(i, o, pos));
            }
            if let Some(Movement::Origin(j, orig, pos)) = self.geo.movement
                && i == j
                && let Some(pt) = grip.interact_pointer_pos()
            {
                let delta = (pt - pos).dot(axis) / axis.length_sq();
                self.geo.coords =
                    add(orig, u, delta as f64).map(|v| format!("{v:.3}").replace('.', ","));
                self.geo.params.refs[0] = None;
                self.dirty = true;
            }
        }
    }

    fn dimension_handle(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        proj: Projection,
        r: Rect,
        unit: &str,
    ) {
        let Some(anchor) = self.geo.params.refs[0].as_ref() else {
            return;
        };
        let xy = |q| project(r, proj, q);
        let angular = unit == "°";
        let path = self.key.ends_with("along_path");
        let v = self.number().unwrap_or_default();
        let mut origin = anchor.at;
        let mut direction = anchor.dir;
        if self.key == "plane.perpendicular" {
            direction = anchor.plane_direction(self.direction);
        }
        if path && let Some((pos, tangent)) = self.path_placement(self.path_fraction()) {
            origin = pos;
            direction = tangent;
        } else if !angular {
            if let Some(doc) = &self.trial
                && let Some((_, [_, _, n, o], _, _)) = doc.construction_geometry(
                    self.geo
                        .edit
                        .unwrap_or_else(|| doc.views.active_datums() - 1),
                    proj.scale,
                )
            {
                direction = n;
                origin = add(anchor.at, n, dot(sub(o, anchor.at), n));
            } else {
                origin = add(origin, direction, v);
            }
        }
        let anchor_pos = xy(origin);
        let mut axis = xy(add(origin, direction, 1.)) - anchor_pos;
        if axis.length() < proj.scale * 0.1 {
            axis = vec2(0., -proj.scale);
        }
        let start = pos2(
            anchor_pos
                .x
                .clamp(r.left() + 6., (r.right() - 6.).max(r.left() + 6.)),
            anchor_pos
                .y
                .clamp(r.top() + 6., (r.bottom() - 6.).max(r.top() + 6.)),
        );
        let (base, tip) = if angular {
            let theta = (v as f32).to_radians();
            let pt = |angle: f32| start + Vec2::angled(-angle) * 58.;
            p.circle_stroke(
                start,
                58.,
                Stroke::new(1.4, Color32::from_rgb(100, 164, 241)),
            );
            p.line_segment([start, pt(theta)], Stroke::new(1.6, ui.colors().accent));
            let arc = (0..=48)
                .map(|j| pt(theta - 1.6 + 1.18 * j as f32 / 48.))
                .collect();
            p.add(Shape::line(arc, Stroke::new(3., ui.colors().accent)));
            (pt(theta - 0.42), pt(theta))
        } else {
            let u = axis.normalized();
            p.extend(Shape::dashed_line(
                &[xy(anchor.at), start],
                Stroke::new(1.5, ui.colors().accent),
                5.,
                4.,
            ));
            p.circle(start, 4., ui.colors().accent, Stroke::new(1.4, WHITE));
            let sign = if r.shrink(12.).contains(start + u * 60.) {
                1.
            } else {
                -1.
            };
            (start + u * (16. * sign), start + u * (60. * sign))
        };
        arrow(p, base, tip);
        let grip = drag(ui, base, tip, "parameter")
            .on_hover_text("Тяните для изменения размера. Shift — точная настройка");
        if grip.drag_started()
            && let Some(last) = ui.input(|s| s.pointer.press_origin())
        {
            self.geo.movement = Some(Movement::Adjust { last, value: v });
        }
        if let Some(Movement::Adjust { last, value }) = &mut self.geo.movement
            && let Some(pt) = grip.interact_pointer_pos()
        {
            let fine = ui.input(|s| s.modifiers.shift);
            let delta = if angular {
                let a = *last - start;
                let b = pt - start;
                (a.y * b.x - a.x * b.y).atan2(a.dot(b)).to_degrees() as f64
            } else {
                let mm = ((pt - *last).dot(axis) / axis.length_sq()) as f64;
                if path && unit.is_empty() {
                    mm / self.geo.length.max(1e-8)
                } else {
                    mm
                }
            };
            *last = pt;
            *value += delta * if fine { 0.1 } else { 1. };
            let digits = if unit.is_empty() {
                4
            } else if fine {
                3
            } else {
                2
            };
            let text = format!("{value:.digits$}").replace('.', ",");
            if self.input != text {
                self.input = text;
                self.dirty = true;
            }
        }
        let x = if tip.x + 170. < r.right() {
            tip.x + 24.
        } else {
            tip.x - 160.
        };
        let x = x.clamp(r.left() + 4., (r.right() - 140.).max(r.left() + 4.));
        let y = tip
            .y
            .clamp(r.top() + 56., (r.bottom() - 60.).max(r.top() + 56.));
        let field = box_at(x, y - 18., 136., 36.);
        p.extend(Shape::dashed_line(
            &[
                tip,
                if tip.x < x {
                    field.left_center()
                } else {
                    field.right_center()
                },
            ],
            Stroke::new(1., ui.colors().accent),
            4.,
            3.,
        ));
        outline(ui, field, 7., ui.colors().input, ui.colors().accent);
        solid_icon(
            ui,
            if angular { "angled" } else { "Ruler" },
            field.left_center() + vec2(13., 0.),
            14.,
        );
        number(ui, self, field, "construction-inline", unit, false);
    }
}
