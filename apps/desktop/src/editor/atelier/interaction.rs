use super::*;

pub(super) struct Palette {
    pub(super) reopen: bool,
    pub(super) style: usize,
    pub(super) refs: Vec<Option<String>>,
    pub(super) filters: [bool; 6],
    pub(super) axes: bool,
    pub(super) radius: f64,
    pub(super) hint: String,
    pub(super) infer: bool,
    pub(super) auto: bool,
    pub(super) pending: bool,
    pub(super) labels: Vec<Rect>,
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            reopen: true,
            style: 0,
            refs: vec![],
            filters: [true; 6],
            axes: true,
            radius: 10.,
            hint: String::new(),
            infer: true,
            auto: true,
            pending: false,
            labels: vec![],
        }
    }
}
pub(super) struct Target(pub Pt, pub Option<String>, pub &'static str);
const FILTERS: [&str; 6] = [
    "Концы и центры",
    "Начало координат",
    "Середины",
    "Пересечения",
    "На кривой",
    "Горизонталь и вертикаль",
];
#[derive(Clone, Copy, PartialEq)]
enum Geometry {
    Line,
    Curve,
    Point,
}
impl Studio2 {
    pub(super) fn snap_target(&self, raw: Pt, z: f32) -> Option<Target> {
        if !self.magnet || self.scene.view.no_snap || spatial(&self.tool) {
            return None;
        }
        let f = self.palette.filters;
        let r = self.palette.radius / z as f64;
        let s = self.session.as_ref()?;
        let st = s.model.state();
        let sk = &st.sketch(s.active_sketch?)?.sketch;
        let moving = self.drag.as_deref().and_then(|id| sk.point_index(id));
        if self.drag.is_some() && moving.is_none() {
            return None;
        }
        let mut p = sk.points.first()?.pos;
        p.x = raw[0];
        p.y = raw[1];
        if let Some(q) = sk
            .points
            .iter()
            .filter(|q| {
                (if q.id == "origin" {
                    f[1]
                } else {
                    f[0] && !self.scene.view.hide_points
                }) && self.drag.as_ref() != Some(&q.id)
                    && !self.scene.hidden.contains(&q.id)
                    && dist([q.pos.x, q.pos.y], raw) <= r
            })
            .min_by(|a, b| dist([a.pos.x, a.pos.y], raw).total_cmp(&dist([b.pos.x, b.pos.y], raw)))
        {
            return Some(Target(
                [q.pos.x, q.pos.y],
                Some(q.id.clone()),
                if q.id == "origin" {
                    "Начало координат"
                } else {
                    "Совпадение"
                },
            ));
        }
        let visible = |i: usize| {
            !moving.is_some_and(|pt| sk.curves[i].kind.point_ids().contains(&pt))
                && self.scene.lines.iter().any(|l| l.id == sk.curves[i].id)
        };
        if f[3]
            && let Some((q, a, b)) = sketch::nearest_curve_intersection(sk, p, r)
            && visible(a)
            && visible(b)
        {
            return Some(Target(
                [q.x, q.y],
                Some(format!(
                    "x:{}+{}:{},{}",
                    sk.curves[a].id, sk.curves[b].id, q.x, q.y
                )),
                "Пересечение",
            ));
        }
        let mut middle = None;
        let mut on = None;
        let mut dm = r;
        let mut dc = r;
        for (i, c) in sk.curves.iter().enumerate() {
            if f[2]
                && let sketch::CurveKind::Line { a, b } = c.kind
                && let (Some(a), Some(b)) = (sk.point(a), sk.point(b))
            {
                let q = (a + b) * 0.5;
                if dist([q.x, q.y], raw) <= dm && visible(i) {
                    dm = dist([q.x, q.y], raw);
                    middle = Some(Target(
                        [q.x, q.y],
                        Some(format!("mid:{}", c.id)),
                        "Середина",
                    ))
                }
            }
            if f[4]
                && let Some(shape) = sk.shape(i)
                && shape.dist(p) <= dc
            {
                let q = shape.project(p);
                if dist([q.x, q.y], raw) <= dc && visible(i) {
                    dc = dist([q.x, q.y], raw);
                    on = Some(Target(
                        [q.x, q.y],
                        Some(format!("on:{}:{},{}", c.id, q.x, q.y)),
                        "На кривой",
                    ))
                }
            }
        }
        if middle.is_some() {
            return middle;
        }
        if let Some(axis) = self.axis_snap(raw,r)
            && (on.is_none() || dist(axis.0,raw) < dc)
        {
            return Some(axis);
        }
        if on.is_some() {
            return on;
        }
        if f[5]
            && self.tool == "line"
            && let Some(&a) = self.xy.last()
        {
            let dx = (a[0] - raw[0]).abs();
            let dy = (a[1] - raw[1]).abs();
            if dx > r && dy <= r.min(dx * 0.12) {
                return Some(Target([raw[0], a[1]], None, "Горизонталь"));
            }
            if dy > r && dx <= r.min(dy * 0.12) {
                return Some(Target([a[0], raw[1]], None, "Вертикаль"));
            }
        }
        None
    }
    fn ref_fields(k: &str) -> &'static [&'static str] {
        match k {
            "point" => &["point"],
            "conic" => &["start", "apex", "end"],
            "circle.center" => &["center"],
            "rectangle.two_point" => &["p0", "p1"],
            "rectangle.center" => &["center", "corner"],
            "arc.center_point" => &["center", "start", "end"],
            "arc.three_point" => &["start", "end", "through"],
            "circle.three_point" => &["p0", "p1", "p2"],
            "line.midpoint" => &["mid", "end"],
            "arc.tangent" => &["end"],
            _ => &[],
        }
    }
    fn array_refs(k: &str) -> bool {
        matches!(
            k,
            "line" | "spline.fit_point" | "spline.control_point" | "spline.control_point_5"
        )
    }
    // The corner parser accepts coordinates and special snaps, not a bare
    // point id. At a coincident point the creator connects by coordinate.
    fn accepts_ref(k: &str, id: &str) -> bool {
        !matches!(k, "point" | "rectangle.two_point" | "rectangle.center")
            || ["on:", "mid:", "x:", "vertex:"]
                .iter()
                .any(|prefix| id.starts_with(prefix))
    }
    pub(super) fn snap_mode(&self, reference: Option<&str>) -> &'static str {
        if self.drag.is_some() && reference.is_some() {
            return "ограничение";
        }
        if reference.and_then(axes::snap_axis).is_some() && !self.separate
            && (Self::array_refs(&self.tool) || self.xy.len() < Self::ref_fields(&self.tool).len())
        {
            return "совпадение";
        }
        if self.separate
            || reference.is_none()
            || reference.is_some_and(|id| !Self::accepts_ref(&self.tool, id))
            || (!Self::array_refs(&self.tool)
                && self.xy.len() >= Self::ref_fields(&self.tool).len())
        {
            return "по координате";
        }
        if reference
            .is_some_and(|s| s.starts_with("on:") || s.starts_with("x:") || s.starts_with("mid:"))
        {
            "ограничение"
        } else {
            "ссылка на точку"
        }
    }
    pub(super) fn use_refs(&self, k: &str, v: &mut V) {
        if k == "line" {
            v["infer"] = json!(
                !self.bypass_infer
                    && self.palette.infer
                    && self.magnet
                    && !self.scene.view.no_snap
                    && self.palette.filters[5]
            );
        }
        if self.separate
            && matches!(
                k,
                "line" | "point" | "circle.center" | "rectangle.two_point" | "arc.three_point"
            )
        {
            v["connect"] = json!(false);
        }
        if self.separate {
            return;
        }
        let fields = Self::ref_fields(k);
        for (i, reference) in self.palette.refs.iter().take(self.xy.len()).enumerate() {
            if let Some(id) = reference
                && axes::snap_axis(id).is_none()
                && Self::accepts_ref(k, id)
            {
                if Self::array_refs(k) {
                    v["points"][i] = json!(id)
                } else if let Some(field) = fields.get(i) {
                    v[*field] = json!(id)
                }
            }
        }
    }
    pub(super) fn check_constraint(&mut self, b: &mut Book) {
        if !self.palette.pending {
            return;
        }
        self.palette.pending = false;
        if !self.palette.auto || !self.tool.starts_with("constraint.") || self.picks.is_empty() {
            return;
        }
        let first = &self.picks[0];
        let n = match self.tool.as_str() {
            "constraint.fix" => 1,
            "constraint.horizontal" | "constraint.vertical" | "constraint.horizontal_vertical" => {
                if self.scene.lines.iter().any(|l| &l.id == first) {
                    1
                } else {
                    2
                }
            }
            "constraint.symmetry" => 3,
            "constraint.polygon"
            | "constraint.pierce"
            | "constraint.on_plane"
            | "constraint.along_axis" => return,
            _ => 2,
        };
        if self.picks.len() == n || self.tool == "constraint.fix" {
            self.apply(b);
            if self.feedback.changed && !self.feedback.created.is_empty() {
                self.show = true;
                if self.scene.redundant.is_empty() {
                    self.report = format!("Добавлено ограничение «{}»", label(&self.tool));
                } else {
                    self.report = format!(
                        "Избыточные ограничения · {}",
                        self.scene.redundant.join(", ")
                    );
                }
            }
        }
    }
    // Do not mistake the reference objects of a drawing command for a selection.
    fn selected_geometry(&self) -> Vec<(String, usize, Geometry)> {
        if self.tool != "@select" || self.picks.is_empty() {
            return vec![];
        }
        let Some(s) = &self.session else {
            return vec![];
        };
        let state = s.model.state();
        let Some(ss) = s.active_sketch.and_then(|id| state.sketch(id)) else {
            return vec![];
        };
        let curves = ss
            .sketch
            .curves
            .iter()
            .filter(|c| self.picks.contains(&c.id))
            .map(|c| {
                let style = if c.infinite {
                    3
                } else if c.centerline {
                    2
                } else {
                    usize::from(c.construction)
                };
                let kind = if matches!(c.kind, sketch::CurveKind::Line { .. }) {
                    Geometry::Line
                } else {
                    Geometry::Curve
                };
                (c.id.clone(), style, kind)
            });
        let points = ss
            .sketch
            .points
            .iter()
            .filter(|p| p.id != "origin" && self.picks.contains(&p.id))
            .map(|p| (p.id.clone(), usize::from(p.construction), Geometry::Point));
        curves.chain(points).collect()
    }

    pub(super) fn has_line_style(&self) -> bool {
        let k = self.tool.as_str();
        matches!(k, "@select" | "@project" | "@intersect" | "equation_curve" | "project" | "intersect" | "include_3d")
            || (needed(k) > 0
                && !spatial(k)
                && !k.starts_with("construction_line")
                && k != "trim.path")
    }

    pub(super) fn line_style(&self) -> (Option<usize>, bool) {
        let selection = self.selected_geometry();
        if let Some((_, style, _)) = selection.first() {
            let same = selection.iter().all(|(_, v, _)| v == style);
            let straight = selection.iter().any(|(_, _, kind)| *kind == Geometry::Line)
                && !selection
                    .iter()
                    .any(|(_, _, kind)| *kind == Geometry::Curve);
            (same.then_some(*style), straight)
        } else {
            let straight = matches!(self.tool.as_str(), "@select" | "line" | "line.midpoint");
            (
                Some(if straight {
                    self.palette.style
                } else {
                    usize::from(self.guide)
                }),
                straight,
            )
        }
    }

    pub(super) fn set_line_style(&mut self, book: &mut Book, style: usize) {
        let selection = self.selected_geometry();
        if selection.is_empty() {
            self.palette.style = style;
            self.guide = style != 0;
            return;
        }
        if selection.iter().all(|(_, value, _)| *value == style) {
            return;
        }
        let ids = |kind| {
            selection
                .iter()
                .filter(|v| v.2 == kind)
                .map(|v| &v.0)
                .collect::<Vec<_>>()
        };
        let mut ops = Vec::new();
        if style >= 2 {
            let lines = ids(Geometry::Line);
            if lines.is_empty() || !ids(Geometry::Curve).is_empty() {
                self.report = "Для этого типа выберите только отрезки".into();
                return;
            }
            let key = if style == 2 { "centerline" } else { "infinite" };
            ops.push((key.into(), json!({"curves":lines, "value":true})));
        } else {
            // The kernel keeps centre and infinite flags separate from construction.
            for (old, key) in [(2, "centerline"), (3, "infinite")] {
                let clear = selection
                    .iter()
                    .filter(|v| v.1 == old)
                    .map(|v| &v.0)
                    .collect::<Vec<_>>();
                if !clear.is_empty() {
                    ops.push((key.into(), json!({"curves":clear, "value":false})));
                }
            }
            let curves = selection
                .iter()
                .filter(|v| v.2 != Geometry::Point)
                .map(|v| &v.0)
                .collect::<Vec<_>>();
            let points = ids(Geometry::Point);
            let mut args = json!({"value":style==1});
            if !curves.is_empty() {
                args["curves"] = json!(curves);
            }
            if !points.is_empty() {
                args["points"] = json!(points);
            }
            ops.push(("construction".into(), args));
        }
        let picks = self.picks.clone();
        match self.run(book, ops) {
            Ok(()) => self.picks = picks,
            Err(e) => self.report = e.to_string(),
        }
    }

    pub(super) fn toggle_construction(&mut self, book: &mut Book) {
        self.set_line_style(book, usize::from(self.line_style().0 != Some(1)));
    }

    pub(super) fn settings(&mut self, ui: &mut Ui, b: &mut Book, k: &str) {
        if self.has_line_style() {
            workbench::line_types(ui, self, b, 34.);
        }
        if k.starts_with("constraint.") {
            ui.checkbox(&mut self.palette.auto, "Применять при выборе");
            ui.label(match k {
                "constraint.horizontal"
                | "constraint.vertical"
                | "constraint.horizontal_vertical" => "Выберите отрезок или две точки",
                "constraint.fix" => "Выберите точку или кривую для фиксации",
                "constraint.midpoint" => "Выберите точку и отрезок или дугу",
                "constraint.coincident" => "Выберите две точки, точку и кривую либо ось и точку или отрезок",
                "constraint.symmetry" => "Выберите пару объектов и ось",
                "constraint.pierce" => "Выберите точку и задайте источник",
                "constraint.parallel" | "constraint.perpendicular" | "constraint.collinear" => {
                    "Выберите два отрезка"
                }
                "constraint.polygon" => "Выберите стороны и нажмите «Применить»",
                "constraint.on_plane" | "constraint.along_axis" => "Выберите объект и направление",
                _ => "Выберите два совместимых объекта",
            });
        }
        if !spatial(k) && (needed(k) > 0 || k == "@select") {
            let pal = &mut self.palette;
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.magnet, "Привязки");
                ui.checkbox(&mut self.show, "Связи");
            });
            if self.scene.view.no_snap {
                if ui.button("Включить привязки эскиза").clicked() {
                    self.one(b, "options", json!({"snap":true}))
                }
            } else {
                ui.collapsing("Настроить привязки", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in FILTERS.iter().enumerate() {
                            if ui
                                .selectable_label(pal.filters[i] && self.magnet, *name)
                                .clicked()
                            {
                                if self.magnet {
                                    pal.filters[i] ^= true
                                } else {
                                    self.magnet = true;
                                    pal.filters[i] = true
                                }
                            }
                        }
                    });
                    if self.magnet {
                        ui.horizontal(|ui| {
                            ui.add(
                                DragValue::new(&mut pal.radius)
                                    .range(3.0..=24.)
                                    .suffix(" пикс."),
                            );
                            ui.checkbox(&mut pal.infer, "Автосвязи линий");
                        });
                        ui.checkbox(&mut self.separate, "Не объединять совпавшие точки");
                    }
                });
                if self.magnet {
                    ui.small(if pal.hint.is_empty() {
                        "Alt временно отключает привязки"
                    } else {
                        &pal.hint
                    });
                }
            }
        }
        ui.separator();
    }
}

impl Studio2 {
    pub(super) fn release_point(&mut self, b: &mut Book, id: &str, to: Pt, target: Option<&str>) {
        if id == "origin" {
            self.report = "Начало координат неподвижно".into();
            return;
        }
        let mut ops = vec![("move_point".into(), json!({"point":id,"to":to}))];
        let mut add = |command: &str, params: V| {
            ops.push((
                "drag_end".into(),
                json!({"constraint":{"command":command,"params":params}}),
            ));
        };
        if let Some(t) = target.filter(|t| *t != id) {
            if let Some(axis) = axes::snap_axis(t) {
                add("sketch.constraint.coincident", json!({"a":id,"b":axis}));
            } else if let Some(line) = t.strip_prefix("mid:") {
                add(
                    "sketch.constraint.midpoint",
                    json!({"point":id,"line":line}),
                );
            } else if let Some((curve, _)) = t.strip_prefix("on:").and_then(|v| v.rsplit_once(':'))
            {
                add("sketch.constraint.coincident", json!({"a":id,"b":curve}));
            } else if let Some((a, c)) = t
                .strip_prefix("x:")
                .and_then(|v| v.rsplit_once(':'))
                .and_then(|(v, _)| v.split_once('+'))
            {
                for line in [a, c] {
                    add("sketch.constraint.coincident", json!({"a":id,"b":line}));
                }
            } else {
                add("sketch.constraint.coincident", json!({"a":id,"b":t}));
            }
        }
        let pair = ops.len() == 3;
        let variants = if pair { Some(ops.clone()) } else { None };
        if let Err(e) = self.run(b, ops) {
            self.report = e.to_string();
            if let Some(all) = variants
                && let Some(session) = &self.session
            {
                self.feedback.partial.clear();
                for link in &all[1..] {
                    let choice = vec![all[0].clone(), link.clone()];
                    let mut trial = session.scratch();
                    if choice.iter().all(|(k, v)| {
                        execute(&mut trial, k, v).is_ok_and(|r| r["constraint"]["error"].is_null())
                    }) && Scene::read(&mut trial).is_ok_and(|s| s.error.is_none())
                    {
                        let name = link.1["constraint"]["params"]["b"]
                            .as_str()
                            .unwrap_or_default();
                        self.feedback.partial.push((name.into(), choice));
                    }
                }
            }
        }
    }
}
