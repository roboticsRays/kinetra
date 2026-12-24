use super::wires::WireEdit;
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Select,
    Labels,
    Wires,
}

pub(super) fn shortcuts(ui: &Ui) -> bool {
    !ui.ctx().wants_keyboard_input()
        && !ui
            .ctx()
            .memory(|m| m.any_popup_open() || m.top_modal_layer().is_some())
        && ui.input(|i| !i.modifiers.command && !i.modifiers.alt)
}

struct Drag {
    from: Pos2,
    scale: f32,
    original: Pt,
}

pub(in crate::editor::drawing) struct Edit {
    selected: Option<String>,
    drag: Option<Drag>,
    mode: Mode,
    wire: WireEdit,
    step: f64,
    problem: Option<String>,
}
impl Default for Edit {
    fn default() -> Self {
        Self {
            selected: None,
            drag: None,
            mode: Mode::Select,
            wire: WireEdit::default(),
            step: 1.,
            problem: None,
        }
    }
}
impl Diagram {
    fn pick(&self, point: Pt, tolerance: f64, labels_only: bool) -> Option<&Target> {
        self.targets
            .iter()
            .rev()
            .filter(|t| !labels_only || t.label)
            .filter(|t| t.bounds.pad(tolerance).inside(point))
            .min_by_key(|t| (!t.bounds.inside(point), !t.label))
    }
    pub(super) fn layout(&self, c: &Settings) -> Layout {
        if self.stale {
            return Layout::default();
        }
        c.circuit_layouts
            .get(&self.name)
            .cloned()
            .unwrap_or_default()
    }
    pub(super) fn save(&self, c: &mut Settings, layout: Layout) {
        if layout.is_empty() {
            c.circuit_layouts.remove(&self.name);
        } else {
            c.circuit_layouts.insert(self.name.clone(), layout);
        }
    }
}

impl Edit {
    pub fn reset(&mut self) {
        self.selected = None;
        self.wire = WireEdit::default();
        self.drag = None;
        self.problem = None;
    }
    pub fn cancel_drag(&mut self) {
        self.wire.drag = None;
        self.drag = None;
    }
    pub fn ribbon(&mut self, ui: &mut Ui, d: &Diagram, c: &mut Settings) {
        bank(ui, "ЭЛЕКТРОСХЕМА", |ui| {
            for (mode, icon, name, tip) in [
                (
                    Mode::Select,
                    "MousePointer2",
                    "Выбор",
                    "Перемещать элементы, надписи и линии",
                ),
                (
                    Mode::Labels,
                    "Type",
                    "Надписи",
                    "Выбирать только позиционные обозначения, названия и номиналы",
                ),
                (
                    Mode::Wires,
                    "Cable",
                    "Соединения",
                    "Выбирать только линии и точки изгиба",
                ),
            ] {
                if tool(ui, icon, name, self.mode == mode)
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.reset();
                    self.mode = mode;
                }
            }
            ui.add_enabled_ui(self.selected(d).is_some_and(|t| !t.label), |ui| {
                if tool(ui, "RotateCcw", "Поворот", false)
                    .on_hover_text("Повернуть выделенный элемент на −90° (Shift+R)")
                    .clicked()
                {
                    self.rotate(d, c, 3);
                }
            });
            if tool(ui, "LayoutTemplate", "Авторасстановка", false)
                .on_hover_text("Сбросить позиции, повороты и ручные маршруты этого листа")
                .clicked()
            {
                c.circuit_layouts.remove(&d.name);
                self.reset();
            }
        });
    }
    fn selected<'a>(&self, d: &'a Diagram) -> Option<&'a Target> {
        let key = self.selected.as_ref()?;
        d.targets.iter().find(|t| t.key == *key)
    }
    fn rotate(&mut self, d: &Diagram, c: &mut Settings, by: u8) {
        let Some(t) = self.selected(d).filter(|t| !t.label) else {
            return;
        };
        let mut layout = d.layout(c);
        let angle = (layout.turns.get(&t.key).copied().unwrap_or_default() % 4 + by) % 4;
        if angle == 0 {
            layout.turns.remove(&t.key);
        } else {
            layout.turns.insert(t.key.clone(), angle);
        }
        match d.render(c, &layout) {
            Ok(_) => {
                d.save(c, layout);
                self.problem = None;
            }
            Err(e) => self.problem = Some(e.to_string()),
        }
    }

    fn shift(
        &mut self,
        d: &Diagram,
        c: &mut Settings,
        target: &Target,
        offset: Pt,
        commit: bool,
    ) -> Option<Sheet> {
        let mut layout = d.layout(c);
        if offset == [0., 0.] {
            layout.offsets.remove(&target.key);
        } else {
            layout.offsets.insert(target.key.clone(), offset);
        }
        match d.render(c, &layout) {
            Ok((sheet, _, _)) => {
                self.problem = None;
                if commit {
                    d.save(c, layout);
                }
                Some(sheet)
            }
            Err(e) => {
                self.problem = Some(e.to_string());
                None
            }
        }
    }
    pub fn panel(&mut self, ui: &mut Ui, d: &Diagram, c: &mut Settings) {
        if d.stale {
            ui.colored_label(ui.colors().error,"После изменения схемы сохранённая расстановка не помещается. Показана автоматическая.");
        }
        ui.horizontal(|ui| {
            ui.label("Шаг, мм");
            for n in [0.5, 1., 2.5, 5.] {
                ui.selectable_value(&mut self.step, n, fmt(n));
            }
        });
        if let Some(t) = self.selected(d) {
            ui.separator();
            ui.strong(&t.title);
            let [x, y] = t.bounds.center();
            ui.small(format!("Центр   X {} мм    Y {} мм", fmt(x), fmt(y)));
            if !t.label {
                ui.horizontal(|ui| {
                    let angle = d.layout(c).turns.get(&t.key).copied().unwrap_or_default() % 4;
                    ui.label(format!("Угол {}°", angle as u16 * 90));
                    if ui
                        .button("−90°")
                        .on_hover_text("Против часовой стрелки  Shift+R")
                        .clicked()
                    {
                        self.rotate(d, c, 3);
                    }
                    if ui
                        .button("+90°")
                        .on_hover_text("По часовой стрелке  R")
                        .clicked()
                    {
                        self.rotate(d, c, 1);
                    }
                });
            }
            let offset = d.layout(c).offsets.get(&t.key).copied().unwrap_or_default();
            ui.horizontal(|ui| {
                for (title, axis, by) in [
                    ("X −", 0, -1.),
                    ("X +", 0, 1.),
                    ("Y −", 1, -1.),
                    ("Y +", 1, 1.),
                ] {
                    if ui.button(title).clicked() {
                        let mut next = offset;
                        next[axis] += self.step * by;
                        self.shift(d, c, t, next, true);
                    }
                }
            });
            if ui
                .add_enabled(
                    offset != [0., 0.],
                    eframe::egui::Button::new("Вернуть на место"),
                )
                .clicked()
            {
                self.shift(d, c, t, [0., 0.], true);
            }
        }
        self.wire.panel(ui, d, c, &mut self.problem);
        if self.mode == Mode::Wires {
            if d.distributed {
                ui.small("На этом листе цепи обозначены номерами. Сплошных соединений нет.");
            }
            if ui
                .add_enabled(
                    !d.layout(c).routes.is_empty(),
                    eframe::egui::Button::new("Автомаршрут всего листа"),
                )
                .on_hover_text("Сохранить расстановку и убрать ручные изгибы")
                .clicked()
            {
                let mut layout = d.layout(c);
                layout.routes.clear();
                match d.render(c, &layout) {
                    Ok(_) => {
                        d.save(c, layout);
                        self.reset();
                    }
                    Err(e) => self.problem = Some(e.to_string()),
                }
            }
        }
        if let Some(err) = &self.problem {
            ui.colored_label(ui.colors().error, err);
        }
        if self.mode == Mode::Wires || self.wire.selected.is_some() {
            ui.small("Тяните участок или точку. Двойной щелчок по линии добавляет точку, Delete убирает её. Shift даёт шаг 0,1 мм. Esc отменяет перенос.");
        } else {
            ui.small("Тяните корпус или подпись. Стрелки сдвигают, R и Shift+R поворачивают элемент. Shift даёт шаг 0,1 мм. Esc отменяет перенос.");
        }
    }

    pub fn interact(
        &mut self,
        ui: &mut Ui,
        s: &Sheet,
        d: &Diagram,
        response: Response,
        c: &mut Settings,
    ) {
        let rect = response.rect;
        let scale = rect.width() / s.w as f32;
        if scale <= 0. {
            return;
        }
        let paper = |p: Pos2| {
            let a = (p - rect.min) / scale;
            [a.x as f64, a.y as f64]
        };
        let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * scale;
        let painter = ui.painter_at(rect);
        let highlight = |b: Bounds, shift: Pt, color: Color32| {
            let bounds = Rect::from_min_max(pos(b.lo), pos(b.hi))
                .translate(vec2(shift[0] as f32, shift[1] as f32) * scale)
                .expand(2.);
            painter.rect_filled(bounds, 2., color.linear_multiply(0.06));
            painter.rect_stroke(bounds, 2., Stroke::new(1.3, color), StrokeKind::Outside);
        };
        let tol = (4. / scale as f64).min(2.);
        let mode = self.mode;
        let target = |p| {
            if mode == Mode::Wires {
                None
            } else {
                d.pick(paper(p), tol, mode == Mode::Labels)
            }
        };
        let cursor = response.hover_pos().filter(|_| response.hovered());
        let hovered = cursor.and_then(target);
        let wire_tol = (5. / scale as f64).clamp(0.65, 2.4);
        let wire = cursor
            .filter(|_| hovered.is_none() && mode != Mode::Labels)
            .and_then(|p| self.wire.pick(d, paper(p), wire_tol));
        if response.secondary_clicked()
            || ui.input(|i| i.key_pressed(Key::Escape) || i.pointer.secondary_pressed())
        {
            self.reset();
            return;
        }
        let step = if ui.input(|i| i.modifiers.shift) {
            0.1
        } else {
            self.step
        };
        if response.clicked_by(PointerButton::Primary) {
            self.reset();
            self.selected = hovered.map(|t| t.key.clone());
            self.wire.selected = wire.clone();
            if response.double_clicked()
                && let Some(t) = hovered
            {
                self.shift(d, c, t, [0., 0.], true);
            }
        }
        if response.drag_started_by(PointerButton::Primary)
            && let Some(from) = ui.input(|i| i.pointer.press_origin())
        {
            if let Some(t) = target(from) {
                self.reset();
                self.selected = Some(t.key.clone());
                self.drag = Some(Drag {
                    from,
                    scale,
                    original: d.layout(c).offsets.get(&t.key).copied().unwrap_or_default(),
                });
            } else if mode != Mode::Labels
                && let Some(pick) = self.wire.pick(d, paper(from), wire_tol)
            {
                self.reset();
                self.wire.selected = Some(pick);
                self.wire.drag = Some(from);
            }
        }
        if self.drag.is_none() {
            self.wire
                .interact(ui, d, c, &response, wire, step, &mut self.problem);
            if self.wire.drag.is_some() || response.drag_stopped_by(PointerButton::Primary) {
                return;
            }
        }
        if let Some(drag) = &self.drag
            && let Some(t) = self.selected(d)
            && let Some(cursor) = ui.input(|i| i.pointer.latest_pos())
        {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            let travel = (cursor - drag.from) / drag.scale;
            let delta: Pt = [travel.x, travel.y].map(|v| (f64::from(v) / step).round() * step);
            let offset: Pt =
                std::array::from_fn(|i| ((drag.original[i] + delta[i]) * 10.).round() / 10.);
            let commit = response.drag_stopped_by(PointerButton::Primary);
            if let Some(sheet) = self.shift(d, c, t, offset, commit) {
                sheet.paint_paper(ui, rect);
                highlight(t.bounds, delta, ui.colors().accent);
            } else {
                highlight(t.bounds, delta, ui.colors().error);
            }
            if commit || !ui.input(|i| i.pointer.primary_down()) {
                self.drag = None;
            }
            ui.ctx().request_repaint();
            return;
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }
        if let Some(t) = self.selected(d) {
            highlight(t.bounds, [0., 0.], ui.colors().accent);
            if shortcuts(ui) {
                if ui.input(|i| i.key_pressed(Key::R)) {
                    self.rotate(
                        d,
                        c,
                        if ui.input(|i| i.modifiers.shift) {
                            3
                        } else {
                            1
                        },
                    );
                }
                for (key, axis, by) in [
                    (Key::ArrowLeft, 0, -1.),
                    (Key::ArrowRight, 0, 1.),
                    (Key::ArrowUp, 1, -1.),
                    (Key::ArrowDown, 1, 1.),
                ] {
                    if ui.input(|i| i.key_pressed(key) && !i.modifiers.command && !i.modifiers.alt)
                    {
                        let mut offset =
                            d.layout(c).offsets.get(&t.key).copied().unwrap_or_default();
                        offset[axis] += step * by;
                        self.shift(d, c, t, offset, true);
                    }
                }
            }
        }
        if let Some(t) = hovered {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
            if self.selected.as_ref() != Some(&t.key) {
                highlight(t.bounds, [0., 0.], Color32::from_rgb(53, 146, 153));
            }
        }
    }
}
