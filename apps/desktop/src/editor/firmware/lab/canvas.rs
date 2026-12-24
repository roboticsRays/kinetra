use super::*;

// A reference frame for the 100% scale, never a boundary for editing.
const FRAME: Vec2 = vec2(900., 520.);
pub(super) const HOME: Pos2 = pos2(FRAME.x * 0.5, FRAME.y * 0.5);

#[derive(Clone, Copy)]
pub(super) struct View {
    viewport: Pos2,
    center: Pos2,
    pub scale: f32,
}
impl View {
    pub(super) fn new(r: Rect, zoom: f32, center: Pos2) -> Self {
        let scale = ((r.width() - 16.) / FRAME.x)
            .min((r.height() - 8.) / FRAME.y)
            .max(0.1)
            * zoom;
        Self {
            viewport: r.center(),
            center,
            scale,
        }
    }
    pub(super) fn screen(self, pt: Point) -> Pos2 {
        self.viewport + (Pos2::from(pt) - self.center) * self.scale
    }
    pub(super) fn local(self, p: Pos2) -> Point {
        (self.center + (p - self.viewport) / self.scale).into()
    }
}
pub(super) fn part_origin(s: &Scene, id: usize) -> Point {
    if id == 0 {
        s.board
    } else {
        s.parts[id - 1].pos
    }
}
pub(super) fn bounds(s: &Scene, id: usize) -> Rect {
    let sz = if id == 0 {
        s.controller.size()
    } else {
        s.parts[id - 1].size()
    };
    Rect::from_min_size(part_origin(s, id).into(), sz.into())
}
pub(super) fn at(s: &Scene, Pin(i, k): Pin) -> Point {
    let [x, y] = part_origin(s, i);
    let [dx, dy] = if i == 0 {
        s.controller.position(k)
    } else {
        s.parts[i - 1].pad(k)
    };
    [x + dx, y + dy]
}
fn pin_label(s: &Scene, Pin(i, k): Pin) -> String {
    if i == 0 {
        return s.controller.description(k);
    }
    match s.parts[i - 1].kind {
        Component::Breadboard => format!("Макетная плата • {}", bb::name(k)),
        Component::Led => {
            if k == 0 {
                "Анод (+)".into()
            } else {
                "Катод (−)".into()
            }
        }
        Component::Resistor | Component::Ceramic => {
            format!("{} • вывод {}", properties::nominal(&s.parts[i - 1]), k + 1)
        }
        Component::Electrolytic => format!(
            "{} • {}",
            properties::nominal(&s.parts[i - 1]),
            if k == 0 {
                "Плюс (+)"
            } else {
                "Минус (−)"
            }
        ),
        Component::HcSr04 => [
            "VCC · 5 В",
            "TRIG · Запуск",
            "ECHO · Длительность эха",
            "GND · Общий провод",
        ][k as usize]
            .into(),
        Component::LineSensor => {
            ["AO · Сигнал линии", "VCC · 5 В", "GND · Общий провод"][k as usize].into()
        }
        Component::Pot => {
            ["Ползунок · SIG", "Крайний вывод (+)", "Крайний вывод (−)"][k as usize].into()
        }
        Component::Oscilloscope => {
            ["A · Канал 1", "B · Канал 2", "GND · Общий провод"][k as usize].into()
        }
        Component::Voltmeter | Component::Ammeter => {
            let input = if s.parts[i - 1].kind == Component::Voltmeter {
                "V"
            } else {
                "A"
            };
            if k == 0 {
                format!("{input} · Плюс (+)")
            } else {
                "COM · Минус (−)".into()
            }
        }
        Component::Supply => {
            if k == 0 {
                "V+ · Плюс".into()
            } else {
                "GND · Минус".into()
            }
        }
        Component::Sg90 | Component::Mg996 => {
            ["S · Сигнал", "V+ · Питание", "GND · Земля"][k as usize].into()
        }
        Component::TtMotor | Component::N20 => format!(
            "Мотор {} • {}",
            if s.parts[i - 1].kind == Component::TtMotor {
                "TT"
            } else {
                "N20"
            },
            if k == 0 {
                "M+ · красная клемма"
            } else {
                "M− · чёрная клемма"
            }
        ),
        Component::Nema17 => format!("NEMA 17 · обмотка {}", sim::cnc::COILS[k as usize]),
        Component::A4988 => format!("A4988 · {}", sim::cnc::DRIVER[k as usize]),
        Component::CncShield => sim::cnc::shield_label(k),
        Component::L298N => format!("L298N • {}", properties::DRIVER[k as usize]),
        Component::Ws2812b => format!("WS2812B • {}", properties::STRIP[k as usize]),
        _ => format!("Контакт {}", k + 1),
    }
}
fn pin_hit(s: &Scene, i: usize, p: Point) -> Option<Pin> {
    let ports = if i == 0 {
        nano::COUNT
    } else {
        s.parts[i - 1].kind.ports()
    };
    (0..ports)
        .filter(|&k| i != 0 || s.controller.accepts(k) || s.controller.is_uno() && k == uno::NC)
        .map(|k| Pin(i, k))
        .map(|pin| (pin, Pos2::from(at(s, pin)).distance(Pos2::from(p))))
        .filter(|(_, d)| *d <= 8.6)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(pin, _)| pin)
}
fn wire_hit(s: &Scene, q: Point) -> Option<usize> {
    s.wires.iter().rposition(|w| wire::near(s, w, q.into()))
}
#[derive(Clone, Copy)]
enum Hit {
    Pin(Pin),
    Item(Selection),
    Empty,
}
fn hit(s: &Scene, q: Point) -> Hit {
    let xy = Pos2::from(q);
    let ids = (1..=s.parts.len()).rev();
    for i in ids.clone().filter(|i| {
        !matches!(
            s.parts[*i - 1].kind,
            Component::Breadboard | Component::CncShield
        )
    }) {
        if bounds(s, i).expand(1.).contains(xy) {
            if let Some(k) = pin_hit(s, i, q) {
                return Hit::Pin(k);
            }
            return Hit::Item(Selection::Part(i));
        }
    }
    let bases = ids
        .filter(|i| {
            matches!(
                s.parts[*i - 1].kind,
                Component::Breadboard | Component::CncShield
            )
        })
        .chain(s.has_board.then_some(0));
    let body = bases.into_iter().find(|&i| bounds(s, i).contains(xy));
    if let Some(i) = body
        && let Some(k) = pin_hit(s, i, q)
    {
        return Hit::Pin(k);
    }
    if let Some(i) = wire_hit(s, q) {
        return Hit::Item(Selection::Wire(i));
    }
    body.map_or(Hit::Empty, |i| Hit::Item(Selection::Part(i)))
}
impl Lab {
    pub(super) fn fit(&mut self) {
        let mut area = Rect::NOTHING;
        for i in usize::from(!self.scene.has_board)..=self.scene.parts.len() {
            area = area.union(bounds(&self.scene, i));
        }
        for pt in self.scene.wires.iter().flat_map(|w| &w.via) {
            area.extend_with((*pt).into());
        }
        self.zoom = 1.;
        self.center = HOME;
        if area.is_negative() {
            return;
        }
        let padded = area.expand(16.);
        if !Rect::from_center_size(HOME, FRAME).contains_rect(padded) {
            self.center = area.center();
            self.zoom = (FRAME.x / padded.width())
                .min(FRAME.y / padded.height())
                .min(1.);
        }
    }

    pub(super) fn reveal(&mut self, id: usize) {
        let object = bounds(&self.scene, id).expand(8.);
        let visible = Rect::from_center_size(self.center, FRAME / self.zoom);
        if !visible.contains_rect(object) || self.zoom < 0.5 {
            self.center = object.center();
            self.zoom = self
                .zoom
                .max(1.)
                .min(FRAME.x / object.width())
                .min(FRAME.y / object.height());
        }
    }
    fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(self.zoom.min(0.02), 5.);
    }

    pub(super) fn contact(&mut self, to: Pin) {
        if to == Pin(0, uno::NC) {
            self.fail("NC — резервное гнездо без подключения".into());
            return;
        }
        self.tools.selected = None;
        self.tools.bend = None;
        if let Some((from, via)) = self.tools.pending.take() {
            if from == to {
                return;
            }
            let color = self.tools.color;
            self.change(|s| {
                s.wires.push(Wire {
                    a: from,
                    b: to,
                    color,
                    via,
                })
            });
        } else {
            self.tools.pending = Some((to, Vec::new()));
        }
    }
    fn target(&self, pt: Point) -> Hit {
        if self.hand {
            return Hit::Empty;
        }
        let target = hit(&self.scene, pt);
        if self.tools.pending.is_some() {
            return target;
        }
        if let Some(Selection::Wire(w)) = self.tools.selected
            && self.bend_hit(pt).is_some()
        {
            return Hit::Item(Selection::Wire(w));
        }
        // A jumper may pass directly over a row of sockets. Keep its body
        // draggable while leaving both terminals usable for a new connection.
        if let Hit::Pin(pin) = target
            && let Some(w) = wire_hit(&self.scene, pt)
            && ![self.scene.wires[w].a, self.scene.wires[w].b].contains(&pin)
        {
            return Hit::Item(Selection::Wire(w));
        }
        target
    }
    fn click(&mut self, pt: Point) {
        if self.hand {
            return;
        }
        self.tools.bend = None;
        match self.target(pt) {
            Hit::Pin(pin) => self.contact(pin),
            _ if self.tools.pending.is_some() => {
                let (_, via) = self.tools.pending.as_mut().unwrap();
                if via.len() < wire::MAX_BENDS {
                    via.push(pt);
                }
            }
            Hit::Item(sel) => {
                self.tools.selected = Some(sel);
                if let Selection::Wire(w) = sel
                    && let Some(i) = self.bend_hit(pt)
                {
                    self.tools.bend = Some((w, i));
                }
            }
            Hit::Empty => self.tools.selected = None,
        }
    }
    fn drag_part(&mut self, now: Point) {
        let Some(Drag { id, from, before }) = &self.tools.drag else {
            return;
        };
        let id = *id;
        let r = bounds(before, id);
        let delta = Pos2::from(now) - Pos2::from(*from);
        let proposed: Point = (r.min + delta).into();
        if id == 0 || before.parts[id - 1].kind == Component::CncShield {
            let (shield, pos) = if id == 0 {
                self.scene.board = proposed;
                let Some(i) = before.parts.iter().position(|p| before.shield_on_uno(p)) else {
                    return;
                };
                (i, sim::cnc::on_uno(proposed))
            } else {
                let mut moved = before.parts[id - 1].clone();
                moved.pos = proposed;
                (
                    id - 1,
                    before.snap_cnc(&moved, Some(id - 1)).unwrap_or(proposed),
                )
            };
            self.scene.parts[shield].pos = pos;
            for (j, p) in before.parts.iter().enumerate() {
                if let Some((b, a)) = before.driver_socket(p)
                    && b == shield
                {
                    self.scene.parts[j].pos = sim::cnc::socket(pos, a);
                }
            }
            return;
        }
        let part = &before.parts[id - 1];
        if part.kind == Component::Breadboard {
            // Use the pre-drag sockets so the assembly keeps its connections.
            self.scene.parts[id - 1].pos = proposed;
            for (j, p) in before.parts.iter().enumerate() {
                if let Some((a, _, _)) = before.seat(p, 0.01)
                    && a.0 == id
                {
                    let [x, y] = bb::socket(a.1);
                    let [[dx, dy], _] = bb::footprint(p).unwrap();
                    self.scene.parts[j].pos = [proposed[0] + x - dx, proposed[1] + y - dy];
                }
            }
        } else {
            let mut moved = part.clone();
            moved.pos = proposed;
            if let Some((_, _, pos)) = before.seat(&moved, 13.5) {
                moved.pos = pos
            }
            if let Some(pos) = before.snap_cnc(&moved, Some(id - 1)) {
                moved.pos = pos;
            }
            self.scene.parts[id - 1] = moved;
        }
    }
    fn cancel(&mut self) {
        self.end_bend(true);
        self.tools.bend = None;
        self.hand = false;
        if let Some(d) = self.tools.drag.take() {
            self.scene = d.before;
        }
        self.tools.pending = None;
        self.tools.selected = None;
        self.tools.pan = false;
    }
    fn zoom_to(&mut self, v: View, r: Rect, cursor: Pos2, factor: f32) {
        self.zoom_by(factor);
        let next = View::new(r, self.zoom, self.center);
        self.center += Pos2::from(v.local(cursor)) - Pos2::from(next.local(cursor));
    }
    fn interact(&mut self, res: &Response, v: View) {
        let ctx = &res.ctx;
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        if res.secondary_clicked() || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.cancel();
            return;
        }
        if res.hovered() && self.tools.drag.is_none() && self.tools.bending.is_none() {
            let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.
                && let Some(p) = pointer
            {
                self.zoom_to(v, res.rect, p, (scroll * 0.004).exp())
            }
        }
        if res.drag_started_by(PointerButton::Primary)
            && let Some(from) = ctx.input(|i| i.pointer.press_origin()).map(|p| v.local(p))
        {
            match self.target(from) {
                Hit::Item(Selection::Wire(w)) if self.tools.pending.is_none() => {
                    self.begin_bend(w, from)
                }
                Hit::Pin(pin) => {
                    if self.tools.pending.is_none() {
                        self.contact(pin)
                    }
                }
                Hit::Item(Selection::Part(id)) if self.tools.pending.is_none() => {
                    self.stop();
                    self.tools.bend = None;
                    self.tools.selected = Some(Selection::Part(id));
                    self.tools.drag = Some(Drag {
                        id,
                        from,
                        before: self.scene.clone(),
                    });
                }
                _ => self.tools.pan = true,
            }
        }
        if self.tools.pan || res.dragged_by(PointerButton::Middle) {
            self.center -= res.drag_delta() / v.scale;
        }
        let v = View::new(res.rect, self.zoom, self.center);
        if let Some(pt) = pointer.map(|p| v.local(p)) {
            if self.tools.drag.is_some() {
                self.drag_part(pt)
            }
            if self.tools.bending.is_some() {
                self.move_bend(pt, !ctx.input(|i| i.modifiers.alt))
            }
            if res.double_clicked_by(PointerButton::Primary)
                && self.tools.pending.is_none()
                && let Hit::Item(Selection::Wire(w)) = self.target(pt)
            {
                if self.bend_hit(pt).is_some() {
                    self.remove_bend();
                } else {
                    self.begin_bend(w, pt);
                    self.end_bend(false);
                }
            } else if res.clicked_by(PointerButton::Primary) {
                self.click(pt);
                if res.double_clicked()
                    && let Hit::Item(Selection::Part(id)) = self.target(pt)
                    && id > 0
                    && self.scene.parts[id - 1].kind == Component::Oscilloscope
                {
                    self.tools.scope = Some(scope::Panel::new(id));
                }
            }
            if res.drag_stopped_by(PointerButton::Primary)
                && !self.tools.pan
                && self.tools.pending.is_some()
                && res.rect.contains(pointer.unwrap())
                && let Hit::Pin(pin) = hit(&self.scene, pt)
            {
                self.contact(pin)
            }
        }
        if res.drag_stopped() || !ctx.input(|i| i.pointer.primary_down()) {
            self.end_bend(false);
            if let Some(d) = self.tools.drag.take() {
                self.remember(d.before)
            }
            self.tools.pan = false;
        }
    }
    fn rotate_resistor(&mut self) {
        if let Some(Selection::Part(i)) = self.tools.selected
            && i != 0
            && self.scene.parts[i - 1].kind == Component::Resistor
        {
            let center = bounds(&self.scene, i).center();
            self.change(|s| {
                let mut moved = s.parts[i - 1].clone();
                moved.vertical = !moved.vertical;
                moved.pos = (center - Vec2::from(moved.size()) * 0.5).into();
                if let Some((_, _, pos)) = s.seat(&moved, 13.5) {
                    moved.pos = pos
                }
                s.parts[i - 1] = moved;
            })
        }
    }
    fn toolbar(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() > 730.;
        let small = ui.available_width() < 605.;
        ui.horizontal_wrapped(|ui| self.toolbar_row(ui, wide, small));
    }
    fn set_wire_color(&mut self, color: usize) {
        self.tools.color = color;
        if let Some(Selection::Wire(i)) = self.tools.selected
            && self.scene.wires[i].color != color
        {
            // Colour is purely visual. Keep the running sketch and wire route.
            self.record(self.scene.clone());
            self.scene.wires[i].color = color;
        }
    }
    fn wire_color(&mut self, ui: &mut Ui, wide: bool) {
        const NAMES: [&str; COLORS.len()] = [
            "Красный",
            "Чёрный",
            "Зелёный",
            "Синий",
            "Жёлтый",
            "Фиолетовый",
        ];
        let current = match self.tools.selected {
            Some(Selection::Wire(i)) => self.scene.wires[i].color,
            _ => self.tools.color,
        };
        let swatch = |ui: &Ui, r: &Response, color: usize| {
            ui.painter()
                .circle_filled(r.rect.left_center() + vec2(11., 0.), 6., COLORS[color]);
        };
        let combo = ComboBox::from_id_salt("uno-wire-color")
            .width(if wide { 100. } else { 80. })
            .selected_text(if wide {
                "      Провод"
            } else {
                "      Цвет"
            })
            .show_ui(ui, |ui| {
                ui.set_min_width(142.);
                ui.spacing_mut().interact_size.y = 26.;
                for (i, name) in NAMES.iter().enumerate() {
                    let row = ui.selectable_label(current == i, format!("      {name}"));
                    swatch(ui, &row, i);
                    if row.clicked() {
                        self.set_wire_color(i);
                        ui.close_menu();
                    }
                }
            });
        swatch(ui, &combo.response, current);
        combo
            .response
            .on_hover_text(format!("Цвет провода · {}", NAMES[current]));
    }
    fn toolbar_row(&mut self, ui: &mut Ui, wide: bool, small: bool) {
        ui.spacing_mut().item_spacing.x = if wide { 5. } else { 2. };
        if !small {
            for (hand, g, tip) in [
                (false, "MousePointer2", "Выбор и монтаж"),
                (true, "Hand", "Перемещение поля"),
            ] {
                if icon_toggle(ui, g, tip, self.hand == hand) {
                    self.cancel();
                    self.hand = hand
                }
            }
            ui.separator();
        }
        self.wire_color(ui, wide);
        ui.separator();
        for (g, t, f) in [
            ("Undo2", "Отменить действие", false),
            ("Redo2", "Повторить действие", true),
        ] {
            ui.add_enabled_ui(
                if f {
                    !self.redo.is_empty()
                } else {
                    !self.undo.is_empty()
                },
                |ui| {
                    if small_icon(ui, g, t).clicked() {
                        self.history(f)
                    }
                },
            );
        }
        if matches!(self.tools.selected,Some(Selection::Part(i)) if i>0&&self.scene.parts[i-1].kind==Component::Resistor)
            && small_icon(ui, "RotateCcw", "Повернуть резистор • R").clicked()
        {
            self.rotate_resistor()
        }
        ui.add_enabled_ui(self.tools.selected.is_some(), |ui| {
            if small_icon(
                ui,
                "Trash2",
                if self.tools.bend.is_some() {
                    "Удалить изгиб"
                } else {
                    "Удалить выделение • Del"
                },
            )
            .clicked()
            {
                self.delete()
            }
        });
        ui.separator();
        if ui
            .button("Очистить")
            .on_hover_text("Пустая схема • можно отменить")
            .clicked()
        {
            self.tools = Tools {
                color: 3,
                ..Default::default()
            };
            self.change(|s| {
                s.has_board = false;
                s.controller = Controller::Uno;
                s.parts.clear();
                s.wires.clear()
            });
            self.fit();
        }
        if ui
            .button("Схема Blink")
            .on_hover_text("Восстановить соединения примера, оставить ваш код")
            .clicked()
        {
            self.tools = Tools {
                color: 3,
                ..Default::default()
            };
            self.change(|s| *s = Scene::blink());
            self.fit();
        }
        if wide {
            ui.add_space((ui.available_size_before_wrap().x - 207.).max(0.));
            if icon_toggle(ui, "Grid2x2", "Точечная сетка", self.grid) {
                self.grid = !self.grid
            }
            ui.separator();
        }
        if !small {
            if small_icon(ui, "ZoomOut", "Уменьшить").clicked() {
                self.zoom_by(1. / 1.25)
            }
            if ui
                .button(format!("{:.0}%", self.zoom * 100.))
                .on_hover_text("Вписать схему")
                .clicked()
            {
                self.fit()
            }
            if small_icon(ui, "ZoomIn", "Увеличить").clicked() {
                self.zoom_by(1.25)
            }
            if wide && small_icon(ui, "Scan", "Вписать схему").clicked() {
                self.fit()
            }
        } else if small_icon(ui, "Scan", "Вписать схему").clicked() {
            self.fit()
        }
    }
    fn shortcuts(&mut self, ui: &Ui) {
        if ui.ctx().wants_keyboard_input()
            || self.tools.drag.is_some()
            || self.tools.bending.is_some()
            || ui.memory(|m| m.top_modal_layer().is_some())
        {
            return;
        }
        if ui.input(|i| i.key_pressed(Key::R) && i.modifiers.is_none()) {
            self.rotate_resistor()
        }
        if ui.input(|i| i.key_pressed(Key::Delete)) {
            self.delete()
        }
        if ui.input(|i| i.modifiers.command && i.key_pressed(Key::Z)) {
            self.history(ui.input(|i| i.modifiers.shift))
        }
        if ui.input(|i| i.modifiers.command && i.key_pressed(Key::Y)) {
            self.history(true)
        }
    }
    pub(in crate::editor::firmware) fn canvas(&mut self, ui: &mut Ui) {
        if self.scope_panel(ui) {
            return;
        }
        self.shortcuts(ui);
        let field_width = ui.available_width();
        Frame::new()
            .inner_margin(Margin::symmetric(8, 3))
            .show(ui, |ui| self.toolbar(ui));
        let (_, r) = ui.allocate_space(vec2(field_width, (ui.available_height() - 32.).max(60.)));
        let res = ui.interact(r, Id::new("uno-circuit"), Sense::click_and_drag());
        self.interact(&res, View::new(r, self.zoom, self.center));
        let v = View::new(r, self.zoom, self.center);
        let pointer = res.hover_pos().map(|pos| v.local(pos));
        let hit = pointer.map_or(Hit::Empty, |p| self.target(p));
        let hover = if let Hit::Pin(h) = hit { Some(h) } else { None };
        let hint = if self.tools.bend.is_some() {
            "Тяните изгиб для перемещения. Del удаляет точку, Alt отключает привязку.".into()
        } else if let Some(h) = hover {
            let name = pin_label(&self.scene, h);
            let level = self
                .sim
                .as_ref()
                .and_then(|s| s.signals.at(h))
                .map(|val| format!("   •   {:.2} В", val as f32 * 5. / 1023.))
                .unwrap_or_default();
            format!("{name}{level}   •   Щёлкните для соединения")
        } else if let Some((from, _)) = &self.tools.pending {
            format!(
                "От {}   •   Укажите контакт или изгиб   •   Esc отменяет",
                pin_label(&self.scene, *from)
            )
        } else if let Some(Selection::Part(i)) = self.tools.selected
            && i != 0
        {
            let part = &self.scene.parts[i - 1];
            if let Some((a, b, _)) = self.scene.seat(part, 0.01) {
                format!(
                    "На плате   •   {} и {}   •   Перетащите для перемещения",
                    bb::name(a.1),
                    bb::name(b.1)
                )
            } else if part.kind == Component::CncShield {
                if self.scene.shield_on_uno(part) {
                    "На Arduino Uno · Перетащите A4988 в гнездо X, Y, Z или A.".into()
                } else {
                    "Перетащите плату на Arduino Uno или подключите контакты вручную.".into()
                }
            } else if part.kind == Component::A4988 {
                if let Some((_, a)) = self.scene.driver_socket(part) {
                    format!(
                        "CNC Shield · Ось {} · Потяните за корпус, чтобы снять драйвер.",
                        sim::cnc::AXES[a as usize]
                    )
                } else {
                    "Установите драйвер на CNC Shield или соедините RST и SLP и подключите питание и сигналы.".into()
                }
            } else if part.kind == Component::Nema17 {
                "Соедините 2B, 2A, 1A и 1B с одноимёнными выводами драйвера.".into()
            } else if part.kind == Component::Breadboard {
                "Соединены a–e и f–j в одном столбце. Каждая шина идёт вдоль платы.".into()
            } else {
                "Перетащите ножки на отверстия или соедините проводами.".into()
            }
        } else if let Some(Selection::Wire(j)) = self.tools.selected {
            let w = &self.scene.wires[j];
            format!(
                "{}  →  {}   •   Тяните провод для изгиба. Del удаляет провод",
                pin_label(&self.scene, w.a),
                pin_label(&self.scene, w.b)
            )
        } else if !self.scene.has_board && self.scene.parts.is_empty() {
            "Перетащите компонент из библиотеки. Чтобы сдвинуть поле, потяните за фон.".into()
        } else {
            "Соедините два контакта щелчками или перетащите компонент на схему.".into()
        };
        let p = ui.painter_at(r);
        p.rect_filled(r, 6., ui.colors().canvas);
        self.paint(&p, v, hover, pointer);
        if r.width() > 540. && v.scale <= 1.8 && self.zoom <= 1.0 {
            let state = if self.running {
                "Симуляция запущена"
            } else if self.sim.is_some() {
                "Пауза"
            } else {
                "Симуляция остановлена"
            };
            let layout = p.layout_no_wrap(state.into(), FontId::proportional(11.), ui.colors().muted);
            let pill = Rect::from_min_size(r.min + vec2(12., 9.), layout.size() + vec2(31., 10.));
            if pill.right() < v.screen([210., 41.]).x - 15.
                && self.center == HOME
                && !self
                    .scene
                    .parts
                    .iter()
                    .any(|c| pill.contains(v.screen(c.pos)))
            {
                p.rect(pill, 5., ui.colors().panel, Stroke::new(1., ui.colors().line), StrokeKind::Inside);
                p.circle_filled(
                    pill.left_center() + vec2(11., 0.),
                    3.,
                    if self.running { ui.colors().good } else { ui.colors().muted },
                );
                p.galley(pill.min + vec2(20., 5.), layout, ui.colors().muted);
            }
        }
        self.drop_component(&res, v, &p);
        p.rect_stroke(r, 6., Stroke::new(1., ui.colors().line), StrokeKind::Inside);
        res.on_hover_cursor(match hit {
            Hit::Pin(_) => CursorIcon::Crosshair,
            Hit::Item(Selection::Wire(_)) => CursorIcon::Grab,
            _ if self.tools.pending.is_some() => CursorIcon::Crosshair,
            _ => CursorIcon::Grab,
        });
        ui.horizontal(|ui| {
            ui.add_space(8.);
            if !ui.input(|i| i.pointer.primary_down()) {
                self.tools.tuning = None;
            }
            if hover.is_some() || !self.properties(ui) {
                ui.add(Label::new(RichText::new(hint).small().color(ui.colors().muted)).truncate());
            }
        });
    }
}

fn icon_toggle(ui: &mut Ui, name: &str, tip: &str, active: bool) -> bool {
    let (r, res) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
    if active || res.hovered() {
        ui.painter()
            .rect_filled(r, 5., if active { ui.colors().active } else { ui.colors().wash });
    }
    icon(ui, name, r.shrink(6.));
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shield_and_drivers_snap_move_undo_and_detach() {
        let scene = Scene::decode(include_str!(
            "../../../../../../examples/CncShield/CncShield.sldrcircuit"
        ))
        .unwrap();
        let mut lab = Lab::new(scene.clone());
        let drag = |lab: &mut Lab, id: usize, delta: Point| {
            let before = lab.scene.clone();
            lab.tools.drag = Some(Drag {
                id,
                from: [0., 0.],
                before: before.clone(),
            });
            lab.drag_part(delta);
            lab.tools.drag = None;
            lab.remember(before);
        };
        drag(&mut lab, 0, [275., -335.]);
        assert!(lab.scene.shield_on_uno(&lab.scene.parts[0]));
        assert_eq!(lab.scene.driver_socket(&lab.scene.parts[1]), Some((0, 0)));
        lab.history(false);
        assert_eq!(lab.scene, scene);
        drag(&mut lab, 1, [155., 125.]);
        assert!(!lab.scene.shield_on_uno(&lab.scene.parts[0]));
        assert_eq!(lab.scene.driver_socket(&lab.scene.parts[1]), Some((0, 0)));
        drag(&mut lab, 1, [-146., -109.]);
        assert_eq!(lab.scene, scene);
        drag(&mut lab, 2, [-164., 15.]);
        assert_eq!(lab.scene.driver_socket(&lab.scene.parts[1]), Some((0, 1)));
        drag(&mut lab, 2, [0., -220.]);
        assert!(lab.scene.driver_socket(&lab.scene.parts[1]).is_none());
    }
    #[test]
    fn wire_palette_recolors_selection_and_new_wires_without_reset() {
        let mut lab = Lab::new(Scene::blink());
        let original = lab.scene.clone();
        lab.start(BLINK, 0., false);
        lab.tools.selected = Some(Selection::Wire(0));
        lab.set_wire_color(5);
        assert!(lab.running);
        let mut expected = original.clone();
        expected.wires[0].color = 5;
        assert_eq!(lab.scene, expected);
        lab.set_wire_color(5);
        lab.history(false);
        assert_eq!(lab.scene, original);
        lab.history(true);
        assert_eq!(lab.scene, expected);
        lab.contact(Pin(0, 2));
        lab.set_wire_color(4);
        lab.contact(Pin(1, 7));
        assert_eq!(lab.scene.wires.last().unwrap().color, 4);
        assert_eq!(lab.scene.wires[0].color, 5);
    }

    #[test]
    fn move_assembly_and_fit_distant_wire() {
        let mut lab = Lab::new(Scene::blink());
        lab.tools.drag = Some(Drag {
            id: 1,
            from: [510., 100.],
            before: lab.scene.clone(),
        });
        lab.drag_part([-2300., -1600.]);
        lab.tools.drag = None;
        assert_eq!(lab.scene.parts[0].pos, [-2314., -1607.]);
        assert!(lab.scene.seat(&lab.scene.parts[2], 0.01).is_some());
        lab.begin_bend(0, [320., 41.]);
        lab.move_bend([4100., -2400.], false);
        lab.end_bend(false);
        assert_eq!(lab.scene.wires[0].via[1], [4100., -2400.]);
        lab.start(BLINK, 0., false);
        assert_eq!(lab.sim.as_ref().unwrap().signals.led[2], 255);

        let mut reopened = Lab::new(Scene::decode(&lab.scene.encode().unwrap()).unwrap());
        let r = Rect::from_min_size(Pos2::ZERO, vec2(880., 610.));
        let v = View::new(r, reopened.zoom, reopened.center);
        for id in 0..=reopened.scene.parts.len() {
            let b = bounds(&reopened.scene, id);
            for p in [b.min, b.max] {
                assert!(r.contains(v.screen(p.into())));
            }
        }
        for w in &reopened.scene.wires {
            for &pt in &w.via {
                assert!(r.contains(v.screen(pt)));
            }
        }
        let cursor = pos2(128., 177.);
        reopened.zoom_to(v, r, cursor, 2.);
        let next = View::new(r, reopened.zoom, reopened.center);
        assert!(next.screen(v.local(cursor)).distance(cursor) < 0.01);
        reopened.reveal(1);
        assert!(reopened.zoom >= 1.);
        assert!(
            View::new(r, reopened.zoom, reopened.center)
                .screen(bounds(&reopened.scene, 1).center().into())
                .distance(r.center())
                < 0.01
        );
    }

    #[test]
    fn jumper_is_draggable_over_sockets() {
        let mut lab = Lab::new(Scene::blink());
        let mid = at(&lab.scene, Pin(1, 142));
        assert!(matches!(lab.target(mid), Hit::Item(Selection::Wire(2))));
        lab.click(mid);
        lab.click(at(&lab.scene, Pin(1, 139)));
        assert_eq!(lab.tools.pending, Some((Pin(1, 139), vec![])));
        assert!(matches!(lab.target(mid), Hit::Pin(Pin(1, 142))));
    }
    #[test]
    fn assemble_from_contacts_and_drag() {
        let mut lab = Lab::new(Scene::blink());
        lab.scene.wires.clear();
        let target = lab.scene.parts[2].pos;
        lab.scene.parts[2].pos = [130., 411.];
        lab.tools.drag = Some(Drag {
            id: 3,
            from: [130., 411.],
            before: lab.scene.clone(),
        });
        lab.drag_part([target[0] + 5., target[1] - 3.]);
        assert_eq!(lab.scene.parts[2].pos, target);
        lab.tools.drag = None;
        for pin in [
            Pin(0, 13),
            Pin(1, 3),
            Pin(0, uno::GND1),
            Pin(1, 164),
            Pin(1, 139),
            Pin(1, 146),
        ] {
            lab.click(at(&lab.scene, pin));
        }
        assert_eq!(lab.scene.wires.len(), 3);
        lab.tools.drag = Some(Drag {
            id: 1,
            from: [470., 100.],
            before: lab.scene.clone(),
        });
        lab.drag_part([430., 120.]);
        assert_eq!(lab.scene.parts[2].pos, [target[0] - 40., target[1] + 20.]);
        lab.tools.drag = None;
        lab.start(BLINK, 0., false);
        assert_eq!(lab.sim.as_ref().unwrap().signals.led[2], 255);
        lab.click([425., 196.]);
        lab.cancel();
        lab.tools.selected = Some(Selection::Wire(0));
        lab.delete();
        lab.start(BLINK, 0., false);
        assert_eq!(lab.sim.as_ref().unwrap().signals.led[2], 0);
    }
}
