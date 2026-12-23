use super::*;
use crate::view::Projection;
type Point = [f64; 3];

#[derive(Default, Clone)]
pub(super) struct Transform {
    pub(super) pivot: bool,
    pub(super) between: bool,
    pub(super) first: Option<Point>,
    pub(super) drag: Option<(usize, Pos2, Vec2, f64)>,
}

fn center(part: &Part) -> Point {
    part.local_box
        .map(|(a, b)| std::array::from_fn(|i| (a[i] + b[i]) * 0.5))
        .unwrap_or_default()
}
fn point(value: &V) -> Option<Point> {
    serde_json::from_value(value.clone()).ok()
}
impl Panel {
    pub(super) fn transform_fields(&mut self, ui: &mut Ui, e: &Editor) {
        let moving = matches!(self.key(), "move" | "transform_face");
        if (!moving && self.key() != "scale")
            || self.op.args.get("matrix").is_some()
            || self.op.args.get("about").is_some()
        {
            return;
        }
        let Some(part) = self.active.and_then(|i| e.doc.parts.get(i)) else {
            return;
        };
        let face = self.key() == "transform_face";
        if !matches!(self.target, Target::Edit(..)) {
            if moving {
                let mut next = face;
                ui.horizontal(|ui| {
                    ui.label("Объект");
                    ui.selectable_value(&mut next, false, "Тело");
                    ui.selectable_value(&mut next, true, "Грань");
                });
                if next != face {
                    self.op = Op::new(if next { "transform_face" } else { "move" }, None);
                    self.op.args["translate"] = json!([0, 0, 0]);
                    self.live.transform = Transform::default();
                    self.live.tools.axis_pick = false;
                    self.live.options.copy = false;
                    self.live.need_face = next;
                    self.live.need_body = false;
                    self.live.render = None;
                    self.error.clear();
                    return;
                }
            }
            ui.horizontal(|ui| {
                ui.label("Выбор");
                let pending = self.live.need_face || self.live.need_body;
                let name = if pending {
                    "Выбрать".into()
                } else {
                    e.doc.name(self.active.unwrap())
                };
                if ui
                    .selectable_label(pending, name)
                    .on_hover_text("Щёлкните по модели для повторного выбора")
                    .clicked()
                {
                    self.live.need_body = !face;
                    self.live.need_face = face;
                    self.live.tools.axis_pick = false;
                    self.live.transform = Transform::default();
                }
            });
        }
        if self.live.need_face || self.live.need_body {
            return;
        }
        let args = self.op.args.as_object_mut().unwrap();
        let state = &mut self.live.transform;
        if moving {
            if ui
                .selectable_label(state.between, "По двум точкам")
                .on_hover_text("Совместить исходную точку с точкой назначения")
                .clicked()
            {
                state.between = !state.between;
                state.first = None;
                state.pivot = false;
                self.live.tools.axis_pick = false;
            }
            if state.between || face {
                return;
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Точка отсчёта");
            if ui
                .selectable_label(state.pivot, "Выбрать")
                .on_hover_text("Укажите точку на поверхности")
                .clicked()
            {
                self.live.tools.axis_pick = false;
                state.pivot = !state.pivot;
            }
            if ui.button("Центр тела").clicked() {
                args.insert("origin".into(), json!(center(part)));
                state.pivot = false;
            }
            if ui.button("Начало координат").clicked() {
                args.insert("origin".into(), json!([0, 0, 0]));
                state.pivot = false;
            }
        });
        if moving {
            let mut rotation = args.contains_key("angle");
            if ui.checkbox(&mut rotation, "Поворот вокруг оси").changed() {
                if rotation {
                    args.insert("angle".into(), json!(0.));
                    args.insert("axis".into(), json!([0, 0, 1]));
                    if !args.contains_key("origin") {
                        args.insert("origin".into(), json!(center(part)));
                    }
                } else {
                    self.live.tools.axis_pick = false;
                    args.remove("angle");
                    args.remove("axis");
                }
            }
        } else {
            let mut uniform = !args.contains_key("factors");
            if ui.checkbox(&mut uniform, "Равномерный масштаб").changed() {
                if uniform {
                    let v = args
                        .remove("factors")
                        .and_then(|v| v.get(0).cloned())
                        .unwrap_or(json!(1.));
                    args.insert("factor".into(), v);
                } else {
                    let v = args.remove("factor").unwrap_or(json!(1.));
                    args.insert("factors".into(), json!([v, v, v]));
                }
            }
        }
    }

    pub(super) fn pick_pivot(&mut self, e: &Editor, world: Point) -> Result<()> {
        let index = self.active.ok_or("Выберите тело")?;
        let pose = e.doc.parts[index].spec.component.pose;
        let local = Pose::default().relative(pose).point(world);
        if self.live.transform.between {
            let state = &mut self.live.transform;
            if let Some(first) = state.first.take() {
                let source = Pose::default().relative(pose).point(first);
                let delta: Point = std::array::from_fn(|i| local[i] - source[i]);
                if self.op.key == "move" {
                    let args = self.op.args.as_object_mut().unwrap();
                    args.remove("angle");
                    args.remove("axis");
                    args.insert("origin".into(), json!(source));
                }
                self.op.args["translate"] = json!(delta);
                state.between = false;
            } else {
                state.first = Some(world);
            }
            self.error.clear();
            return Ok(());
        }
        self.op.args["origin"] = json!(local);
        self.live.transform.pivot = false;
        self.error.clear();
        Ok(())
    }

    pub(super) fn transform_handles(
        &mut self,
        e: &Editor,
        ui: &Ui,
        res: &Response,
        r: Rect,
        p: &Painter,
        proj: Projection,
    ) -> bool {
        let moving = matches!(self.key(), "move" | "transform_face");
        if (!moving && self.key() != "scale")
            || self.live.transform.pivot
            || self.live.transform.between
            || self.live.need_face
            || self.live.need_body
            || self.live.tools.axis_pick
            || self.live.tools.handle.dragging()
            || self.op.args.get("matrix").is_some()
            || self.op.args.get("about").is_some()
        {
            return false;
        }
        let Some(part) = self.active.and_then(|i| e.doc.parts.get(i)) else {
            return false;
        };
        let pose = part.spec.component.pose;
        let args = &self.op.args;
        let origin = point(&args["origin"])
            .or_else(|| point(&args["face"]))
            .unwrap_or_else(|| if moving { center(part) } else { [0.; 3] });
        let shift = if moving {
            point(&args["translate"]).unwrap_or_default()
        } else {
            [0.; 3]
        };
        let pos: Point = std::array::from_fn(|i| origin[i] + shift[i]);
        let a = scene::screen(pose.point(pos), proj, r);
        let nonuniform = !moving && args.get("factors").is_some();
        let drag = &mut self.live.transform.drag;
        let mut captured = drag.is_some();
        p.circle_filled(a, 5., Color32::WHITE);
        p.circle_stroke(a, 5., Stroke::new(1.7, BLUE));
        let axes = [
            Color32::from_rgb(201, 56, 60),
            Color32::from_rgb(0, 138, 88),
            BLUE,
        ];
        for (i, color) in axes.into_iter().enumerate() {
            let mut end = pos;
            end[i] += 1.;
            let dir = scene::screen(pose.point(end), proj, r) - a;
            if dir.length() < 0.01 {
                continue;
            }
            let v = dir.normalized() * 65.;
            let tip = a + v;
            let value = if moving {
                shift[i]
            } else if nonuniform {
                args["factors"][i].as_f64().unwrap_or(1.)
            } else {
                args["factor"].as_f64().unwrap_or(1.)
            };
            let hover = res.hover_pos().is_some_and(|q| {
                (a + v * ((q - a).dot(v) / v.length_sq()).clamp(0.35, 1.)).distance(q) < 11.
            });
            let active = hover || drag.is_some_and(|d| d.0 == i);
            let stroke = Stroke::new(if active { 3.8 } else { 2.6 }, color);
            p.line_segment([a, tip], Stroke::new(5., Color32::WHITE));
            if moving {
                p.arrow(a, v, stroke);
            } else {
                p.line_segment([a, tip], stroke);
                p.rect_filled(Rect::from_center_size(tip, vec2(11., 11.)), 1., color);
            }
            let axis = ["X", "Y", "Z"][i];
            let unit = if moving { " мм" } else { "×" };
            let label = if active {
                format!("{axis} {value:.2}{unit}")
            } else {
                axis.into()
            };
            p.text(
                tip + v.normalized() * 16.,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(14.),
                color,
            );
            if active {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            if hover
                && !captured
                && ui.input(|s| s.pointer.primary_pressed())
                && let Some(start) = res.hover_pos()
            {
                *drag = Some((i, start, if moving { dir } else { v }, value));
                captured = true;
            }
        }
        if let Some((i, start, dir, old)) = *drag {
            if let Some(q) = ui.input(|s| s.pointer.interact_pos())
                && q.distance(start) > 0.1
            {
                let v = old + ((q - start).dot(dir) / dir.length_sq()) as f64;
                let step = match (moving, ui.input(|s| s.modifiers.shift)) {
                    (true, false) => 0.5,
                    (false, true) => 0.001,
                    _ => 0.01,
                };
                let n = (v / step).round() * step;
                if moving {
                    let mut s = shift;
                    s[i] = n;
                    self.op.args["translate"] = json!(s);
                } else if nonuniform {
                    self.op.args["factors"][i] = json!(n.max(step));
                } else {
                    self.op.args["factor"] = json!(n.max(step));
                }
                ui.ctx().request_repaint();
            }
            if !ui.input(|s| s.pointer.primary_down()) {
                *drag = None
            }
        }
        captured
    }
    // Temporary display samples only. Apply always uses the exact operation.
    pub(super) fn moving_mesh(&self, e: &Editor) -> Option<Mesh> {
        let Target::Append(index) = self.target else {
            return None;
        };
        let part = e.doc.parts.get(index)?;
        if self.key() == "move" && !self.live.options.copy && e.doc.grounded(index) {
            return None;
        }
        let args = &self.op.args;
        if args.get("matrix").is_some()
            || args.get("about").is_some()
            || !matches!(self.key(), "move" | "scale")
        {
            return None;
        }
        let origin = point(&args["origin"]).unwrap_or_default();
        let (shift, scale) = if self.key() == "move" {
            (point(&args["translate"])?, [1.; 3])
        } else {
            let factors = args["factor"]
                .as_f64()
                .map(|f| [f; 3])
                .or_else(|| point(&args["factors"]))?;
            if !factors.iter().all(|f| *f > 0. && f.is_finite()) {
                return None;
            }
            ([0.; 3], factors)
        };
        let mut pose = part.spec.component.pose;
        let angle = args["angle"].as_f64().unwrap_or_default();
        if angle != 0. {
            let axis = modify::unit(point(&args["axis"])?)?;
            let pivot = modify::add(origin, shift, 1.);
            pose.rotate(pose.dir(axis), angle.to_radians(), pose.point(pivot));
        }
        let mut mesh = part.local().clone();
        for v in mesh
            .positions
            .iter_mut()
            .chain(mesh.edges.iter_mut().flatten())
        {
            let p = [v.x, v.y, v.z];
            *v = pose
                .point(std::array::from_fn(|i| {
                    origin[i] + (p[i] - origin[i]) * scale[i] + shift[i]
                }))
                .into();
        }
        for n in &mut mesh.normals {
            let normal = [n.x / scale[0], n.y / scale[1], n.z / scale[2]];
            let len = normal.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-18);
            *n = pose.dir(normal.map(|x| x / len)).into();
        }
        Some(mesh)
    }

    pub(super) fn is_dragging(&self) -> bool {
        self.live.transform.drag.is_some()
            || self.live.placement.drag.is_some()
            || self.live.tools.handle.dragging()
    }
}
