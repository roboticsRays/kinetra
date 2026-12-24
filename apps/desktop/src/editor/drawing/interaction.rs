use super::*;
mod cuts;
mod local_edit;
use dimensions::distance;
use layout::NAMES;
use placed::{Kind, PlacedCut};

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Mode {
    #[default]
    Select,
    Cut(bool, Kind),
    Local,
    Leader(Option<usize>),
    Linear,
    Diameter,
    Radius,
    Line,
    Mark,
    Detail,
}
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Cut(usize),
    CutLine(usize),
    Vertex(usize, usize),
    Local(usize, Option<usize>),
    Detail(usize),
    View(usize),
    Label(Tag),
    Line(usize),
}
#[derive(Clone)]
enum Draft {
    Trace(usize, Vec<Pt>),
    CutEnd(usize, Pt),
    Direction(PlacedCut),
    Placement(PlacedCut),
    Detail(usize, Pt),
    First(usize, Pt),
    Place(Dimension),
    Line(Pt),
}
#[derive(Default)]
pub(super) struct Edit {
    pub(super) hide_bounds: bool,
    mode: Mode,
    warning: String,
    draft: Option<Draft>,
    selected: Option<Pick>,
    drag: Option<(Pick, Pt)>,
    last_trace_click: Option<Pt>,
    local_trace: Option<local_edit::Trace>,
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
        if let Some(pick) = local_edit::pick(self, p, tol) {
            return Some(pick);
        }
        for h in self.art.cuts.iter().rev() {
            if let Some((j, _)) = h
                .markers
                .corners
                .iter()
                .enumerate()
                .map(|(j, &pt)| (j, distance(p, pt)))
                .filter(|(_, r)| *r < tol)
                .min_by(|a, b| a.1.total_cmp(&b.1))
            {
                return Some(Pick::Vertex(h.index, j + 1));
            }
        }
        if let Some(label) = self.labels.iter().rev().find(|l| l.contains(p, tol)) {
            return Some(Pick::Label(label.tag));
        }
        for h in self.art.cuts.iter().rev() {
            if h.markers.hit(p, tol) {
                return Some(Pick::CutLine(h.index));
            }
            if h.bounds.contains(p, tol) {
                return Some(Pick::Cut(h.index));
            }
        }
        if let Some(i) = c.details.iter().rposition(|d| {
            self.frame
                .is_some_and(|f| f.visible.get(d.view) == Some(&true))
                && distance(d.at, p) < d.size() + tol
        }) {
            return Some(Pick::Detail(i));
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
            .filter_map(|&(view, center, radius)| {
                let f = self.frame_for(f, view)?;
                let d = (distance(p, f.point(view, center)) - radius * f.s).abs();
                Some((
                    Dimension {
                        links: [None; 2],
                        lost: false,
                        view,
                        metric: Metric::Circle {
                            center,
                            radius,
                            radial,
                        },
                        offset: [0.; 2],
                    },
                    d,
                ))
            })
            .filter(|&(_, d)| d < tol)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(m, _)| m)
    }
}
impl Pick {
    fn move_by(self, c: &mut Settings, d: Pt, f: Frame2) {
        match self {
            Pick::Local(i, vertex) => {
                if let Some(cut) = c.local_cuts.get_mut(i) {
                    for (n, q) in cut.points.iter_mut().enumerate() {
                        if vertex.is_none() || vertex == Some(n) {
                            shift(q, [d[0] / f.s, -d[1] / f.s]);
                        }
                    }
                }
            }
            Pick::Cut(i) => {
                if let Some(cut) = c.cuts.get_mut(i) {
                    shift(&mut cut.at, d);
                }
            }
            Pick::Vertex(i, j) => {
                if let Some(cut) = c.cuts.get_mut(i) {
                    cuts::move_vertex(cut, j, d, f);
                }
            }
            Pick::CutLine(i) => {
                if let Some(cut) = c.cuts.get_mut(i) {
                    cuts::slide(cut, d, f);
                }
            }
            Pick::Detail(i) => {
                if let Some(detail) = c.details.get_mut(i) {
                    shift(&mut detail.at, d);
                }
            }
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
            Pick::Local(i, _) => {
                if i < c.local_cuts.len() {
                    c.local_cuts.remove(i);
                }
            }
            Pick::Cut(i) | Pick::CutLine(i) | Pick::Vertex(i, _) => {
                if i < c.cuts.len() {
                    c.remove_section(i);
                }
            }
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
            Pick::Detail(i) => {
                if i < c.details.len() {
                    c.details.remove(i);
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
    pub(super) fn dragging_vertex(&self) -> Option<usize> {
        match self.drag {
            Some((Pick::Vertex(i, _), _)) => Some(i),
            _ => None,
        }
    }
    pub fn leader(&mut self, index: Option<usize>) {
        self.reset();
        self.mode = Mode::Leader(index);
    }
    pub fn reset(&mut self) {
        self.warning.clear();
        self.draft = None;
        self.selected = None;
        self.drag = None;
        self.last_trace_click = None;
        self.local_trace = None;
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
            (Mode::Detail, "ZoomIn", "Фрагмент"),
        ] {
            if tool(ui, icon, t, self.mode == m).clicked() {
                self.reset();
                self.mode = m;
            }
        }
    }
    pub fn hint(&self) -> &str {
        if !self.warning.is_empty() {
            return &self.warning;
        }
        match &self.draft {
            Some(Draft::Trace(_, pts)) => {
                if matches!(self.mode, Mode::Cut(_, Kind::Stepped)) && pts.len() % 2 == 0 {
                    "Укажите поперечный переход или завершите линию клавишей Enter. Backspace — шаг назад."
                } else {
                    "Укажите следующий участок. Двойной щелчок или Enter завершает линию. Backspace — шаг назад."
                }
            }
            Some(Draft::CutEnd(..)) => {
                "Укажите вторую точку. Shift — по оси, Alt — без привязки. Esc отменяет."
            }
            Some(Draft::Direction(_)) => {
                "Щёлкните со стороны, куда должны указывать стрелки взгляда."
            }
            Some(Draft::Placement(_)) => {
                "Укажите центр нового вида. Масштаб можно изменить в свойствах. Esc отменяет."
            }
            Some(Draft::Detail(..)) => {
                "Укажите центр увеличенного изображения на свободном месте листа. Esc отменяет."
            }
            Some(Draft::Line(_)) => "Укажите конец линии. Shift выравнивает её по оси.",
            Some(Draft::Place(_)) => "Щёлкните в месте размерной линии или полки. Esc отменяет.",
            Some(Draft::First(..)) => "Выберите вторую точку на этом же виде.",
            None => match self.mode {
                Mode::Cut(_, Kind::Stepped) => {
                    "Укажите начало, углы ступеней и конец линии. Рабочие участки параллельны. Alt отключает привязки."
                }
                Mode::Cut(_, Kind::Broken) => {
                    "Укажите начало, изгибы и конец линии. Двойной щелчок или Enter завершает линию."
                }
                Mode::Local if self.local_trace.is_some() => {
                    "Замкните обводку в начале или нажмите Enter. Backspace убирает точку, Esc отменяет."
                }
                Mode::Local => {
                    "Обведите участок проекции с зажатой левой кнопкой или задайте границу по точкам. Глубина меняется в свойствах."
                }
                Mode::Select if matches!(self.selected, Some(Pick::Local(..))) => {
                    "Тяните за узел или границу. Двойной щелчок по волне добавляет точку. Delete удаляет выбранный узел."
                }
                Mode::Cut(..) => {
                    "Проведите линию на проекции мышью или укажите две точки. Esc отменяет."
                }
                Mode::Select => {
                    "Перетащите вид, число размера или линию. Главный вид перемещает всю группу."
                }
                Mode::Leader(_) => "Выберите точку выноски на виде или разрезе.",
                Mode::Linear => "Укажите две точки одного вида, затем положение размерной линии.",
                Mode::Diameter | Mode::Radius => {
                    "Выберите контур окружности и укажите положение полки."
                }
                Mode::Line => "Укажите начало и конец линии на листе. Shift выравнивает её по оси.",
                Mode::Detail => {
                    "Щёлкните на контуре, который нужно показать крупнее. Затем укажите место на листе."
                }
                Mode::Mark => "Щёлкните на виде. Настройте знак в разделе «Посадки и обозначения».",
            },
        }
    }
    pub fn side(&mut self, ui: &mut Ui, c: &mut Settings, scene: Option<&Sheet>) {
        self.local_draft_panel(ui, scene);
        if let Some(Draft::Trace(_, pts)) = &self.draft {
            ui.strong(format!("Секущая линия · точек {}", pts.len()));
            ui.small(if matches!(self.mode, Mode::Cut(_, Kind::Stepped)) {
                "Каждая ступень задаётся двумя углами. Первый участок определяет ось."
            } else {
                "Укажите вершины по порядку. Shift выравнивает участок по оси."
            });
            if ui.button("Завершить линию").clicked() {
                self.finish_trace();
            }
            if ui.button("Убрать точку").clicked() {
                self.pop_trace();
            }
        }
        if let Some(Draft::Placement(cut)) = &mut self.draft {
            ui.strong("Размещение на листе");
            cut.options(ui);
            if ui.button("Сменить направление").clicked() {
                cut.reverse = !cut.reverse;
                self.warning.clear();
            }
        }
        if self.mode == Mode::Line {
            heading(ui, "ТИП ЛИНИИ");
            style::choose_pen(ui, &mut self.pen);
        }
        if let Some(selected) = self.selected {
            match selected {
                Pick::Local(i, j) => self.local_panel(ui, c, scene, i, j),
                Pick::Cut(i) | Pick::CutLine(i) | Pick::Vertex(i, _) => {
                    let id = placed::letter(c, i).unwrap_or('?');
                    if let Some(cut) = c.cuts.get_mut(i) {
                        ui.strong(format!("{} {id}–{id}", cut.name()));
                        if !cut.bends.is_empty() {
                            ui.small("Тяните за угол на проекции, чтобы перестроить разрез. Alt отключает привязки.");
                        }
                        cut.panel(ui);
                        ui.small("Тяните за стрелку, чтобы сместить плоскость, или за вид, чтобы переместить его.");
                    }
                }
                Pick::Detail(i) => {
                    if let Some(d) = c.details.get_mut(i) {
                        d.panel(ui);
                    }
                }
                Pick::View(i) => {
                    ui.label(
                        RichText::new(format!("Вид · {}", NAMES[i])).color(ui.colors().accent),
                    );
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
                        ui.label(
                            RichText::new(format!("Размер · {}", d.caption(1)))
                                .color(ui.colors().accent),
                        );
                        match &mut d.metric {
                            Metric::Linear { a, b, vertical } => {
                                let was = [*a, *b];
                                coords(ui, a, ["U₁", "V₁"]);
                                coords(ui, b, ["U₂", "V₂"]);
                                if was != [*a, *b] {
                                    for (i, q) in [*a, *b].iter().enumerate() {
                                        if *q != was[i] {
                                            d.links[i] = None;
                                        }
                                    }
                                    d.lost = false;
                                }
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
        if !c.measurements.is_empty() || !c.lines.is_empty() || !c.details.is_empty() {
            ui.collapsing("Ручные элементы", |ui| {
                // Keep fragments editable after a page resize or a hidden source view.
                for (i, d) in c.details.iter().enumerate() {
                    let pick = Pick::Detail(i);
                    let name = NAMES.get(d.view).unwrap_or(&"?");
                    let title = format!("Фрагмент {} · {name} · {}:1", i + 1, fmt(d.scale));
                    if ui
                        .selectable_label(self.selected == Some(pick), title)
                        .clicked()
                    {
                        self.reset();
                        self.selected = Some(pick);
                    }
                }
                for (i, d) in c.measurements.iter().enumerate() {
                    let pick = Pick::Label(Tag::Manual(i));
                    if ui
                        .selectable_label(
                            self.selected == Some(pick),
                            format!("{} · {} · {}", i + 1, c.view_name(d.view), d.caption(1)),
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
            if self.mode == Mode::Local {
                if ctx.input(|i| i.key_pressed(Key::Enter))
                    && let Some(trace) = &mut self.local_trace
                {
                    trace.finish = true;
                }
                if ctx.input(|i| i.key_pressed(Key::Backspace)) {
                    self.pop_local();
                }
            }
            if matches!(self.draft, Some(Draft::Trace(..))) {
                if ctx.input(|i| i.key_pressed(Key::Backspace)) {
                    self.pop_trace();
                }
                if ctx.input(|i| i.key_pressed(Key::Enter)) {
                    self.finish_trace();
                }
            }
            if ctx.input(|i| i.key_pressed(Key::Delete))
                && let Some(pick) = self.selected.take()
            {
                if let Pick::Local(i, Some(j)) = pick {
                    self.remove_node(c, i, j);
                } else {
                    pick.remove(c);
                }
            }
        }
    }
    pub fn interact(
        &mut self,
        ui: &mut Ui,
        s: &Sheet,
        response: Response,
        c: &mut Settings,
        doc: &Document,
        projections: &mut layout::Projections,
    ) {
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
        if !self.hide_bounds {
            for i in 0..3 {
                if !f.visible[i] {
                    continue;
                }
                let [a, b] = f.bounds(i);
                let r = Rect::from_two_pos(pos(a), pos(b)).expand(4.);
                let points = [
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ];
                painter.extend(Shape::dashed_line(
                    &points,
                    Stroke::new(0.75, Color32::from_gray(155)),
                    2.,
                    2.,
                ));
            }
        }
        let clicked = response.clicked_by(PointerButton::Primary);
        if response.secondary_clicked() {
            self.reset();
            return;
        }
        if self.mode == Mode::Local {
            self.trace_local(ui, s, &response, c, doc, projections, cursor, tol);
            return;
        }
        let highlight = |pick: Pick, d: Pt| {
            let stroke = Stroke::new(1.3, ui.colors().accent);
            let at = |mut p: Pt| {
                shift(&mut p, d);
                pos(p)
            };
            match pick {
                Pick::Local(i, j) => local_edit::highlight(s, i, j, &painter, pos),
                Pick::Cut(i) | Pick::CutLine(i) | Pick::Vertex(i, _) => {
                    if let Some(h) = s.art.cuts.iter().find(|h| h.index == i) {
                        let line = !matches!(pick, Pick::Cut(_));
                        let moved = if line { [0.; 2] } else { d };
                        let ok = h.bounds.fits(s, moved);
                        let ink = if ok {
                            ui.colors().accent
                        } else {
                            ui.colors().error
                        };
                        let move_point = |p| pos(placed::offset(p, moved, 1.));
                        painter.rect_stroke(
                            Rect::from_two_pos(move_point(h.bounds.a), move_point(h.bounds.b))
                                .expand(4.),
                            0.,
                            Stroke::new(1.2, ink),
                            StrokeKind::Outside,
                        );
                        for (pen, path) in &s.paths[h.paths.clone()] {
                            if *pen == 1 || moved != [0.; 2] {
                                PENS[*pen as usize].paint(
                                    &painter,
                                    path.iter().copied().map(move_point).collect(),
                                    scale,
                                    ink,
                                );
                            }
                        }
                        if let Some(mut cut) = c.cuts.get(i).cloned() {
                            if line {
                                cuts::slide(&mut cut, d, f);
                            }
                            if let Ok(markers) = cut.markers(f) {
                                cuts::paint_markers(
                                    s,
                                    &painter,
                                    rect,
                                    &markers,
                                    placed::letter(c, i).unwrap_or('?'),
                                );
                            }
                        }
                    }
                }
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
                Pick::Detail(i) => {
                    if let Some(detail) = c.details.get(i) {
                        painter.circle_stroke(at(detail.at), detail.size() as f32 * scale, stroke);
                    }
                }
                Pick::View(i) => {
                    let [a, b] = f.bounds(i);
                    if d == [0., 0.] {
                        for (k, line) in &s.paths[s.art.views[i].clone()] {
                            if *k == 1 {
                                PENS[1].paint(
                                    &painter,
                                    line.iter().copied().map(pos).collect(),
                                    scale,
                                    finish::FRAME_INK,
                                );
                            }
                        }
                    } else {
                        painter.rect_stroke(
                            Rect::from_two_pos(at(a), at(b)).expand(4.),
                            0.,
                            stroke,
                            StrokeKind::Outside,
                        );
                    }
                }
                Pick::Line(i) => {
                    if let Some(line) = c.lines.get(i) {
                        for path in line.paths() {
                            painter.add(Shape::line(path.into_iter().map(at).collect(), stroke));
                        }
                        for p in [line.a, line.b] {
                            painter.circle_filled(at(p), 3.5, ui.colors().accent);
                        }
                    }
                }
            }
        };
        if self.drag.is_none()
            && let Some(pick) = self.selected
        {
            highlight(pick, [0.; 2]);
        }
        if self.mode == Mode::Select {
            if self.drag.is_none()
                && let Some(pick) = hover
            {
                highlight(pick, [0.; 2]);
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            if clicked {
                self.warning.clear();
                if let Some(Pick::Local(i, None)) = hover
                    && let Some(p) = cursor
                    && (response.double_clicked_by(PointerButton::Primary)
                        || response.triple_clicked_by(PointerButton::Primary))
                    && self.last_trace_click.is_some_and(|q| distance(p, q) < tol)
                    && let Some(hit) = s.art.locals.iter().find(|h| h.index == i)
                    && let Some(n) = hit.boundary.hit(p, tol)
                    && i < c.local_cuts.len()
                {
                    let cut = &mut c.local_cuts[i];
                    cut.points.insert(n + 1, f.model(cut.view, p));
                    self.selected = Some(Pick::Local(i, Some(n + 1)));
                    self.last_trace_click = None;
                    return;
                }
                self.last_trace_click = cursor.filter(|_| matches!(hover, Some(Pick::Local(..))));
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
                if let Pick::Local(i, j) = pick {
                    let mut trial = c.clone();
                    pick.move_by(&mut trial, d, f);
                    match Sheet::compose(doc, &trial, projections, 1) {
                        Ok(ghost) => {
                            self.warning.clear();
                            ghost.paint_paper(ui, rect);
                            local_edit::highlight(&ghost, i, j, &painter, pos);
                            if response.drag_stopped() {
                                *c = trial;
                            }
                        }
                        Err(e) => {
                            self.warning = e.to_string();
                            painter.circle_stroke(pos(p), 6., Stroke::new(1.7, ui.colors().error));
                        }
                    }
                    if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                        self.drag = None;
                    }
                    return;
                }
                if let Pick::Vertex(i, j) = pick
                    && let Some(mut cut) = c.cuts.get(i).cloned()
                {
                    let ptr = cuts::Pointer {
                        p,
                        start: None,
                        end: false,
                        double: false,
                        tol,
                        modifiers: ui.input(|i| i.modifiers),
                    };
                    let from = f.point(cut.view, cut.vertex(j));
                    let target = cuts::snap(s, f, cut.view, placed::offset(from, d, 1.), &ptr);
                    d = delta(f.point(cut.view, target), from);
                    cut.set_vertex(j, target);
                    self.warning.clear();
                    if let Err(e) = cuts::preview(
                        doc,
                        c,
                        s,
                        &mut projections.cuts,
                        rect,
                        &painter,
                        &cut,
                        placed::letter(c, i).unwrap_or('?'),
                    ) {
                        self.warning = e.to_string();
                        s.paint_paper(ui, rect);
                        painter.circle_stroke(pos(p), 6., Stroke::new(1.5, ui.colors().error));
                        if response.drag_stopped() {
                            self.drag = None;
                        }
                        return;
                    }
                } else {
                    highlight(pick, d);
                }
                if pick == Pick::View(0) {
                    for i in [1, 2] {
                        if f.visible[i] {
                            highlight(Pick::View(i), d);
                        }
                    }
                }
                if response.drag_stopped() {
                    if let Pick::Cut(i) = pick
                        && s.art
                            .cuts
                            .iter()
                            .any(|h| h.index == i && !h.bounds.fits(s, d))
                    {
                        self.warning = "Выберите место внутри рамки вне основной надписи.".into();
                    } else {
                        self.warning.clear();
                        pick.move_by(c, d, f);
                    }
                }
            }
            if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                self.drag = None;
            }
            return;
        }
        if let Mode::Cut(slice, kind) = self.mode {
            if let Some(p) = cursor.filter(|q| rect.contains(pos(*q))) {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                let start = response
                    .drag_started_by(PointerButton::Primary)
                    .then(|| ui.input(|i| i.pointer.press_origin()).map(paper))
                    .flatten();
                let end = clicked || response.drag_stopped_by(PointerButton::Primary);
                let ptr = cuts::Pointer {
                    p,
                    start,
                    end,
                    double: response.double_clicked_by(PointerButton::Primary)
                        || response.triple_clicked_by(PointerButton::Primary),
                    tol,
                    modifiers: ui.input(|i| i.modifiers),
                };
                if let Err(e) = self.construct(
                    doc,
                    c,
                    s,
                    &mut projections.cuts,
                    rect,
                    &painter,
                    ptr,
                    slice,
                    kind,
                ) {
                    self.warning = e.to_string();
                }
            }
            return;
        }
        let Some(p) = cursor.filter(|_| response.hovered()) else {
            return;
        };
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        let section = matches!(
            self.mode,
            Mode::Mark | Mode::Leader(_) | Mode::Radius | Mode::Diameter | Mode::Linear
        )
        .then(|| s.art.cuts.iter().rev().find(|h| h.bounds.contains(p, tol)))
        .flatten();
        let view = section.map(|h| 3 + h.index).or_else(|| f.hit(p, tol));
        let base = f;
        let f = section.map_or(f, |h| h.frame);
        let snapped = view.and_then(|i| s.snap(f, i, p, tol).map(|q| (i, q)));
        let point = snapped.map_or(p, |(v, q)| f.point(v, q));
        let dot = |q| {
            painter.circle_filled(pos(q), 4., ui.colors().accent);
            painter.circle_stroke(pos(q), 6., Stroke::new(1., ui.colors().accent));
        };
        if let Some(Draft::Place(d)) = self.draft {
            let Some(f) = s.frame_for(base, d.view) else {
                self.reset();
                return;
            };
            let dim = place(d, f, p);
            let mut ghost = Sheet {
                font: s.font,
                ..Sheet::blank()
            };
            if dim.render(&mut ghost, f, 1).is_ok() {
                ghost.paint_arrows(&painter, rect, scale, ui.colors().accent);
                for (_, pts) in ghost.paths {
                    painter.add(Shape::line(
                        pts.into_iter().map(pos).collect(),
                        Stroke::new(1., ui.colors().accent),
                    ));
                }
                for (q, h, t, rot) in ghost.texts {
                    s.font.paint(
                        &painter,
                        pos(q),
                        h as f32 * scale,
                        &t,
                        rot,
                        false,
                        s.skew() as f32,
                        BLUE,
                    );
                }
                if clicked {
                    let mut dim = dim;
                    if let Err(e) = dim.bind_model(doc) {
                        self.warning = e.to_string();
                        return;
                    }
                    self.selected = Some(Pick::Label(Tag::Manual(c.measurements.len())));
                    c.measurements.push(dim);
                    self.draft = None;
                }
            }
            return;
        }
        match self.mode {
            Mode::Leader(index) => {
                if let Some(i) = view {
                    dot(point);
                    if clicked {
                        match c.place_leader(doc, index, i, f.model(i, point)) {
                            Ok(()) => self.reset(),
                            Err(e) => self.warning = e.to_string(),
                        }
                    }
                }
            }
            Mode::Linear => {
                if let Some((i, q)) = snapped {
                    dot(f.point(i, q));
                }
                if let Some(Draft::First(i, a)) = self.draft {
                    let Some(f) = s.frame_for(base, i) else {
                        self.reset();
                        return;
                    };
                    dot(f.point(i, a));
                    painter.line_segment(
                        [pos(f.point(i, a)), pos(point)],
                        Stroke::new(1., ui.colors().accent),
                    );
                    if clicked && view == Some(i) {
                        let b = f.model(i, point);
                        if distance(a, b) > 0.001 {
                            self.draft = Some(Draft::Place(Dimension {
                                links: [None; 2],
                                lost: false,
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
                if let Some(d) = s.circle(base, p, tol, self.mode == Mode::Radius)
                    && let Metric::Circle { center, radius, .. } = d.metric
                {
                    let Some(f) = s.frame_for(base, d.view) else {
                        return;
                    };
                    painter.circle_stroke(
                        pos(f.point(d.view, center)),
                        (radius * f.s) as f32 * scale,
                        Stroke::new(2., ui.colors().accent),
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
            Mode::Detail => {
                if let Some(Draft::Detail(i, center)) = self.draft {
                    let detail = detail::Detail::new(f, i, center, p);
                    painter.circle_stroke(
                        pos(f.point(i, center)),
                        (detail.radius * f.s) as f32 * scale,
                        Stroke::new(1.4, ui.colors().accent),
                    );
                    let ok = detail.fits(s.w, s.h);
                    painter.circle_stroke(
                        pos(p),
                        detail.size() as f32 * scale,
                        Stroke::new(
                            1.5,
                            if ok {
                                ui.colors().accent
                            } else {
                                ui.colors().error
                            },
                        ),
                    );
                    if clicked && ok {
                        self.reset();
                        self.selected = Some(Pick::Detail(c.details.len()));
                        c.details.push(detail);
                    }
                } else if let Some(i) = view {
                    let q = f.model(i, p);
                    let d = detail::Detail::new(f, i, q, p);
                    painter.circle_stroke(
                        pos(p),
                        (d.radius * f.s) as f32 * scale,
                        Stroke::new(1.4, ui.colors().accent),
                    );
                    if clicked {
                        self.draft = Some(Draft::Detail(i, q));
                    }
                }
            }
            Mode::Mark => {
                if clicked && let Some(i) = view {
                    let mut mark = if i < 3 && snapped.is_none() {
                        marks::at(f, point).unwrap_or_else(|| marks::on_view(f, i, point))
                    } else {
                        marks::on_view(f, i, point)
                    };
                    if let Some((_, _, r)) = s
                        .rounds
                        .iter()
                        .find(|&&(v, c, _)| v == i && distance(c, mark.point) < 1e-5)
                    {
                        mark.nom = 2. * r;
                    }
                    c.marks.push(mark);
                }
            }
            Mode::Select | Mode::Cut(..) | Mode::Local => {}
        }
    }
}
