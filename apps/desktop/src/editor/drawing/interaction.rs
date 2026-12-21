use super::*;
use dimensions::distance;
use layout::NAMES;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Mode {
    #[default]
    Select,
    Linear,
    Diameter,
    Radius,
    Line,
    Mark,
}
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    View(usize),
    Label(Tag),
    Line(usize),
}
#[derive(Clone, Copy)]
enum Draft {
    First(usize, Pt),
    Place(Dimension),
    Line(Pt),
}
#[derive(Default)]
pub(super) struct Edit {
    mode: Mode,
    draft: Option<Draft>,
    selected: Option<Pick>,
    drag: Option<(Pick, Pt)>,
    pen: u8,
}
fn shift(a: &mut Pt, d: Pt) {
    for j in 0..2 {
        a[j] += d[j];
    }
}
fn delta(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
pub(super) fn segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let [x, y] = delta(b, a);
    let [u, v] = delta(p, a);
    let t = ((x * u + y * v) / (x * x + y * y).max(1e-10)).clamp(0., 1.);
    distance(p, [a[0] + x * t, a[1] + y * t])
}
impl Sheet {
    fn pick(&self, c: &Settings, p: Pt, tol: f64) -> Option<Pick> {
        if let Some(label) = self.labels.iter().rev().find(|l| l.contains(p, tol)) {
            return Some(Pick::Label(label.tag));
        }
        if let Some(i) = c.lines.iter().rposition(|line| {
            line.paths().iter().any(|path| {
                path.windows(2)
                    .any(|w| segment_distance(p, w[0], w[1]) < tol)
            })
        }) {
            return Some(Pick::Line(i));
        }
        self.frame?.hit(p, tol).map(Pick::View)
    }
    fn snap(&self, f: Frame2, view: usize, p: Pt, tol: f64) -> Option<Pt> {
        self.snaps
            .iter()
            .filter(|(i, _)| *i == view)
            .map(|&(_, q)| (q, distance(p, f.point(view, q))))
            .filter(|&(_, d)| d < tol)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(q, _)| q)
    }
    fn circle(&self, f: Frame2, p: Pt, tol: f64, radial: bool) -> Option<Dimension> {
        self.rounds
            .iter()
            .map(|&(view, center, radius)| {
                let d = (distance(p, f.point(view, center)) - radius * f.s).abs();
                (
                    Dimension {
                        view,
                        metric: Metric::Circle {
                            center,
                            radius,
                            radial,
                        },
                        offset: [0.; 2],
                    },
                    d,
                )
            })
            .filter(|&(_, d)| d < tol)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(m, _)| m)
    }
}
impl Pick {
    fn move_by(self, c: &mut Settings, d: Pt) {
        match self {
            Pick::View(0) => shift(&mut c.placement.shift, d),
            Pick::View(i) => {
                let axis = if i == 1 { 1 } else { 0 };
                let gap = &mut c.placement.spacing[axis];
                *gap = (*gap + d[axis]).clamp(15., 300.);
            }
            Pick::Line(i) => {
                if let Some(line) = c.lines.get_mut(i) {
                    shift(&mut line.a, d);
                    shift(&mut line.b, d);
                }
            }
            Pick::Label(Tag::Manual(i)) => {
                if let Some(m) = c.measurements.get_mut(i) {
                    shift(&mut m.offset, d);
                }
            }
            Pick::Label(tag) => shift(&mut c.adjustment(tag).delta, d),
        }
    }
    fn remove(self, c: &mut Settings) {
        match self {
            Pick::Label(Tag::Manual(i)) => {
                if i < c.measurements.len() {
                    c.measurements.remove(i);
                }
            }
            Pick::Label(tag) => c.adjustment(tag).hidden = true,
            Pick::Line(i) => {
                if i < c.lines.len() {
                    c.lines.remove(i);
                }
            }
            Pick::View(_) => {}
        }
    }
}
fn place(mut dim: Dimension, f: Frame2, p: Pt) -> Dimension {
    match &mut dim.metric {
        Metric::Linear { a, b, vertical } => {
            let q = f.point(dim.view, *a);
            let r = f.point(dim.view, *b);
            let outside = |i: usize| (p[i] - q[i].max(r[i])).max(q[i].min(r[i]) - p[i]);
            *vertical = (q[0] - r[0]).abs() < 1e-6
                || ((q[1] - r[1]).abs() > 1e-6 && outside(0) > outside(1));
            let axis = if *vertical { 0 } else { 1 };
            dim.offset = [0.; 2];
            dim.offset[axis] = p[axis] - q[axis];
        }
        Metric::Circle { center, .. } => dim.offset = delta(p, f.point(dim.view, *center)),
    }
    dim
}

impl Edit {
    pub fn reset(&mut self) {
        self.draft = None;
        self.selected = None;
        self.drag = None;
        self.mode = Mode::Select;
    }
    pub fn ribbon(&mut self, ui: &mut Ui) {
        for (m, icon, t) in [
            (Mode::Select, "MousePointer2", "Выбор"),
            (Mode::Linear, "Dim", "Размер"),
            (Mode::Diameter, "Circ", "Диаметр"),
            (Mode::Radius, "Arc", "Радиус"),
            (Mode::Line, "Seg", "Линия"),
            (Mode::Mark, "Type", "Знак"),
        ] {
            if tool(ui, icon, t, self.mode == m).clicked() {
                self.reset();
                self.mode = m;
            }
        }
    }
    pub fn hint(&self) -> &'static str {
        match self.draft {
            Some(Draft::Line(_)) => "Укажите конец линии. Shift выравнивает её по оси.",
            Some(Draft::Place(_)) => "Щёлкните в месте размерной линии или полки. Esc отменяет.",
            Some(Draft::First(..)) => "Выберите вторую точку на этом же виде.",
            None => match self.mode {
                Mode::Select => {
                    "Перетащите вид, число размера или линию. Главный вид перемещает всю группу."
                }
                Mode::Linear => "Укажите две точки одного вида, затем положение размерной линии.",
                Mode::Diameter | Mode::Radius => {
                    "Выберите контур окружности и укажите положение полки."
                }
                Mode::Line => "Укажите начало и конец линии на листе. Shift выравнивает её по оси.",
                Mode::Mark => "Щёлкните на виде. Настройте знак в разделе «Посадки и обозначения».",
            },
        }
    }
    pub fn side(&mut self, ui: &mut Ui, c: &mut Settings, scene: Option<&Sheet>) {
        if self.mode == Mode::Line {
            heading(ui, "ТИП ЛИНИИ");
            style::choose_pen(ui, &mut self.pen);
        }
        if let Some(selected) = self.selected {
            match selected {
                Pick::View(i) => {
                    ui.label(RichText::new(format!("Вид · {}", NAMES[i])).color(BLUE));
                    match i {
                        0 => coords(ui, &mut c.placement.shift, ["ΔX", "ΔY"]),
                        _ => {
                            ui.horizontal(|ui| {
                                ui.label("Интервал");
                                ui.add(
                                    DragValue::new(
                                        &mut c.placement.spacing[if i == 1 { 1 } else { 0 }],
                                    )
                                    .range(15.0..=300.)
                                    .speed(0.25)
                                    .suffix(" мм"),
                                );
                            });
                        }
                    }
                }
                Pick::Line(i) => {
                    if let Some(line) = c.lines.get_mut(i) {
                        heading(ui, "ЛИНИЯ НА ЛИСТЕ");
                        ui.push_id("selected-pen", |ui| style::choose_pen(ui, &mut line.pen));
                        coords(ui, &mut line.a, ["X₁", "Y₁"]);
                        coords(ui, &mut line.b, ["X₂", "Y₂"]);
                    }
                }
                Pick::Label(Tag::Manual(i)) => {
                    if let Some(d) = c.measurements.get_mut(i) {
                        ui.label(RichText::new(format!("Размер · {}", d.caption(1))).color(BLUE));
                        match &mut d.metric {
                            Metric::Linear { a, b, vertical } => {
                                coords(ui, a, ["U₁", "V₁"]);
                                coords(ui, b, ["U₂", "V₂"]);
                                if (a[0] - b[0]).abs() > 1e-7
                                    && (a[1] - b[1]).abs() > 1e-7
                                    && ui.checkbox(vertical, "Вертикальный").changed()
                                {
                                    d.offset.swap(0, 1);
                                }
                            }
                            Metric::Circle { radial, .. } => {
                                ui.checkbox(radial, "Показывать радиус");
                            }
                        }
                        coords(ui, &mut d.offset, ["ΔX", "ΔY"]);
                    }
                }
                Pick::Label(tag) => {
                    heading(ui, "АВТОРАЗМЕР");
                    let mut d = c
                        .adjustments
                        .iter()
                        .find(|m| m.tag == tag)
                        .map_or([0.; 2], |m| m.delta);
                    let before = d;
                    coords(ui, &mut d, ["ΔX", "ΔY"]);
                    if d != before {
                        c.adjustment(tag).delta = d;
                    }
                }
            }
            if !matches!(selected, Pick::View(_)) && ui.button("Удалить с листа").clicked()
            {
                selected.remove(c);
                self.selected = None;
            }
            ui.separator();
        }
        if let Some(s) = scene {
            ui.collapsing(
                format!("Размеры на листе · {}", s.labels.len()),
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for label in &s.labels {
                            let pick = Pick::Label(label.tag);
                            if ui
                                .selectable_label(self.selected == Some(pick), &label.text)
                                .clicked()
                            {
                                self.reset();
                                self.selected = Some(pick);
                            }
                        }
                    });
                },
            );
        }
        if !c.measurements.is_empty() || !c.lines.is_empty() {
            ui.collapsing("Ручные элементы", |ui| {
                for (i, d) in c.measurements.iter().enumerate() {
                    let pick = Pick::Label(Tag::Manual(i));
                    if ui
                        .selectable_label(
                            self.selected == Some(pick),
                            format!(
                                "{} · {} · {}",
                                i + 1,
                                NAMES.get(d.view).unwrap_or(&"?"),
                                d.caption(1)
                            ),
                        )
                        .clicked()
                    {
                        self.reset();
                        self.selected = Some(pick);
                    }
                }
                for (i, line) in c.lines.iter().enumerate() {
                    let pick = Pick::Line(i);
                    if ui
                        .selectable_label(
                            self.selected == Some(pick),
                            format!(
                                "Линия {} · {}",
                                i + 1,
                                PENS.get(line.pen as usize).map_or("?", |p| p.name)
                            ),
                        )
                        .clicked()
                    {
                        self.reset();
                        self.selected = Some(pick);
                    }
                }
            });
        }
        if !c.adjustments.is_empty() && ui.button("Восстановить авторазмеры").clicked()
        {
            c.adjustments.clear();
            self.reset();
        }
    }
    pub fn keys(&mut self, ctx: &Context, c: &mut Settings) {
        if !ctx.wants_keyboard_input()
            && !ctx.memory(|m| m.any_popup_open() || m.top_modal_layer().is_some())
        {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.reset();
            }
            if ctx.input(|i| i.key_pressed(Key::Delete))
                && let Some(pick) = self.selected.take()
            {
                pick.remove(c);
            }
        }
    }
    pub fn interact(&mut self, ui: &mut Ui, s: &Sheet, response: Response, c: &mut Settings) {
        let Some(f) = s.frame else { return };
        let rect = response.rect;
        let scale = rect.width() / s.w as f32;
        if scale <= 0. {
            return;
        }
        let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * scale;
        let paper = |p: Pos2| {
            let v = (p - rect.min) / scale;
            [v.x as f64, v.y as f64]
        };
        let painter = ui.painter_at(rect);
        let tol = 6. / scale as f64;
        let cursor = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos())
            .map(paper);
        let hover = cursor
            .filter(|_| response.hovered())
            .and_then(|p| s.pick(c, p, tol));
        let clicked = response.clicked_by(PointerButton::Primary);
        if response.secondary_clicked() {
            self.reset();
            return;
        }
        let highlight = |pick: Pick, d: Pt| {
            let stroke = Stroke::new(1.3, BLUE);
            let at = |mut p: Pt| {
                shift(&mut p, d);
                pos(p)
            };
            match pick {
                Pick::Label(tag) => {
                    if let Some(l) = s.labels.iter().find(|l| l.tag == tag) {
                        let size = vec2(l.half[0] as f32, l.half[1] as f32) * scale * 2.;
                        painter.rect_stroke(
                            Rect::from_center_size(at(l.at), size).expand(4.),
                            3.,
                            stroke,
                            StrokeKind::Outside,
                        );
                    }
                }
                Pick::View(i) => {
                    let [a, b] = f.bounds(i);
                    painter.rect_stroke(
                        Rect::from_two_pos(at(a), at(b)).expand(4.),
                        2.,
                        stroke,
                        StrokeKind::Outside,
                    );
                }
                Pick::Line(i) => {
                    if let Some(line) = c.lines.get(i) {
                        for path in line.paths() {
                            painter.add(Shape::line(path.into_iter().map(at).collect(), stroke));
                        }
                        for p in [line.a, line.b] {
                            painter.circle_filled(at(p), 3.5, BLUE);
                        }
                    }
                }
            }
        };
        if let Some(pick) = self.selected {
            highlight(pick, [0.; 2]);
        }
        if self.mode == Mode::Select {
            if let Some(pick) = hover {
                highlight(pick, [0.; 2]);
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            if clicked {
                self.selected = hover;
            }
            if response.drag_started_by(PointerButton::Primary)
                && let Some(start) = ui.input(|i| i.pointer.press_origin()).map(paper)
                && let Some(pick) = s.pick(c, start, tol)
            {
                self.drag = Some((pick, start));
                self.selected = Some(pick);
            }
            if let Some((pick, start)) = self.drag
                && let Some(p) = cursor
            {
                let mut d = delta(p, start);
                match pick {
                    Pick::View(1) => d[0] = 0.,
                    Pick::View(2) => d[1] = 0.,
                    _ => {}
                }
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                highlight(pick, d);
                if pick == Pick::View(0) {
                    for i in [1, 2] {
                        if f.visible[i] {
                            highlight(Pick::View(i), d);
                        }
                    }
                }
                if response.drag_stopped() {
                    pick.move_by(c, d);
                }
            }
            if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                self.drag = None;
            }
            return;
        }
        let Some(p) = cursor.filter(|_| response.hovered()) else {
            return;
        };
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        let view = f.hit(p, tol);
        let snapped = view.and_then(|i| s.snap(f, i, p, tol).map(|q| (i, q)));
        let point = snapped.map_or(p, |(v, q)| f.point(v, q));
        let dot = |q| {
            painter.circle_filled(pos(q), 4., BLUE);
            painter.circle_stroke(pos(q), 6., Stroke::new(1., BLUE));
        };
        if let Some(Draft::Place(d)) = self.draft {
            let dim = place(d, f, p);
            let mut ghost = Sheet {
                font: s.font,
                ..Sheet::blank()
            };
            if dim.render(&mut ghost, f, 1).is_ok() {
                for (_, pts) in ghost.paths {
                    painter.add(Shape::line(
                        pts.into_iter().map(pos).collect(),
                        Stroke::new(1., BLUE),
                    ));
                }
                for (q, h, t, rot) in ghost.texts {
                    s.font
                        .paint(&painter, pos(q), h as f32 * scale, &t, rot, BLUE);
                }
                if clicked {
                    self.selected = Some(Pick::Label(Tag::Manual(c.measurements.len())));
                    c.measurements.push(dim);
                    self.draft = None;
                }
            }
            return;
        }
        match self.mode {
            Mode::Linear => {
                if let Some((i, q)) = snapped {
                    dot(f.point(i, q));
                }
                if let Some(Draft::First(i, a)) = self.draft {
                    dot(f.point(i, a));
                    painter.line_segment([pos(f.point(i, a)), pos(point)], Stroke::new(1., BLUE));
                    if clicked && view == Some(i) {
                        let b = f.model(i, point);
                        if distance(a, b) > 0.001 {
                            self.draft = Some(Draft::Place(Dimension {
                                view: i,
                                metric: Metric::Linear {
                                    a,
                                    b,
                                    vertical: false,
                                },
                                offset: [0.; 2],
                            }));
                        }
                    }
                } else if clicked && let Some(i) = view {
                    self.draft = Some(Draft::First(i, f.model(i, point)));
                }
            }
            Mode::Diameter | Mode::Radius => {
                if let Some(d) = s.circle(f, p, tol, self.mode == Mode::Radius)
                    && let Metric::Circle { center, radius, .. } = d.metric
                {
                    painter.circle_stroke(
                        pos(f.point(d.view, center)),
                        (radius * f.s) as f32 * scale,
                        Stroke::new(2., BLUE),
                    );
                    if clicked {
                        self.draft = Some(Draft::Place(d));
                    }
                }
            }
            Mode::Line => {
                if snapped.is_some() {
                    dot(point);
                }
                if let Some(Draft::Line(a)) = self.draft {
                    let mut b = point;
                    if ui.input(|i| i.modifiers.shift) {
                        let j = usize::from((b[0] - a[0]).abs() > (b[1] - a[1]).abs());
                        b[j] = a[j];
                    }
                    let line = PaperLine {
                        a,
                        b,
                        pen: self.pen,
                    };
                    for path in line.paths() {
                        PENS[self.pen as usize].paint(
                            &painter,
                            path.into_iter().map(pos).collect(),
                            scale,
                            BLUE,
                        );
                    }
                    if clicked && distance(a, b) > 0.1 {
                        self.selected = Some(Pick::Line(c.lines.len()));
                        c.lines.push(line);
                        self.draft = None;
                    }
                } else if clicked {
                    self.draft = Some(Draft::Line(point));
                }
            }
            Mode::Mark => {
                if clicked && let Some(m) = marks::at(f, point) {
                    c.marks.push(m);
                }
            }
            Mode::Select => {}
        }
    }
}
