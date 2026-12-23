//! Ready-made devices are documented by their external terminals (2.702, 5.3.29).
//! Contact markings come from the simulated hardware, not package pin numbers.
use super::*;

pub(super) fn circuit(kind: Option<Kind>, k: u8) -> &'static str {
    match kind {
        None => match k {
            0 => "Цифр. / RX",
            1 => "Цифр. / TX",
            2..=13 => "Цифровой",
            14..=19 | 44 | 45 => "Аналоговый",
            20 | 28 | 33 | 39 => "Питание",
            21 | 29 | 30 | 37 | 43 => "Общий",
            22 => "Такт I2C",
            23 => "Данные I2C",
            24 => "Опорное",
            26 => "Уровень лог.",
            27 | 36 | 42 | 46 => "Сброс",
            31 => "Вход питания",
            _ => "Программатор",
        },
        Some(kind) => match kind {
            Sg90 | Mg996 | LeftMotor | RightMotor => ["Управление", "Питание", "Общий"][k as usize],
            LeftSensor | RightSensor => ["Выход", "Питание", "Общий"][k as usize],
            LineSensor => ["AO", "VCC", "GND"][k as usize],
            HcSr04 => ["Питание","Запуск","Эхо","Общий"][k as usize],
            L298N => match k {
                0 => "Питание мот.",
                1 => "Общий",
                2 => "Питание лог.",
                3 => "Разреш. A",
                8 => "Разреш. B",
                4 | 5 => "Вход A",
                6 | 7 => "Вход B",
                9 | 10 => "Выход A",
                _ => "Выход B",
            },
            A4988 => match k {
                0 => "Разрешение",
                1..=3 => "Микрошаг",
                4 => "Сброс",
                5 => "Сон",
                6 => "Шаг",
                7 => "Направление",
                8 => "Питание мот.",
                9 => "Общий мот.",
                10 | 11 => "Обмотка 2",
                12 | 13 => "Обмотка 1",
                14 => "Питание лог.",
                _ => "Общий лог.",
            },
            CncShield => match k {
                0 => "Питание мот.",
                1 | 3 | 38 => "Общий",
                2 => "Питание лог.",
                4 => "Разрешение",
                5..=12 if k % 2 == 1 => "Шаг",
                5..=12 => "Направление",
                13..=28 => "Обмотка",
                29..=31 => "Концевик",
                32 | 33 => "Шпиндель",
                34 => "Сброс",
                35 => "Пауза",
                36 => "Пуск",
                _ => "Охлаждение",
            },
            Ws2812b => [
                "Питание вх.",
                "Данные вх.",
                "Общий вх.",
                "Питание вых.",
                "Данные вых.",
                "Общий вых.",
            ][k as usize],
            Nema17 => {
                if k < 2 {
                    "Обмотка 2"
                } else {
                    "Обмотка 1"
                }
            }
            Oscilloscope => ["Канал 1", "Канал 2", "Общий"][k as usize],
            _ => "Контакт",
        },
    }
}

impl Device {
    pub(super) fn module(
        &self,
        out: &mut Drawing,
        x: f64,
        top: f64,
        offset: Pt,
        pitch: f64,
        sign: f64,
    ) {
        let y = self.ports.first().map_or(top + 2.5 * pitch, |p| p.y) + offset[1];
        let last = self.ports.last().map_or(y, |p| p.y + offset[1]);
        let header = y - pitch * 0.5;
        let upper = header - 7.;
        let lower = last + pitch * 0.5;
        let left = x.min(x + sign * 52.);
        let center = left + 26.;
        let mut body = Bounds {
            lo: [left, upper],
            hi: [left + 52., lower],
        };
        // Keep the entire row of short contact leads free of other symbols.
        if sign > 0. {
            body.lo[0] -= 3.;
        } else {
            body.hi[0] += 3.;
        }
        out.target(self, "body", body);
        out.label(
            self,
            "ref",
            [left + 5., upper - 4.5],
            10.,
            3.5,
            &self.reference,
        );
        out.label(
            self,
            "name",
            [left + 32., upper - 4.5],
            39.,
            3.5,
            &self.title,
        );
        let s = &mut out.sheet;
        s.rect(left, upper, 52., lower - upper);
        if self.ports.is_empty() {
            s.cell(center, (upper + lower) * 0.5, 49., 2.5, "Нет подключений");
            return;
        }
        let motor = matches!(
            self.kind,
            Some(Sg90 | Mg996 | Nema17 | LeftMotor | RightMotor)
        );
        let scope = self.kind == Some(Oscilloscope);
        let symbol = motor || scope || self.kind == Some(Ws2812b);
        let width = if symbol { 38. } else { 52. };
        let contact = if symbol { 14. } else { 20. };
        let field = x + sign * width;
        let divider = x + sign * contact;
        if symbol {
            s.line(1, field, upper, field, lower);
            let u = field + 7. * sign;
            let v = (upper + lower) * 0.5;
            if motor || scope {
                s.ring(u, v, 5.);
                if motor {
                    s.text(u, v, 3.5, "M");
                } else {
                    s.paths.push((
                        0,
                        (0..=32)
                            .map(|i| {
                                let a = i as f64 / 32.;
                                [u - 4. + a * 8., v - 2. * (std::f64::consts::TAU * a).sin()]
                            })
                            .collect(),
                    ));
                }
            } else {
                // Optical output of an addressable strip.
                s.line(0, u - 1.5, v - 5., u - 1.5, v + 5.);
                led(s, u - 1.5, v);
            }
        }
        s.line(1, divider, upper, divider, lower);
        s.line(1, x, header, field, header);
        let pin = x + sign * contact / 2.;
        let role = (divider + field) / 2.;
        s.text(pin, header - 3.5, 2.5, "Конт.");
        s.text(role, header - 3.5, 2.5, "Цепь");
        for (i, p) in self.ports.iter().enumerate() {
            let v = p.y + offset[1];
            if i > 0 {
                let mid = (v + self.ports[i - 1].y + offset[1]) / 2.;
                s.line(0, x, mid, field, mid);
            }
            s.cell(pin, v, contact - 1.5, 2.5, &p.name);
            s.cell(role, v, width - contact - 2., 2.5, circuit(self.kind, p.id));
            let end = x - sign * 5.;
            s.line(0, x, v, end, v);
            out.terminals.push(Terminal::new(
                [end, v],
                p.net,
                if sign > 0. { RIGHT } else { LEFT },
            ));
        }
    }
}
