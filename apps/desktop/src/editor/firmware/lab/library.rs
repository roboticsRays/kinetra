use super::canvas::{HOME, View};
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Entry {
    kind: Item,
    title: &'static str,
    detail: &'static str,
    keywords: &'static str,
}
const CATALOG: [Entry; 23] = [
    Entry {
        kind: Item::Board(Controller::Uno),
        title: "Arduino Uno",
        detail: "Rev3 · ATmega328P",
        keywords: "ардуино уно r3 контроллер",
    },
    Entry {
        kind: Item::Board(Controller::Nano),
        title: "Arduino Nano",
        detail: "Classic · ATmega328P",
        keywords: "nano нано ардуино контроллер A6 A7",
    },
    Entry {
        kind: Item::Device(Component::Breadboard),
        title: "Макетная плата",
        detail: "170 гнёзд + 4 шины",
        keywords: "breadboard макетка 238",
    },
    Entry {
        kind: Item::Device(Component::Led),
        title: "Светодиод",
        detail: "Красный · 5 мм",
        keywords: "led диод",
    },
    Entry {
        kind: Item::Device(Component::Resistor),
        title: "Резистор",
        detail: "330 Ом · 0,25 Вт",
        keywords: "resistor ohm сопротивление",
    },
    Entry {
        kind: Item::Device(Component::Ceramic),
        title: "Конденсатор",
        detail: "Керамика · 100 нФ",
        keywords: "capacitor ceramic емкость ёмкость неполярный керамический 104",
    },
    Entry {
        kind: Item::Device(Component::Electrolytic),
        title: "Электролит",
        detail: "Полярный · 100 мкФ",
        keywords: "capacitor electrolytic конденсатор емкость ёмкость электролитический",
    },
    Entry {
        kind: Item::Device(Component::Pot),
        title: "Потенциометр",
        detail: "Линейный · 10 кОм",
        keywords: "potentiometer pot регулятор переменный резистор",
    },
    Entry {
        kind: Item::Device(Component::LineSensor),
        title: "Датчик линии",
        detail: "ИК · аналоговый AO",
        keywords: "line sensor follower отражение оптический ик датчик черной чёрной линии трек робот",
    },
    Entry {
        kind: Item::Device(Component::L298N),
        title: "L298N",
        detail: "Драйвер моторов",
        keywords: "motor driver модуль мост двигатель мотор двухканальный",
    },
    Entry {
        kind: Item::Device(Component::TtMotor),
        title: "Мотор TT",
        detail: "DC · редуктор 1:48",
        keywords: "gearbox geared motor TT DC motor жёлтый желтый пластиковый вал двигатель постоянного тока мотор постоянного тока мотор-редуктор моторедуктор 3–6 В",
    },
    Entry {
        kind: Item::Device(Component::Ws2812b),
        title: "Адресная лента",
        detail: "WS2812B · 8 RGB",
        keywords: "лента светодиодная светодиоды neopixel led strip rgb ws2812b",
    },
    Entry {
        kind: Item::Device(Component::HcSr04),
        title: "HC-SR04",
        detail: "УЗ · 2–400 см",
        keywords: "датчик расстояния ультразвуковой дальномер расстояние sonar hc sr04 hcsr04 ultrasonic distance trig echo препятствия",
    },
    Entry {
        kind: Item::Device(Component::Nema17),
        title: "NEMA 17",
        detail: "Шаговый · 1,8°",
        keywords: "nema17 нема17 нема 17 мотор шаговый двигатель stepper cnc чпу",
    },
    Entry {
        kind: Item::Device(Component::A4988),
        title: "A4988",
        detail: "Драйвер · STEP/DIR",
        keywords: "stepstick драйвер шагового мотора nema17 nema 17 cnc чпу driver",
    },
    Entry {
        kind: Item::Device(Component::CncShield),
        title: "CNC Shield V3",
        detail: "Uno · 4 оси",
        keywords: "плата расширения шилд шильд чпу arduino щит cncshield a4988 nema17 nema 17",
    },
    Entry {
        kind: Item::Device(Component::N20),
        title: "Мотор N20",
        detail: "DC · 6 В · 300 об/мин",
        keywords: "двигатель мотор постоянного тока редуктор motor gear n20",
    },
    Entry {
        kind: Item::Device(Component::Sg90),
        title: "Серво SG90",
        detail: "Микросерво · 180°",
        keywords: "серводвигатель сервопривод сервомотор servo 9g sg90",
    },
    Entry {
        kind: Item::Device(Component::Mg996),
        title: "Серво MG996",
        detail: "Металл · 180°",
        keywords: "серводвигатель сервопривод сервомотор servo mg996r",
    },
    Entry {
        kind: Item::Device(Component::Supply),
        title: "Источник питания",
        detail: "DC · 5 В · 10 Вт",
        keywords: "блок питания voltage power supply батарея напряжение мощность",
    },
    Entry {
        kind: Item::Device(Component::Voltmeter),
        title: "Вольтметр",
        detail: "DC · Параллельно",
        keywords: "прибор измерение напряжение вольты мультиметр voltmeter voltage dc",
    },
    Entry {
        kind: Item::Device(Component::Ammeter),
        title: "Амперметр",
        detail: "DC · Последовательно",
        keywords: "прибор измерение ток амперы миллиамперы мультиметр ammeter current dc",
    },
    Entry {
        kind: Item::Device(Component::Oscilloscope),
        title: "Осциллограф",
        detail: "2 канала · A, B, GND",
        keywords: "прибор измерение осцилограф график сигнал напряжение время шим pwm scope oscilloscope",
    },
];

fn card(ui: &mut Ui, entry: Entry, short: bool) -> Response {
    let (r, res) = ui.allocate_exact_size(
        vec2(ui.available_width(), if short { 44. } else { 46. }),
        Sense::click_and_drag(),
    );
    res.dnd_set_drag_payload(entry);
    let p = ui.painter();
    if res.hovered() || res.dragged() {
        p.rect_filled(r, 6., ui.colors().active);
    }
    p.hline(r.x_range(), r.bottom(), Stroke::new(1., ui.colors().wash));
    let thumb = if short { 40. } else { 51. };
    paint::thumbnail(
        p,
        Rect::from_center_size(
            r.left_center() + vec2(thumb * 0.5 + 1., 0.),
            vec2(thumb, thumb * 0.79),
        ),
        entry.kind,
    );
    let left = r.left_center() + vec2(thumb + 10., 0.);
    label(
        ui,
        left - vec2(0., 10.),
        Align2::LEFT_CENTER,
        entry.title,
        if short { 12. } else { 13.5 },
        ui.colors().ink,
    );
    label(
        ui,
        left + vec2(0., 11.),
        Align2::LEFT_CENTER,
        entry.detail,
        if short { 10.5 } else { 11.5 },
        ui.colors().muted,
    );
    label(
        ui,
        r.right_center() - vec2(9., 0.),
        Align2::CENTER_CENTER,
        "+",
        18.,
        BLUE,
    );
    res.on_hover_cursor(CursorIcon::Grab)
        .on_hover_text(if matches!(entry.kind, Item::Board(_)) {
            "Один контроллер на скетч. Совместимые соединения сохраняются при замене платы."
        } else {
            "Перетащите на схему или нажмите для добавления"
        })
}

impl Lab {
    pub(super) fn designation(&self, id: usize) -> (String, String) {
        Self::device_label(&self.scene, id)
    }
    pub(in crate::editor::firmware) fn device_label(scene: &Scene, id: usize) -> (String, String) {
        if id == 0 {
            return ("A1".into(), scene.controller.title().into());
        }
        let kind = scene.parts[id - 1].kind;
        let n = scene.parts[..id]
            .iter()
            .filter(|p| {
                p.kind == kind || p.kind.dc() && kind.dc() || p.kind.servo() && kind.servo()
            })
            .count();
        let part = &scene.parts[id - 1];
        let (prefix, caption) = match kind {
            Component::Breadboard => ("BB", "Макетная плата".into()),
            Component::Resistor => ("R", properties::nominal(part)),
            Component::Led => ("LED", "Красный".into()),
            Component::Pot => (
                "RV",
                format!("10 кОм · {}%", (part.value * 100 + 511) / 1023),
            ),
            Component::Ceramic => ("C", properties::nominal(part)),
            Component::Electrolytic => ("CP", properties::nominal(part)),
            Component::Ws2812b => ("HL", format!("WS2812B · {}", part.value)),
            Component::L298N => ("U", "L298N".into()),
            Component::Oscilloscope => ("OSC", "Осциллограф".into()),
            Component::Voltmeter => ("PV", "Вольтметр".into()),
            Component::Ammeter => ("PA", "Амперметр".into()),
            Component::Supply => (
                "PS",
                format!(
                    "{} В · {} Вт",
                    part.mv() as f32 / 1000.,
                    part.rating() as f32 / 1000.
                ),
            ),
            Component::Nema17 => ("ST", format!("NEMA 17 · {} шаг/об", part.value)),
            Component::A4988 => (
                "DRV",
                format!("A4988 · 1/{}", sim::cnc::MICRO[part.value as usize]),
            ),
            Component::CncShield => ("CNC", "CNC Shield V3".into()),
            Component::N20 => ("M", "Мотор N20".into()),
            Component::Sg90 => ("SV", "Серво SG90".into()),
            Component::Mg996 => ("SV", "Серво MG996".into()),
            Component::TtMotor => ("M", "Мотор TT".into()),
            Component::LineSensor => ("LS", "Датчик линии".into()),
            Component::HcSr04 => ("US", "HC-SR04".into()),
            _ => ("X", "Компонент".into()),
        };
        (format!("{prefix}{n}"), caption)
    }
    pub(in crate::editor::firmware) fn library(&mut self, ctx: &Context) -> bool {
        let mut open = true;
        let short = ctx.screen_rect().width() < 1200. || ctx.available_rect().height() < 570.;
        let width = if short { 204. } else { 234. };
        SidePanel::left("uno-components")
            .exact_width(width)
            .resizable(false)
            .frame(panel_frame(ctx, 11))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Компоненты").strong().size(16.).color(ui.colors().ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if small_icon(ui, "PanelLeft", "Скрыть библиотеку").clicked()
                        {
                            open = false
                        }
                    });
                });
                Frame::new()
                    .inner_margin(5)
                    .corner_radius(6.)
                    .stroke(Stroke::new(1., ui.colors().line))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(16.), Sense::hover());
                            icon(ui, "Search", r);
                            let width =
                                ui.available_width() - if self.query.is_empty() { 0. } else { 30. };
                            ui.add(
                                TextEdit::singleline(&mut self.query)
                                    .font(FontId::proportional(12.5))
                                    .hint_text("Поиск компонентов")
                                    .frame(false)
                                    .desired_width(width),
                            );
                            if !self.query.is_empty() && ui.small_button("×").clicked() {
                                self.query.clear()
                            }
                        })
                    });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    let count = self.scene.parts.len() + usize::from(self.scene.has_board);
                    for (tab, name) in [
                        (false, format!("Каталог  {}", CATALOG.len())),
                        (true, format!("На схеме  {count}")),
                    ] {
                        if ui
                            .selectable_label(self.placed == tab, RichText::new(name).size(12.))
                            .clicked()
                        {
                            self.placed = tab;
                            self.query.clear();
                        }
                    }
                });
                ScrollArea::vertical()
                    .id_salt(("uno-catalog", self.placed))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let query = self.query.trim().to_lowercase();
                        if !self.placed {
                            let found: Vec<_> = CATALOG
                                .iter()
                                .copied()
                                .filter(|e| {
                                    format!("{} {} {}", e.title, e.detail, e.keywords)
                                        .to_lowercase()
                                        .contains(&query)
                                })
                                .collect();
                            if found.is_empty() {
                                ui.small("Ничего не найдено");
                            }
                            for item in found {
                                if card(ui, item, short).clicked() {
                                    self.add(item.kind)
                                }
                            }
                            return;
                        }
                        if self.scene.parts.is_empty() && !self.scene.has_board {
                            ui.small("На схеме пока нет деталей");
                        }
                        for id in usize::from(!self.scene.has_board)..=self.scene.parts.len() {
                            let (prefix, caption) = self.designation(id);
                            let kind = if id == 0 {
                                Item::Board(self.scene.controller)
                            } else {
                                Item::Device(self.scene.parts[id - 1].kind)
                            };
                            let entry = CATALOG.iter().find(|e| e.kind == kind);
                            let title = entry.map_or("", |e| e.title);
                            if !format!("{prefix} {caption} {title}")
                                .to_lowercase()
                                .contains(&query)
                            {
                                continue;
                            }
                            let active = self.tools.selected == Some(Selection::Part(id));
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), if short { 24. } else { 30. }),
                                Sense::click(),
                            );
                            if active || response.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    5.,
                                    if active { ui.colors().active } else { ui.colors().wash },
                                );
                            }
                            let c = if active { ui.colors().accent } else { ui.colors().ink };
                            label(
                                ui,
                                rect.left_center() + vec2(6., 0.),
                                Align2::LEFT_CENTER,
                                &prefix,
                                11.5,
                                ui.colors().muted,
                            );
                            label(
                                ui,
                                rect.left_center() + vec2(54., 0.),
                                Align2::LEFT_CENTER,
                                &caption,
                                13.,
                                c,
                            );
                            if id > 0 && self.scene.parts[id - 1].kind == Component::Led {
                                ui.painter().circle_filled(
                                    rect.right_center() - vec2(11., 0.),
                                    6.,
                                    COLORS[0],
                                );
                            }
                            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.tools.selected = Some(Selection::Part(id));
                                self.tools.pending = None;
                                self.tools.bend = None;
                                self.reveal(id);
                            }
                        }
                    });
            });
        open
    }
    // A drag is previewed without mutating the document. Commit once on release.
    pub(super) fn drop_component(&mut self, res: &Response, v: View, p: &Painter) {
        let Some(entry) = res.dnd_hover_payload::<Entry>() else {
            return;
        };
        let Some(cursor) = res.ctx.pointer_interact_pos() else {
            return;
        };
        let pos = self.placement(entry.kind, v.local(cursor));
        if res.dnd_release_payload::<Entry>().is_some() {
            self.insert(entry.kind, pos);
            res.ctx.request_repaint();
        } else {
            res.ctx.set_cursor_icon(CursorIcon::Grabbing);
            paint::ghost(p, v, pos, entry.kind);
        }
    }
    fn placement(&self, kind: Item, cursor: Point) -> Point {
        let kind = match kind {
            Item::Device(k) => k,
            Item::Board(c) => return (Pos2::from(cursor) - Vec2::from(c.size()) * 0.5).into(),
        };
        let mut part = Part::new(kind, cursor);
        let size = part.size();
        part.pos = (Pos2::from(cursor) - Vec2::from(size) * 0.5).into();
        if let Some(pos) = self.scene.snap_cnc(&part, None) {
            return pos;
        }
        self.scene.seat(&part, 13.5).map_or(part.pos, |(_, _, p)| p)
    }
    fn insert(&mut self, kind: Item, pos: Point) {
        self.tools.pending = None;
        self.tools.bend = None;
        self.hand = false;
        if let Item::Device(kind) = kind {
            self.tools.selected = Some(Selection::Part(self.scene.parts.len() + 1));
            self.change(|s| s.parts.push(Part::new(kind, pos)));
        } else if let Item::Board(board) = kind {
            if self
                .scene
                .wires
                .iter()
                .flat_map(|w| [w.a, w.b])
                .any(|Pin(id, k)| id == 0 && !board.accepts(k) && !board.accepts(uno::net(k)))
            {
                self.fail("Отключите провода от контактов, которых нет на новой плате.".into());
                return;
            }
            self.tools.selected = Some(Selection::Part(0));
            self.change(|s| {
                for w in &mut s.wires {
                    for pin in [&mut w.a, &mut w.b] {
                        if pin.0 == 0 && !board.accepts(pin.1) {
                            pin.1 = uno::net(pin.1);
                        }
                    }
                }
                s.controller = board;
                s.has_board = true;
                s.board = pos;
            });
        }
    }
    pub(super) fn add(&mut self, kind: Item) {
        if kind == Item::Device(Component::CncShield) {
            let pos = sim::cnc::on_uno(self.scene.board);
            if self
                .scene
                .snap_cnc(&Part::new(Component::CncShield, pos), None)
                .is_some()
            {
                self.insert(kind, pos);
                self.reveal(self.scene.parts.len());
                return;
            }
        }
        let pos = if let Item::Device(kind) = kind {
            let size = Vec2::from(Part::new(kind, [0., 0.]).size());
            let mut spot = HOME - size * 0.5;
            let mut best = f32::INFINITY;
            // Keep click-to-add visible and clear of existing bodies. Dragging
            // remains available for intentional overlap, e.g. on a breadboard.
            for y in 0..=24 {
                for x in 0..=40 {
                    let center = pos2(50. + x as f32 * 20., 20. + y as f32 * 20.);
                    let candidate = Rect::from_center_size(center, size);
                    if !Rect::from_min_max(pos2(8., 8.), pos2(892., 512.)).contains_rect(candidate)
                    {
                        continue;
                    }
                    let area = candidate.expand(8.).translate(self.center - HOME);
                    let score = center.distance_sq(HOME);
                    if score < best
                        && !(usize::from(!self.scene.has_board)..=self.scene.parts.len())
                            .any(|i| area.intersects(super::canvas::bounds(&self.scene, i)))
                    {
                        best = score;
                        spot = candidate.min;
                    }
                }
            }
            if !best.is_finite() {
                let edge = (usize::from(!self.scene.has_board)..=self.scene.parts.len())
                    .map(|i| super::canvas::bounds(&self.scene, i).right())
                    .fold(self.center.x, f32::max);
                spot.x = HOME.x + edge - self.center.x + 16.;
            }
            spot.into()
        } else if self.scene.has_board {
            if kind != Item::Board(self.scene.controller) {
                self.insert(kind, self.scene.board);
                self.reveal(0);
                return;
            }
            self.tools.pending = None;
            self.tools.bend = None;
            self.tools.selected = Some(Selection::Part(0));
            self.reveal(0);
            return;
        } else {
            uno::HOME
        };
        // A click adds to the user's current workspace, just like a drop.
        let shift = self.center - HOME;
        self.insert(kind, (Pos2::from(pos) + shift).into());
        if let Some(Selection::Part(id)) = self.tools.selected {
            self.reveal(id);
        }
    }
}
