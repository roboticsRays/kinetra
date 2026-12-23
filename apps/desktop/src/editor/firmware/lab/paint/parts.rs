use super::*;
const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
impl Draw<'_> {
    pub(super) fn device(&self, part: &Part, state: Option<(&Simulation, usize)>, preview: bool) {
        use Component::*;
        match part.kind {
            Led => self.led(state.map_or(0, |(s, i)| s.signals.led[i])),
            Resistor if part.value == 330 => self.resistor(part.vertical),
            Resistor => self.banded(part),
            Ceramic | Electrolytic => self.capacitor(part),
            Pot => self.knob(part),
            LineSensor => self.line_sensor(state),
            HcSr04 => self.sonar(state),
            Ws2812b => self.strip(
                part,
                if preview {
                    &[[239, 59, 48], [255, 174, 39], [25, 179, 93], [0, 127, 253]]
                } else {
                    state.map_or(&[][..], |(s, i)| s.pixels(i))
                },
            ),
            Nema17 => self.nema(
                state.map_or(0., |(s, i)| s.angles[i]),
                state.is_some_and(|(s, i)| {
                    s.signals
                        .steppers
                        .iter()
                        .any(|d| d.motor == Some(i) && d.enabled)
                }),
            ),
            A4988 => self.stepstick(part, state.is_some_and(|(s, i)| !s.signals.unpowered[i])),
            CncShield => self.shield(part, false, false),
            N20 => self.n20(state.map_or(0., |(s, i)| s.motors[i].angle)),
            Sg90 | Mg996 => self.servo(part, state.map_or(part.value as f32, |(s, i)| s.angles[i])),
            Oscilloscope => scope::instrument(self.p, self.corner, self.s, part, state, preview),
            Voltmeter | Ammeter => self.meter(
                part.kind,
                state.and_then(|(s, i)| s.signals.meter[i]),
                preview,
            ),
            Supply => self.supply(part, state.is_some_and(|(s, i)| s.signals.overload[i])),
            TtMotor => self.tt_motor(state.map_or(0., |(s, i)| s.motors[i].angle)),
            L298N => self.driver(
                part,
                preview || state.is_some_and(|(s, i)| !s.signals.unpowered[i]),
            ),
            _ => {
                self.rect(0., 0., 132., 80., 6., INK);
                self.label(66., 32., 13., WHITE, &format!("{:?}", part.kind));
            }
        }
    }
    fn lead(&self, x: f32, a: f32, b: f32) {
        self.line(x, a, x, b, 4., rgb(0x677c92));
        self.line(x - 0.6, a, x - 0.6, b, 1.8, rgb(0xdbe6ee));
    }
    fn capacitor(&self, part: &Part) {
        for k in 0..2 {
            let [x, y] = part.pad(k);
            self.lead(x, 28., y);
        }
        if part.kind == Component::Ceramic {
            for (x, y, r, c) in [
                (24.5, 26., 23., 0x9a4105),
                (24.5, 24., 22., 0xd66712),
                (24.5, 23., 20., 0xf79a2b),
                (23., 21., 17., 0xffb64c),
                (18., 14., 7., 0xffcd76),
            ] {
                self.dot(x, y, r, rgb(c));
            }
            self.line(13., 12., 18., 9., 2., rgb(0xffebbe));
            let power = part.value.ilog10().saturating_sub(1);
            let mark = if part.value < 10 {
                part.value.to_string()
            } else {
                format!("{}{}", part.value / 10u64.pow(power), power)
            };
            self.label(24.5, 26., 12., rgb(0x733007), &mark);
        } else {
            self.rect(4., 3., 44., 60., 6., rgb(0x0b2548));
            self.rect(6., 6., 40., 52., 4., rgb(0x175998));
            self.rect(9., 6., 10., 51., 3., rgb(0x2479bb));
            self.rect(10., 7., 3., 50., 1., rgb(0x51a1ce));
            self.rect(35., 7., 9., 51., 1., rgb(0xbde3f7));
            for y in [20., 34., 48.] {
                self.line(37., y, 42., y, 1.8, DARK);
            }
            self.rect(5., 2., 42., 10., 5., rgb(0x8292a7));
            self.rect(6., 1., 40., 8., 4., rgb(0xe4edf4));
            self.line(20., 2., 31., 8., 1., MUTED);
            self.line(20., 8., 31., 2., 1., MUTED);
            self.line(7., 58., 45., 58., 2., rgb(0x0d3866));
            let uf = part.value as f64 / 1e6;
            if (1.0..1000.).contains(&uf) && uf.fract() == 0. {
                self.label(21., 28., 11.5, WHITE, &format!("{uf}"));
                self.label(21., 40., 10., WHITE, "µF");
            } else {
                self.label(21., 34., 14., WHITE, "+");
            }
            self.label(6., 71., 13., COLORS[0], "+");
            self.label(46., 71., 13., INK, "−");
        }
    }
    fn sonar(&self, state: Option<(&Simulation, usize)>) {
        self.rect(0., 3., 184., 90., 6., rgb(0x102f58));
        self.rect(0., 0., 184., 89., 6., rgb(0x1662a5));
        for x in [7., 177.] {
            for y in [7., 81.] {
                self.dot(x, y, 4.2, GOLD);
                self.dot(x, y, 2.7, DARK);
            }
        }
        for x in [37., 147.] {
            for (dy, r, c) in [
                (3., 29., 0x133259),
                (0., 29., 0x829aae),
                (-1., 27., 0xe9f0f3),
                (0., 23., 0x718091),
                (0., 21.5, 0x263646),
            ] {
                self.dot(x, 36. + dy, r, rgb(c));
            }
            for n in -4..=4 {
                let d = n as f32 * 4.;
                let h = (400. - d * d).sqrt();
                self.line(x + d, 36. - h, x + d, 36. + h, 1., rgb(0x52667c));
                self.line(x - h, 36. + d, x + h, 36. + d, 1., rgb(0x52667c));
            }
        }
        self.label(92., 18., 10., WHITE, "HC-SR04");
        self.rect(67., 30., 50., 20., 3., DARK);
        let text = state
            .and_then(|(sim, i)| sim.sonar(i)?.mm)
            .map_or_else(|| "US".to_string(), |d| format!("{:.1}", d / 10.));
        self.label(92., 40., 12., rgb(0x57f7de), &text);
        self.label(92., 59., 10., WHITE, "см");
        for (x, label) in [(32., "VCC"), (72., "TRIG"), (112., "ECHO"), (152., "GND")] {
            self.label(x, 76., 11., WHITE, label);
            self.rect(x - 7., 86., 14., 16., 2., DARK);
            self.dot(x, 94., 4., GOLD);
        }
    }
    fn line_sensor(&self, state: Option<(&Simulation, usize)>) {
        self.rect(1., 3., 130., 77., 7., rgb(0x075449));
        self.rect(1., 0., 130., 77., 7., rgb(0x078570));
        self.rect(9., 7., 61., 34., 5., DARK);
        for (x, c) in [(26., 0x2373c4), (53., 0x231e40)] {
            self.dot(x, 24., 12., rgb(0x0b1528));
            self.dot(x, 24., 9., rgb(c));
            self.dot(x - 3., 21., 3., rgb(0x9fc6ec));
        }
        let output = state.and_then(|(s, i)| {
            (!s.signals.unpowered[i])
                .then(|| s.signals.at(solidarcad_firmware::Pin(i + 1, 0)))
                .flatten()
        });
        self.dot(
            82.,
            15.,
            4.,
            if output.is_some() {
                rgb(0x9afa6e)
            } else {
                rgb(0x044e41)
            },
        );
        self.label(105., 15., 10., WHITE, "LINE");
        self.rect(78., 24., 45., 17., 3., DARK);
        self.label(
            100.,
            32.,
            12.,
            WHITE,
            &output.map_or_else(|| "IR".into(), |v| v.to_string()),
        );
        for (x, label) in [(26., "AO"), (66., "VCC"), (106., "GND")] {
            self.label(x, 53., 11., WHITE, label);
            self.dot(x, 69., 7., GOLD);
            self.dot(x, 69., 4., DARK);
        }
    }
    fn knob(&self, part: &Part) {
        for x in [16., 35., 54.] {
            self.lead(x, 46., 81.);
        }
        self.rect(5., 20., 60., 44., 7., rgb(0x113c71));
        self.rect(6., 18., 58., 42., 6., rgb(0x197ab8));
        for (r, c) in [
            (32., 0x132339),
            (30., 0x8597a8),
            (28., 0xe5edf5),
            (25., 0xacbac7),
            (23., 0x102039),
            (21., 0x253448),
            (17., 0x374b62),
        ] {
            self.dot(35., 32., r, rgb(c));
        }
        for i in 0..=16 {
            let a = (i as f32 / 16. - 0.5) * 4.7;
            let at = |r: f32| self.xy(35. + r * a.sin(), 32. - r * a.cos());
            self.p.line_segment(
                [at(24.), at(28.)],
                Stroke::new(1.6 * self.s, if i == 8 { WHITE } else { MUTED }),
            );
        }
        let a = (part.value as f32 / 1023. - 0.5) * 4.7;
        self.line(
            35. + a.sin() * 7.,
            32. - a.cos() * 7.,
            35. + a.sin() * 20.,
            32. - a.cos() * 20.,
            3.8,
            rgb(0x82e0ff),
        );
        self.dot(35., 32., 4., rgb(0x1c2a3a));
        for (x, t) in [(16., "−"), (35., "W"), (54., "+")] {
            self.dot(x, 69., 6., WHITE);
            self.label(x, 69., 10., if x > 50. { COLORS[0] } else { INK }, t);
        }
    }
    fn strip(&self, part: &Part, pixels: &[[u8; 3]]) {
        let w = part.size()[0];
        self.rect(0., 2., w, 70., 5., rgb(0x142338));
        self.rect(0., 0., w, 69., 5., rgb(0x293b4a));
        for y in [5., 65.] {
            self.line(20., y, w - 20., y, 1., rgb(0x637687));
        }
        for k in 0..6 {
            let [x, y] = part.pad(k);
            self.rect(x - 8., y - 8., 16., 16., 3., rgb(0xc58546));
            self.rect(x - 7., y - 7., 14., 13., 2., rgb(0xf8c97e));
            self.label(
                if k < 3 { 32. } else { w - 32. },
                y,
                9.,
                WHITE,
                properties::STRIP[k as usize],
            );
        }
        for i in 0..part.value as usize {
            let x = 59. + i as f32 * 34.;
            self.rect(x - 14., 21., 28., 29., 3., rgb(0x9faeae));
            self.rect(x - 13., 21., 26., 27., 2., rgb(0xf9fcf7));
            self.dot(x, 34.5, 11., rgb(0xb8bec1));
            self.dot(x, 34., 9.5, rgb(0xeee1bc));
            self.rect(x - 6., 31., 4., 5., 0., rgb(0xbcae76));
            self.rect(x + 2., 33., 4., 4., 0., rgb(0x897957));
            self.rect(x - 6., 54., 12., 5., 0., SILVER);
            self.rect(x - 4., 54., 8., 5., 0., rgb(0xb39576));
            for y in [10., 16.] {
                self.line(x - 4., y, x + 3., 13., 1.5, SILVER);
            }
            if let Some(&[r, g, b]) = pixels.get(i)
                && (r | g | b) != 0
            {
                let glow = |a| Color32::from_rgba_unmultiplied(r, g, b, a);
                for radius in [29., 23., 18., 14.] {
                    self.dot(x, 34., radius, glow(44));
                }
                self.dot(x, 34., 11., rgb(0x272d32));
                self.dot(x, 34., 10., Color32::from_rgb(r, g, b));
                self.dot(x, 34., 6., Color32::from_white_alpha(r.max(g).max(b) / 2));
            }
        }
    }
    fn banded(&self, part: &Part) {
        let len = if part.vertical { 130. } else { 92. };
        let stripe = |a: f32, b: f32, c: f32, d: f32, r: f32, color: Color32| {
            if part.vertical {
                self.rect(b, a, d, c, r, color)
            } else {
                self.rect(a, b, c, d, r, color)
            }
        };
        let start = (len - 54.) * 0.5;
        stripe(8., 12., len - 16., 4., 1., MUTED);
        stripe(8., 12., len - 16., 1.5, 0., SILVER);
        stripe(start, 3., 54., 22., 7., rgb(0xa87238));
        stripe(start + 1., 4., 52., 19., 6., rgb(0xe7b56e));
        stripe(start + 1., 7., 52., 7., 3., rgb(0xffdf9f));
        let palette = [
            0x13181c, 0x793f2c, 0xd63126, 0xfa7f15, 0xf5c727, 0x18845c, 0x2662bc, 0x7740a1,
            0x898c92, 0xf9fbff,
        ];
        if part.value == 0 {
            stripe(start + 24., 3., 6., 22., 1., DARK);
            return;
        }
        let exponent = part.value.ilog10() as i32 - 2;
        let number = (part.value as f64 / 10f64.powi(exponent)).floor() as usize;
        for (i, digit) in [number / 100, number / 10 % 10, number % 10]
            .into_iter()
            .enumerate()
        {
            stripe(
                start + 6. + 8. * i as f32,
                3.,
                4.,
                22.,
                0.,
                rgb(palette[digit.min(9)]),
            );
        }
        let factor = match exponent {
            -2 => 0xc2c6cb,
            -1 => 0xbc923b,
            n => palette[n as usize],
        };
        stripe(start + 30., 3., 4., 22., 0., rgb(factor));
        stripe(start + 44., 3., 4., 22., 0., rgb(0xb68b33));
    }

    fn driver(&self, part: &Part, on: bool) {
        self.rect(2., 5., 296., 235., 11., rgb(0x872030));
        self.rect(2., 1., 296., 234., 11., rgb(0xbf2939));
        self.rect(5., 4., 290., 228., 9., rgb(0xd5333c));
        for x in [16., 284.] {
            for y in [16., 219.] {
                self.dot(x, y, 10., rgb(0x9e2734));
                self.dot(x, y, 8., SILVER);
                self.dot(x, y, 5., WASH);
            }
        }
        for i in 0..6 {
            let x = 143. + i as f32 * 28.;
            let u = 111. + i as f32 * 15.;
            self.line(u, 94., x, 157., 2.2, rgb(0xe45950));
            self.line(x, 157., x, 214., 2.2, rgb(0xe45950));
        }
        // Fin stack and tab of the dual bridge package.
        self.rect(76., 1., 148., 93., 4., rgb(0x121825));
        for n in 0..14 {
            let x = 81. + n as f32 * 10.;
            self.rect(x, 2., 6., 69., 1., rgb(0x354251));
            self.line(x, 3., x, 70., 1.4, rgb(0x687583));
        }
        self.rect(81., 69., 138., 10., 1., rgb(0x495363));
        self.rect(101., 61., 98., 38., 2., rgb(0x1e2736));
        self.label(150., 81., 16., WHITE, "L298N");
        for i in 0..15 {
            let x = 106. + i as f32 * 6.2;
            self.rect(x, 98., 3.4, 11. + (i % 2) as f32 * 7., 1., SILVER);
        }
        for x in [51., 249.] {
            for i in 0..4 {
                let y = 40. + i as f32 * 21.;
                self.rect(x - 11., y - 3., 22., 7., 1., SILVER);
                self.rect(x - 8., y - 5., 16., 10., 2., DARK);
                self.rect(x + 3., y - 5., 2., 10., 1., EDGE);
            }
        }
        for x in [40., 93.] {
            for (r, c) in [
                (23., 0x8c1d28),
                (21., 0x152338),
                (18., 0x35404e),
                (15., 0xb3c2cd),
                (12., 0xdfe7ee),
            ] {
                self.dot(x, 143., r, rgb(c));
            }
            self.line(x - 9., 134., x + 9., 152., 1.5, MUTED);
            self.line(x - 9., 152., x + 9., 134., 1.5, MUTED);
        }
        self.rect(126., 130., 31., 25., 2., DARK);
        self.rect(155., 131., 8., 23., 1., SILVER);
        for y in [132., 141., 150.] {
            self.rect(118., y, 9., 4., 0., SILVER);
        }
        self.dot(191., 144., 7., rgb(0x861e2a));
        self.dot(
            191.,
            144.,
            5.,
            if on { rgb(0x7aff97) } else { rgb(0xbd554b) },
        );
        self.label(216., 144., 10., WHITE, "PWR");
        for (x, y, w, h) in [
            (3., 40., 35., 79.),
            (262., 40., 35., 79.),
            (15., 192., 102., 37.),
        ] {
            self.rect(x, y + 3., w, h, 3., rgb(0x063b77));
            self.rect(x, y, w, h, 3., rgb(0x087bce));
            self.rect(x + 2., y + 2., w - 4., 3., 1., rgb(0x45b2ed));
        }
        for k in 0..13 {
            let [x, y] = part.pad(k);
            let name = properties::DRIVER[k as usize];
            if (3..=8).contains(&k) {
                self.rect(x - 14., 205., 28., 25., 2., rgb(0x172432));
                self.rect(x - 7., 211., 14., 14., 1., GOLD);
                if (k == 3 && part.value & 1 != 0) || (k == 8 && part.value & 2 != 0) {
                    self.rect(x - 11., 191., 22., 38., 3., rgb(0x202838));
                    self.rect(x - 8., 194., 16., 13., 2., rgb(0xf6c84c));
                }
                self.label(x, 181., 10.5, WHITE, name);
            } else {
                self.dot(x, y, 14., rgb(0x0e4982));
                self.dot(x, y, 11., rgb(0x94a2b3));
                self.dot(x, y - 1., 9., rgb(0xe0e7eb));
                self.line(x - 6., y + 5., x + 6., y - 7., 3., MUTED);
                if k < 3 {
                    self.label(x, 181., 11., WHITE, if k == 0 { "VS" } else { name });
                } else {
                    self.label(
                        if x < 100. { 55. } else { 245. },
                        if y < 80. { 18. } else { 117. },
                        10.5,
                        WHITE,
                        name,
                    );
                }
            }
        }
    }
}
