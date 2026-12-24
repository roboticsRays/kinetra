use super::*;

pub(in crate::editor) const DRIVER: [&str; 13] = [
    "VS", "GND", "+5V", "ENA", "IN1", "IN2", "IN3", "IN4", "ENB", "OUT1", "OUT2", "OUT3", "OUT4",
];
pub(in crate::editor) const STRIP: [&str; 6] = ["+5V", "DIN", "GND", "+5V", "DOUT", "GND"];
const OHM: [&str; 3] = ["Ом", "кОм", "МОм"];
const FARAD: [&str; 4] = ["пФ", "нФ", "мкФ", "мФ"];
const RES: &[u64] = &[
    100, 220, 330, 470, 1000, 2200, 4700, 10_000, 47_000, 100_000, 1_000_000,
];
const CAP: &[u64] = &[
    22,
    100,
    1000,
    10_000,
    100_000,
    1_000_000,
    4_700_000,
    10_000_000,
    47_000_000,
    100_000_000,
    470_000_000,
    1_000_000_000,
];
fn units(kind: Component) -> &'static [&'static str] {
    if kind == Component::Resistor {
        &OHM
    } else {
        &FARAD
    }
}
fn engineering(kind: Component, v: u64) -> usize {
    (0..units(kind).len())
        .rev()
        .find(|&i| v >= 1000u64.pow(i as u32))
        .unwrap_or(0)
}
fn format_value(kind: Component, v: u64) -> String {
    let i = engineering(kind, v);
    let scaled = v as f64 / 1000f64.powi(i as i32);
    format!("{} {}", scaled, units(kind)[i])
}
pub(in crate::editor) fn nominal(part: &Part) -> String {
    format_value(part.kind, part.value)
}

pub(super) fn reading(kind: Component, value: Option<f64>) -> (String, &'static str) {
    let v = kind == Component::Voltmeter;
    let Some(x) = value else {
        return ("—".into(), if v { "В" } else { "А" });
    };
    let x = if x.abs() < 1e-10 { 0. } else { x };
    let (n, unit) = if x != 0. && x.abs() < 0.000999995 && !v {
        (x * 1e6, "мкА")
    } else if x != 0. && x.abs() < 0.999995 {
        (x * 1000., if v { "мВ" } else { "мА" })
    } else {
        (x, if v { "В" } else { "А" })
    };
    let precision = if n.abs() < 10. {
        3
    } else if n.abs() < 100. {
        2
    } else {
        1
    };
    (format!("{n:.precision$}"), unit)
}

impl Lab {
    pub(in crate::editor::firmware) fn adjust(
        &mut self,
        id: usize,
        value: u64,
        mv: Option<u32>,
        dragging: bool,
    ) {
        let part = &self.scene.parts[id - 1];
        let value = value.clamp(*part.value_range().start(), *part.value_range().end());
        if part.value == value && part.millivolts == mv {
            return;
        }
        let live = matches!(part.kind, Component::Pot | Component::Resistor)
            || part.kind.dc()
            || part.kind.servo()
            || part.kind == Component::Supply;
        if self.tools.tuning != Some(id) {
            self.record(self.scene.clone());
        }
        self.tools.tuning = dragging.then_some(id);
        self.scene.parts[id - 1].value = value;
        self.scene.parts[id - 1].millivolts = mv;
        if live { self.advance(0) } else { self.stop() }
    }
    pub(super) fn properties(&mut self, ui: &mut Ui) -> bool {
        let Some(Selection::Part(id)) = self.tools.selected else {
            return false;
        };
        if id == 0 || self.tools.pending.is_some() {
            return false;
        }
        let part = &self.scene.parts[id - 1];
        let kind = part.kind;
        use Component::*;
        if kind == Oscilloscope {
            self.scope_controls(ui, id);
            return true;
        }
        if matches!(kind, Voltmeter | Ammeter) {
            let (prefix, name) = self.designation(id);
            ui.colored_label(ui.colors().accent, RichText::new(prefix).strong());
            ui.label(name);
            ui.separator();
            let measure = self.sim.as_ref().and_then(|s| s.signals.meter[id - 1]);
            if measure.is_some() {
                let (n, unit) = reading(kind, measure);
                ui.label(RichText::new(format!("{n} {unit}")).strong().monospace());
            }
            let tip = match (kind, self.sim.is_some() && measure.is_none()) {
                (Voltmeter, true) => "Нет показания. Проверьте подключение обоих щупов.",
                (Ammeter, true) => "Проверьте клеммы и уберите провод в обход прибора.",
                (Voltmeter, false) => "Подключите параллельно участку цепи.",
                _ => "Подключите последовательно, в разрыв ветви.",
            };
            ui.add(Label::new(RichText::new(tip).small().color(ui.colors().muted)).truncate());
            return true;
        }
        if !matches!(
            kind,
            Pot | Resistor
                | LineSensor
                | HcSr04
                | Ceramic
                | Electrolytic
                | CncShield
                | A4988
                | Nema17
                | L298N
                | Ws2812b
                | TtMotor
                | N20
                | Supply
                | Sg90
                | Mg996
        ) {
            return false;
        }
        let mut value = part.value;
        let mut mv = part.millivolts;
        let mut dragging = false;
        let (prefix, _) = self.designation(id);
        ui.spacing_mut().item_spacing.x = 6.;
        ui.colored_label(ui.colors().accent, RichText::new(prefix).strong());
        ui.separator();
        let wide = ui.available_width() > 430.;
        ui.push_id(("part-value", id, kind), |ui| match kind {
            Resistor | Ceramic | Electrolytic => {
                let resistor = kind == Resistor;
                if wide {
                    ui.label(if resistor {
                        "Сопротивление"
                    } else {
                        "Ёмкость"
                    });
                }
                let mut unit = self
                    .tools
                    .unit
                    .filter(|t| t.0 == id && t.1 == kind)
                    .map_or_else(|| engineering(kind, value), |t| t.2);
                let mut scalar = value as f64 / 1000f64.powi(unit as i32);
                let speed = if scalar < 10. { 0.01 } else { 1. };
                let response = ui.add(
                    DragValue::new(&mut scalar)
                        .speed(speed)
                        .range(0.0..=100_000_000_000.0)
                        .max_decimals(9)
                        .custom_parser(|s| {
                            s.replace(',', ".")
                                .parse::<f64>()
                                .ok()
                                .filter(|v| v.is_finite())
                        }),
                );
                dragging = response.dragged();
                response.on_hover_text("Щёлкните для ввода или потяните мышью");
                let list = units(kind);
                ComboBox::from_id_salt("units")
                    .width(68.)
                    .selected_text(list[unit])
                    .show_ui(ui, |ui| {
                        for (i, u) in list.iter().enumerate() {
                            ui.selectable_value(&mut unit, i, *u);
                        }
                    });
                self.tools.unit = Some((id, kind, unit));
                value = (scalar * 1000f64.powi(unit as i32)).round() as u64;
                ui.menu_button("Номиналы", |ui| {
                    for &v in if resistor { RES } else { CAP } {
                        if ui
                            .selectable_label(part.value == v, format_value(kind, v))
                            .clicked()
                        {
                            value = v;
                            self.tools.unit = None;
                            ui.close_menu();
                        }
                    }
                });
                if ui.available_width() > 120. && kind == Electrolytic {
                    ui.small("Полярный");
                }
            }
            HcSr04 => {
                ui.label("HC-SR04 · 2–400 см");
                if wide {
                    ui.small("TRIG ≥ 10 мкс · ECHO 58 мкс/см · Вперёд по +Y");
                }
            }
            LineSensor => {
                ui.label("AO · Белый 0 → Чёрный 1023");
                if wide {
                    ui.small("Оптика вниз · До 15 мм от пола в CAD");
                }
            }
            Pot => {
                if wide {
                    ui.label("Положение");
                }
                ui.visuals_mut().widgets.inactive.bg_fill = ui.colors().pair(Color32::from_rgb(210, 225, 249), ui.colors().border);
                ui.visuals_mut().widgets.inactive.fg_stroke = Stroke::new(1.7, ui.colors().accent);
                ui.visuals_mut().selection.bg_fill = ui.colors().accent;
                if wide {
                    ui.spacing_mut().slider_width = 165.;
                }
                let mut percent = value as f64 * 100. / 1023.;
                let res = ui.add(
                    Slider::new(&mut percent, 0.0..=100.0)
                        .trailing_fill(true)
                        .suffix(" %")
                        .max_decimals(1),
                );
                dragging = res.dragged();
                if res.changed() {
                    value = (percent * 10.23).round() as u64;
                }
                if ui.available_width() > 113. {
                    let text = self
                        .sim
                        .as_ref()
                        .and_then(|sim| sim.signals.at(Pin(id, 0)))
                        .map_or_else(
                            || "10 кОм".into(),
                            |adc| format!("10 кОм  ·  {:.2} В", adc as f32 * 5. / 1023.),
                        );
                    ui.small(text).on_hover_text("Напряжение ползунка W");
                }
            }
            TtMotor | N20 | Supply => {
                let supply = kind == Supply;
                let compact = ui.available_width() < 535.;
                if !compact {
                    ui.label(match kind {
                        TtMotor => "Мотор TT · 1:48",
                        N20 => "Мотор N20",
                        _ => "Источник DC",
                    });
                }
                if wide {
                    ui.label("Напряжение");
                }
                let scaled = |ui: &mut Ui, current: u32, min: u32, max: u32, suffix: &str| {
                    let mut n = current as f64 / 1000.;
                    let response = ui.add(
                        DragValue::new(&mut n)
                            .range(min as f64 / 1000. ..=max as f64 / 1000.)
                            .speed(0.05)
                            .custom_parser(|s| {
                                s.replace(',', ".")
                                    .parse::<f64>()
                                    .ok()
                                    .filter(|v| v.is_finite())
                            })
                            .max_decimals(3)
                            .suffix(suffix),
                    );
                    let next = (n * 1000.).round() as u32;
                    (next, response)
                };
                let (volts, r) = scaled(ui, part.mv(), if supply { 0 } else { 100 }, 48_000, " В");
                if r.changed() {
                    mv = Some(volts);
                }
                dragging = r.dragged();
                r.on_hover_text(if supply {
                    "Выходное напряжение источника"
                } else {
                    "Напряжение, при котором указаны обороты холостого хода"
                });
                if supply {
                    if wide {
                        ui.label("Мощность");
                    }
                    let (power, r) = scaled(ui, part.rating() as u32, 1, 1_000_000, " Вт");
                    if r.changed() {
                        value = u64::from(power);
                    }
                    dragging |= r.dragged();
                    r.on_hover_text("При превышении заданной мощности выход отключается");
                    if let Some(sim) = &self.sim {
                        let trip = sim.signals.overload[id - 1];
                        if trip {
                            ui.colored_label(ERROR, "Перегрузка");
                        } else if !compact {
                            ui.small(format!("Нагрузка ≈ {:.2} Вт", sim.signals.load_w[id - 1]));
                        }
                    }
                } else {
                    if wide {
                        ui.label("Обороты");
                    }
                    let mut rpm = part.rating();
                    let r = ui.add(
                        DragValue::new(&mut rpm)
                            .range(1..=100_000)
                            .suffix(" об/мин"),
                    );
                    dragging |= r.dragged();
                    if r.changed() {
                        value = rpm;
                    }
                    r.on_hover_text(
                        "Частота вращения выходного вала без нагрузки при номинальном напряжении",
                    );
                    if let Some(sim) = &self.sim {
                        let motor = sim.motors[id - 1];
                        if let Some(v) = motor.voltage {
                            ui.monospace(format!("{v:+.2} В"));
                        } else if wide {
                            ui.small("Нет питания");
                        }
                        if !compact {
                            ui.label(motor_readout(motor));
                        }
                    }
                }
            }
            Sg90 | Mg996 => {
                if wide {
                    ui.label(if kind == Sg90 {
                        "Серво SG90"
                    } else {
                        "Серво MG996"
                    });
                }
                ui.label("Угол");
                let r = ui.add(Slider::new(&mut value, 0..=180).suffix("°"));
                dragging = r.dragged();
                r.on_hover_text(
                    "Начальный угол. При наличии команды Servo.write положение задаёт скетч.",
                );
                if let Some(sim) = &self.sim {
                    if sim.signals.unpowered[id - 1] {
                        ui.small("Нет питания");
                    } else if let Some(target) = sim.signals.servo_target[id - 1] {
                        ui.small(format!("Скетч → {target}°"));
                    } else {
                        ui.small("Вручную");
                    }
                } else if wide {
                    ui.small("S · V+ · GND");
                }
            }
            Nema17 => {
                ui.label("Шагов на оборот");
                for n in [200, 400] {
                    ui.selectable_value(&mut value, n, n.to_string());
                }
                ui.small(if value == 200 { "1,8°" } else { "0,9°" });
                if let Some(s) = &self.sim {
                    ui.monospace(format!("{:.2}°", s.angles[id - 1]));
                }
            }
            A4988 => {
                ui.label("Микрошаг");
                for (n, d) in sim::cnc::MICRO.iter().enumerate() {
                    ui.selectable_value(
                        &mut value,
                        n as u64,
                        if n == 0 { "1".into() } else { format!("1/{d}") },
                    )
                    .on_hover_text("Уровни на проводах MS1–MS3 имеют приоритет");
                }
                if let Some((_, a)) = self.scene.driver_socket(part) {
                    ui.small(format!("Ось {}", sim::cnc::AXES[a as usize]));
                }
                if let Some(s) = &self.sim
                    && let Some(d) = s.signals.steppers.iter().find(|d| d.driver == id - 1)
                {
                    ui.small(if s.signals.unpowered[id - 1] {
                        "Нет питания"
                    } else if d.motor.is_none() {
                        "Нет мотора"
                    } else if d.enabled {
                        "Включён"
                    } else {
                        "Отключён"
                    });
                }
            }
            CncShield => {
                ui.label("Ось A");
                for (n, name) in ["D12/D13", "Копия X", "Копия Y", "Копия Z"]
                    .iter()
                    .enumerate()
                {
                    ui.selectable_value(&mut value, n as u64, *name);
                }
                if wide {
                    ui.small(if self.scene.shield_on_uno(part) {
                        "На Uno"
                    } else {
                        "Отдельно"
                    });
                }
            }
            L298N => {
                if wide {
                    ui.label("Перемычки");
                }
                for (mask, label) in [(1, "ENA"), (2, "ENB")] {
                    let mut on = value & mask != 0;
                    if ui
                        .checkbox(&mut on, label)
                        .on_hover_text(
                            "Включено постоянно. Для управления через контакт снимите перемычку.",
                        )
                        .changed()
                    {
                        value ^= mask;
                    }
                }
                if let Some(sim) = &self.sim {
                    if sim.signals.unpowered[id - 1] {
                        ui.small("Нет питания");
                    } else {
                        for (name, k) in [("A", 9), ("B", 11)] {
                            let v = |p| sim.signals.at(Pin(id, p)).unwrap_or(0) as i32;
                            ui.small(format!(
                                "{name}  {:+}%",
                                (v(k) - v(k + 1)) * 100 / v(0).max(1)
                            ));
                        }
                    }
                } else if ui.available_width() > 140. {
                    ui.small("Снимите для ШИМ");
                }
            }
            Ws2812b => {
                ui.label("Пиксели");
                let response = ui.add(DragValue::new(&mut value).range(1..=64));
                dragging = response.dragged();
                if let Some(sim) = &self.sim {
                    ui.small(if sim.signals.unpowered[id - 1] {
                        "Нет питания"
                    } else if sim.pixels(id - 1).is_empty() {
                        "Нет данных DIN"
                    } else {
                        "Данные DIN"
                    });
                } else if ui.available_width() > 130. {
                    ui.small("WS2812B · 5 В");
                }
            }
            _ => unreachable!(),
        });
        self.adjust(id, value, mv, dragging);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_resistance_updates_both_meters_without_reset() {
        let scene = Scene::decode(include_str!(
            "../../../../../../examples/Meters/Meters.sldrcircuit"
        ))
        .unwrap();
        let mut lab = Lab::new(scene);
        lab.start(
            include_str!("../../../../../../examples/Meters/Meters.ino"),
            0.,
            false,
        );
        assert!(lab.running);
        let before = lab.sim.as_ref().unwrap().millis;
        lab.adjust(3, 2000, None, false);
        let sim = lab.sim.as_ref().unwrap();
        assert!(lab.running);
        assert_eq!(sim.millis, before);
        assert_eq!(
            reading(Component::Ammeter, sim.signals.meter[0]),
            ("2.500".into(), "мА")
        );
        assert_eq!(
            reading(Component::Voltmeter, sim.signals.meter[1]),
            ("5.000".into(), "В")
        );
    }
    #[test]
    fn catalog_edits_survive_undo_and_save() {
        let mut lab = Lab::new(Scene::default());
        for (i, (kind, value)) in [
            (Component::Ceramic, 22),
            (Component::Electrolytic, 470_000_000),
            (Component::Resistor, 4700),
            (Component::Pot, 850),
            (Component::L298N, 0),
            (Component::Ws2812b, 24),
        ]
        .into_iter()
        .enumerate()
        {
            lab.add(Item::Device(kind));
            let original = lab.scene.clone();
            lab.adjust(i + 1, value, None, true);
            lab.adjust(i + 1, value + 1, None, true);
            lab.history(false);
            assert_eq!(lab.scene, original);
            lab.history(true);
            assert_eq!(lab.scene.parts[i].value, value + 1);
            let part = &lab.scene.parts[i];
            for k in 0..kind.ports() {
                let [x, y] = part.pad(k);
                assert!(x > 0. && y > 0. && x < part.size()[0] && y < part.size()[1]);
            }
        }
        assert_eq!(
            Scene::decode(&lab.scene.encode().unwrap()).unwrap(),
            lab.scene
        );
    }

    #[test]
    fn actuator_ratings_and_voltage_are_undoable() {
        let mut lab = Lab::new(Scene::default());
        for (i, (kind, value, mv)) in [
            (Component::Sg90, 25, None),
            (Component::Mg996, 155, None),
            (Component::N20, 520, Some(12_000)),
            (Component::TtMotor, 275, Some(6_000)),
            (Component::Supply, 18000, Some(7_500)),
        ]
        .into_iter()
        .enumerate()
        {
            lab.add(Item::Device(kind));
            let before = lab.scene.clone();
            lab.adjust(i + 1, value, mv, false);
            lab.history(false);
            assert_eq!(before, lab.scene);
            lab.history(true);
            assert_eq!(lab.scene.parts[i].millivolts, mv);
            assert_eq!(lab.scene.parts[i].value, value);
        }
        assert_eq!(
            lab.scene,
            Scene::decode(&lab.scene.encode().unwrap()).unwrap()
        );
    }
}
