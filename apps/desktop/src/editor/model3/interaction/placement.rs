use super::*;
use crate::view::Projection;
use solidarcad_step::{Body, BooleanOp, boolean};
type P = [f64; 3];

#[derive(Default, Clone, Copy, PartialEq)]
enum Stage {
    #[default]
    Numeric,
    Plane,
    First,
    Second([f64; 2]),
    Sized,
}
#[derive(Default, Clone)]
pub(in crate::editor::model3) struct Placement {
    stage: Stage,
    plane: Option<Frame>,
    pub(super) sketch: Option<usize>,
    pub(super) drag: Option<(Pos2, Vec2, f64, &'static str)>,
}

fn dot(a: P, b: P) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}
fn delta(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] - b[i])
}
fn at(proj: Projection, r: Rect, q: P) -> Pos2 {
    let [x, y, _] = proj.point(q.map(|c| c as f32));
    r.min + vec2(x, y)
}
fn local(proj: Projection, r: Rect, pos: Pos2, f: Frame) -> Option<[f64; 2]> {
    let (a, d) = proj.ray((pos - r.min).into());
    let t = dot(delta(f[3], a), f[2]) / dot(f[2], d);
    if !t.is_finite() || t.abs() > 1e7 {
        return None;
    }
    let v = delta(std::array::from_fn(|i| a[i] + t * d[i]), f[3]);
    Some([dot(f[0], v), dot(f[1], v)].map(|x| (x * 100.).round() / 100.))
}
fn face_frame(e: &Editor) -> Option<Frame> {
    let hit = e.current_hit()?;
    let pose = e.doc.parts.get(hit.body)?.spec.component.pose;
    Some(
        pose.compose(Pose::from_frame(e.face.as_ref()?.frame))
            .frame(),
    )
}
impl Placement {
    pub(super) fn begin(&mut self, e: &Editor) {
        self.plane = face_frame(e);
        self.stage = if self.plane.is_some() {
            Stage::First
        } else {
            Stage::Plane
        };
    }
    pub(in crate::editor::model3) fn use_coordinates(&mut self) {
        self.stage = Stage::Sized;
        self.plane
            .get_or_insert_with(|| Profile::default().sketch_frame());
    }
    pub(super) fn prompt(&self, key: &str) -> Option<&'static str> {
        Some(match self.stage {
            Stage::Numeric | Stage::Sized => return None,
            Stage::Plane => "Выберите плоскость или плоскую грань",
            Stage::First if key == "box" => "Укажите первый угол основания",
            Stage::First => "Укажите центр",
            Stage::Second(_) if key == "box" => "Укажите противоположный угол",
            Stage::Second(_) => "Задайте радиус второй точкой",
        })
    }
}
impl Panel {
    pub(super) fn placement_fields(&mut self, ui: &mut Ui, e: &Editor) {
        let s = &mut self.live.placement;
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Опора");
            for (i, label) in ["XY", "XZ", "YZ"].into_iter().enumerate() {
                let frame = Profile {
                    plane: i,
                    ..Default::default()
                }
                .sketch_frame();
                if ui.selectable_label(s.plane == Some(frame), label).clicked() {
                    next = Some(frame)
                }
            }
            if ui
                .button("Грань")
                .on_hover_text("Выбрать грань на модели")
                .clicked()
            {
                s.stage = Stage::Plane;
                s.plane = None;
            }
        });
        let planes = e.doc.datum_planes().collect::<Vec<_>>();
        if !planes.is_empty() {
            ui.menu_button("Вспомогательные плоскости", |ui| {
                for (title, frame) in planes {
                    if ui.button(title).clicked() {
                        next = Some(frame);
                        ui.close_menu();
                    }
                }
            });
        }
        if let Some(frame) = next {
            s.plane = Some(frame);
            s.stage = Stage::First;
        }
        if !matches!(s.stage, Stage::Numeric | Stage::Sized)
            && ui.button("Задать координатами").clicked()
        {
            s.use_coordinates();
        }
        if s.stage == Stage::Sized {
            ui.small("Координаты заданы на выбранной плоскости.");
            self.sync_placement(e);
        }
    }
    pub(in crate::editor::model3) fn sync_placement(&mut self, e: &Editor) {
        if let Some(f) = self.live.placement.plane
            && self.live.placement.stage == Stage::Sized
        {
            let frame = Pose::from_frame(f);
            let relative = if let Target::Append(i) = self.target {
                frame.relative(e.doc.parts[i].spec.component.pose)
            } else {
                frame
            };
            self.op.args["_placement"] = json!(relative.frame());
        }
    }
    pub(super) fn place_scene(
        &mut self,
        e: &mut Editor,
        ui: &mut Ui,
        res: &Response,
        r: Rect,
        p: &Painter,
        proj: Projection,
    ) {
        let stage = self.live.placement.stage;
        if stage == Stage::Plane {
            if e.doc.parts.is_empty() {
                if let Some(i) = plane_picker(
                    res,
                    p,
                    r,
                    e.camera,
                    e.nav.plane_scale(),
                    "Выберите опорную плоскость",
                ) {
                    self.live.placement.plane = Some(
                        Profile {
                            plane: i,
                            ..Default::default()
                        }
                        .sketch_frame(),
                    );
                    self.live.placement.stage = Stage::First;
                }
            } else if res.clicked()
                && let Some(q) = res.interact_pointer_pos()
                && let Ok(hits) = e.hits_at(r, q)
                && let Some(&h) = hits.first()
            {
                e.select_hit(h);
                if let Some(frame) = face_frame(e) {
                    self.live.placement.plane = Some(frame);
                    self.live.placement.stage = Stage::First;
                    self.active = Some(h.body);
                    self.error.clear();
                } else {
                    self.error = "Нужна плоская грань".into();
                }
            }
            return;
        }
        let Some(f) = self.live.placement.plane else {
            return;
        };
        let pose = Pose::from_frame(f);
        let point = |x, y| at(proj, r, pose.point([x, y, 0.]));
        if stage == Stage::Sized {
            self.size_handles(ui, res, p, r, proj, pose);
            if self.live.preview && self.live.delay.pending() {
                self.primitive_outline(p, r, proj, pose);
            }
            return;
        }
        let Some(mouse) = res.hover_pos() else { return };
        let Some([x, y]) = local(proj, r, mouse, f) else {
            return;
        };
        p.circle_filled(mouse, 4., BLUE);
        if stage == Stage::First && res.clicked() {
            self.live.placement.stage = Stage::Second([x, y]);
            self.error.clear();
        }
        if let Stage::Second([a, b]) = stage {
            let w = (x - a).abs();
            let h = (y - b).abs();
            let radius = w.hypot(h);
            let box_shape = self.key() == "box";
            let path = if box_shape {
                vec![point(a, b), point(x, b), point(x, y), point(a, y)]
            } else {
                (0..64)
                    .map(|i| {
                        let t = i as f64 * std::f64::consts::TAU / 64.;
                        point(a + radius * t.cos(), b + radius * t.sin())
                    })
                    .collect()
            };
            p.add(Shape::convex_polygon(
                path,
                BLUE.gamma_multiply(0.13),
                Stroke::new(1.7, BLUE),
            ));
            p.circle_filled(point(a, b), 4., BLUE);
            let label = if box_shape {
                format!("{w:.2} × {h:.2} мм")
            } else {
                format!("Ø {:.2} мм", 2. * radius)
            };
            p.text(
                mouse + vec2(12., -12.),
                Align2::LEFT_BOTTOM,
                label,
                FontId::proportional(15.),
                ui.colors().ink,
            );
            if res.clicked() {
                if (box_shape && w.min(h) < 0.001) || radius < 0.001 {
                    self.error = "Укажите ненулевой размер".into();
                    return;
                }
                let args = &mut self.op.args;
                match self.op.key.as_str() {
                    "box" => {
                        args["corner"] = json!([x.min(a), y.min(b), 0.]);
                        args["length"] = json!(w);
                        args["width"] = json!(h);
                    }
                    "cylinder" => {
                        args["base"] = json!([a, b, 0.]);
                        args["radius"] = json!(radius);
                    }
                    "sphere" => {
                        args["center"] = json!([a, b, 0.]);
                        args["radius"] = json!(radius);
                    }
                    "torus" => {
                        args["center"] = json!([a, b, 0.]);
                        args["major"] = json!(radius);
                        args["minor"] = json!((radius * 0.2).min(4.));
                    }
                    "coil" => {
                        args["diameter"] = json!(2. * radius);
                        self.live.placement.plane.as_mut().unwrap()[3] = pose.point([a, b, 0.]);
                    }
                    _ => return,
                }
                self.live.placement.stage = Stage::Sized;
                self.sync_placement(e);
                self.error.clear();
                ui.ctx().request_repaint();
            }
        }
    }
    // Only the dimension handles use this overlay. Once the drag settles the
    // normal solid preview checks placement, intersections and the operation.
    fn primitive_outline(&self, p: &Painter, r: Rect, proj: Projection, pose: Pose) {
        use std::f64::consts::TAU;
        let args = &self.op.args;
        let value = |key: &str| args[key].as_f64().unwrap_or_default();
        let base = match self.key() {
            "box" => "corner",
            "cylinder" => "base",
            _ => "center",
        };
        let origin = serde_json::from_value::<P>(args[base].clone()).unwrap_or_default();
        let screen = |v: P| {
            at(
                proj,
                r,
                pose.point(std::array::from_fn(|i| origin[i] + v[i])),
            )
        };
        let stroke = Stroke::new(1.7, BLUE);
        let curve = |count: usize, f: &dyn Fn(f64) -> P| {
            let path = (0..=count).map(|i| screen(f(i as f64 / count as f64)));
            p.add(Shape::line(path.collect(), stroke));
        };
        let h = value("height");
        let radius = value("radius");
        match self.key() {
            "box" | "cylinder" => {
                let edge = |i: usize, z: f64| {
                    let l = value("length");
                    let w = value("width");
                    if self.key() == "box" {
                        [[0., 0., z], [l, 0., z], [l, w, z], [0., w, z]][i % 4]
                    } else {
                        let t = i as f64 * TAU / 4.;
                        [radius * t.cos(), radius * t.sin(), z]
                    }
                };
                for z in [0., h] {
                    if self.key() == "box" {
                        p.add(Shape::line(
                            (0..=4).map(|i| screen(edge(i, z))).collect(),
                            stroke,
                        ));
                    } else {
                        curve(80, &|t| {
                            [radius * (TAU * t).cos(), radius * (TAU * t).sin(), z]
                        });
                    }
                }
                for i in 0..4 {
                    p.line_segment([screen(edge(i, 0.)), screen(edge(i, h))], stroke);
                }
            }
            "sphere" => {
                for axis in 0..3 {
                    curve(80, &|t| {
                        let mut v = [radius * (TAU * t).cos(), radius * (TAU * t).sin(), 0.];
                        v.rotate_left(axis);
                        v
                    });
                }
            }
            "torus" => {
                let (major, minor) = (value("major"), value("minor"));
                for i in 0..4 {
                    let (s, c) = (i as f64 * TAU / 4.).sin_cos();
                    let q = major + c * minor;
                    curve(80, &|t| {
                        [q * (TAU * t).cos(), q * (TAU * t).sin(), s * minor]
                    });
                    curve(48, &|t| {
                        let d = major + minor * (TAU * t).cos();
                        [c * d, s * d, minor * (TAU * t).sin()]
                    });
                }
            }
            "coil" => {
                let q = value("diameter") * 0.5;
                let turns = value("turns");
                curve((turns * 48.).clamp(48., 1024.) as usize, &|t| {
                    let (s, c) = (turns * TAU * t).sin_cos();
                    [q * c, q * s, h * t]
                });
            }
            _ => {}
        }
    }
    fn size_handles(
        &mut self,
        ui: &Ui,
        res: &Response,
        p: &Painter,
        r: Rect,
        proj: Projection,
        pose: Pose,
    ) {
        let args = &self.op.args;
        let pos = |key: &str| serde_json::from_value::<P>(args[key].clone()).unwrap_or_default();
        let val = |key: &str| args[key].as_f64().unwrap_or_default();
        let mut handles = vec![];
        let h = val("height");
        match self.key() {
            "box" => {
                let [x, y, z] = pos("corner");
                let l = val("length");
                let w = val("width");
                handles.push(("length", [x + l, y + w / 2., z], 0));
                handles.push(("width", [x + l / 2., y + w, z], 1));
                handles.push(("height", [x + l / 2., y + w / 2., z + h], 2));
            }
            "cylinder" => {
                let [x, y, z] = pos("base");
                handles.push(("height", [x, y, z + h], 2));
                handles.push(("radius", [x + val("radius"), y, z], 0));
            }
            "sphere" | "torus" => {
                let [x, y, z] = pos("center");
                let key = if self.key() == "torus" {
                    "major"
                } else {
                    "radius"
                };
                handles.push((key, [x + val(key), y, z], 0));
            }
            "coil" => handles.push(("height", [0., 0., h], 2)),
            _ => return,
        }
        for (key, q, axis) in handles {
            let a = at(proj, r, pose.point(q));
            let mut end = q;
            end[axis] += 1.;
            let dir = at(proj, r, pose.point(end)) - a;
            if dir.length() < 0.01 {
                continue;
            }
            let arrow = dir.normalized() * 36.;
            let tip = a + arrow;
            let hover = res
                .hover_pos()
                .is_some_and(|v| tip.distance(v) < 15. || (a + arrow * 0.55).distance(v) < 13.);
            p.arrow(a, arrow, Stroke::new(5., Color32::WHITE));
            p.arrow(a, arrow, Stroke::new(if hover { 3.5 } else { 2.5 }, BLUE));
            if hover || self.live.placement.drag.is_some_and(|d| d.3 == key) {
                p.text(
                    tip + vec2(6., -6.),
                    Align2::LEFT_BOTTOM,
                    format!("{:.2} мм", val(key)),
                    FontId::proportional(14.),
                    ui.colors().ink,
                );
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            if hover
                && ui.input(|i| i.pointer.primary_pressed())
                && let Some(v) = res.hover_pos()
            {
                self.live.placement.drag = Some((v, dir, val(key), key));
            }
        }
        if let Some((a, dir, old, key)) = self.live.placement.drag {
            if let Some(q) = ui.input(|s| s.pointer.interact_pos()) {
                let v = old + ((q - a).dot(dir) / dir.length_sq()) as f64;
                let step = if ui.input(|s| s.modifiers.shift) {
                    0.01
                } else {
                    0.5
                };
                let mut n = (v / step).round() * step;
                if key != "height" || self.key() == "coil" {
                    n = n.max(step)
                }
                self.op.args[key] = json!(n);
                ui.ctx().request_repaint();
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                self.live.placement.drag = None;
            }
        }
    }
}
impl Op {
    // The local primitive and its placement are kept separate so editing a
    // dimension never bakes the current world pose into an assembly component.
    pub(in crate::editor::model3) fn build_placed(
        &self,
        p: &Profile,
        base: Option<&Body>,
    ) -> Result<(Body, f64)> {
        let mut local = self.clone();
        let args = local.args.as_object_mut().ok_or("Проверьте параметры")?;
        let frame: Frame = serde_json::from_value(args.remove("_placement").ok_or("Нет опоры")?)?;
        let mode = args.remove("operation").unwrap_or(json!("new"));
        if matches!(self.key.as_str(), "box" | "cylinder")
            && let Some(h) = args.get("height").and_then(V::as_f64)
            && h < 0.
        {
            let key = if self.key == "box" { "corner" } else { "base" };
            let mut origin: P =
                serde_json::from_value(args.get(key).cloned().ok_or("Нет основания")?)?;
            origin[2] += h;
            args.insert(key.into(), json!(origin));
            args.insert("height".into(), json!(-h));
        }
        let (tool, volume) = local.build(p, None)?;
        Pose::from_frame(frame).apply(&tool)?;
        if let Some(body) = base {
            let op = match mode.as_str() {
                Some("join") => BooleanOp::Union,
                Some("cut") => BooleanOp::Subtract,
                Some("intersect") => BooleanOp::Intersect,
                _ => return Err("Проверьте операцию".into()),
            };
            let result = boolean(body.copy()?, tool, op)?.ok_or("Пустой результат операции")?;
            let v = result.volume(1e-9)?;
            if !v.is_finite() || v <= 0. {
                return Err("Пустое тело".into());
            }
            Ok((result, v))
        } else {
            Ok((tool, volume))
        }
    }
}
