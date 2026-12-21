use super::*;

pub(super) struct Palette {
    pub(super) reopen: bool,
    pub(super) style: usize,
    pub(super) refs: Vec<Option<String>>,
    pub(super) filters: [bool; 6],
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
const TYPES: [&str; 4] = ["Основная", "Вспомогательная", "Осевая", "Бесконечная"];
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
            "arc.three_point" => &["start", "through", "end"],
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
    // Same command as the palette. A selected object changes in the journal,
    // an empty selection only changes the style for future geometry.
    pub(super) fn toggle_construction(&mut self, book: &mut Book) {
        let mut args = json!({});
        if self.tool == "@select"
            && let Some(s) = &self.session
            && let Some(id) = s.active_sketch
            && let Some(ss) = s.model.state().sketch(id)
        {
            let curves: Vec<_> = ss
                .sketch
                .curves
                .iter()
                .filter(|c| self.picks.contains(&c.id))
                .map(|c| &c.id)
                .collect();
            let points: Vec<_> = ss
                .sketch
                .points
                .iter()
                .filter(|p| p.id != "origin" && self.picks.contains(&p.id))
                .map(|p| &p.id)
                .collect();
            if !curves.is_empty() {
                args["curves"] = json!(curves);
            }
            if !points.is_empty() {
                args["points"] = json!(points);
            }
        }
        if args != json!({}) {
            self.one(book, "construction", args);
        } else {
            self.guide = self.palette.style != 1;
            self.palette.style = usize::from(self.guide);
        }
    }

    pub(super) fn settings(&mut self, ui: &mut Ui, b: &mut Book, k: &str) {
        let pal = &mut self.palette;
        if (needed(k) > 0 && !spatial(k) && !k.starts_with("construction_line") && k != "trim.path")
            || k == "@select"
        {
            ui.horizontal(|ui| {
                ui.label(if k == "@select" {
                    "Новый тип"
                } else {
                    "Тип линии"
                })
                .on_hover_text("X — переключить вспомогательную геометрию");
                ComboBox::from_id_salt("drawing-style")
                    .width(134.)
                    .selected_text(TYPES[pal.style])
                    .show_ui(ui, |ui| {
                        for (i, t) in TYPES.iter().enumerate() {
                            if ui.selectable_value(&mut pal.style, i, *t).changed() {
                                self.guide = i != 0;
                            }
                        }
                    });
            });
            if k == "@select"
                && self.picks.len() == 1
                && let Some(l) = self.scene.lines.iter().find(|l| l.id == self.picks[0])
            {
                let current = if l.infinite {
                    3
                } else if l.axis {
                    2
                } else if l.guide {
                    1
                } else {
                    0
                };
                ui.label(format!("{} · {}", l.id, TYPES[current]));
            }
            if pal.style > 1 && k != "line" && k != "@select" {
                ui.small("Для кривых применяется вспомогательный тип.");
            }
            if k == "@select"
                && !self.picks.is_empty()
                && ui.button("Задать тип выбранным").clicked()
            {
                let ids: Vec<_> = self
                    .picks
                    .iter()
                    .filter(|id| self.scene.lines.iter().any(|l| &l.id == *id))
                    .cloned()
                    .collect();
                if !ids.is_empty() {
                    let style = pal.style;
                    let mut ops = vec![];
                    if let Some(s) = self.session.as_ref() {
                        let state = s.model.state();
                        if let Some(ss) = s.active_sketch.and_then(|id| state.sketch(id)) {
                            let lines: Vec<_> = ss
                                .sketch
                                .curves
                                .iter()
                                .filter(|c| {
                                    ids.contains(&c.id)
                                        && matches!(c.kind, sketch::CurveKind::Line { .. })
                                })
                                .map(|c| &c.id)
                                .collect();
                            if !lines.is_empty() {
                                if style < 2 {
                                    for (key, needed) in [
                                        (
                                            "infinite",
                                            ss.sketch
                                                .curves
                                                .iter()
                                                .any(|c| lines.contains(&&c.id) && c.infinite),
                                        ),
                                        (
                                            "centerline",
                                            ss.sketch
                                                .curves
                                                .iter()
                                                .any(|c| lines.contains(&&c.id) && c.centerline),
                                        ),
                                    ] {
                                        if needed {
                                            ops.push((
                                                key.into(),
                                                json!({"curves":lines,"value":false}),
                                            ))
                                        }
                                    }
                                } else {
                                    ops.push((
                                        (if style == 2 { "centerline" } else { "infinite" }).into(),
                                        json!({"curves":lines,"value":true}),
                                    ));
                                }
                            }
                        }
                    }
                    if style < 2 {
                        ops.push((
                            "construction".into(),
                            json!({"curves":ids,"value":style==1}),
                        ))
                    }
                    if ops.is_empty() {
                        self.report = "Для этого типа выберите отрезок".into()
                    } else if let Err(e) = self.run(b, ops) {
                        self.report = e.to_string()
                    }
                }
            }
        }
        if k.starts_with("constraint.") {
            ui.checkbox(&mut self.palette.auto, "Применять при выборе");
            ui.label(match k {
                "constraint.horizontal"
                | "constraint.vertical"
                | "constraint.horizontal_vertical" => "Выберите отрезок или две точки",
                "constraint.fix" => "Выберите точку или кривую для фиксации",
                "constraint.midpoint" => "Выберите точку и отрезок или дугу",
                "constraint.coincident" => "Выберите две точки или точку и кривую",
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
            if let Some(line) = t.strip_prefix("mid:") {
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
