use super::*;
const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
const STEEL: Color32 = rgb(0x65798b);
impl Draw<'_> {
    fn screw(&self, x: f32, y: f32, r: f32) {
        self.dot(x, y, r, DARK);
        self.dot(x, y, r * 0.84, SILVER);
        self.dot(x, y - 0.8, r * 0.67, rgb(0xe4edf4));
        self.line(x - r * 0.52, y, x + r * 0.52, y, 1.3, DARK);
        self.line(x, y - r * 0.52, x, y + r * 0.52, 1.3, DARK);
    }
    pub(super) fn nano(&self, on: bool, level: u8) {
        self.rect(20., 4., 348., 144., 7., Color32::from_black_alpha(36));
        self.rect(19., 0., 349., 146., 7., rgb(0x003c70));
        self.rect(21., 2., 345., 141., 6., rgb(0x076fa7));
        self.rect(23., 3., 341., 136., 5., rgb(0x087fb6));
        for x in [26., 360.] {
            for y in [36., 110.] {
                self.dot(x, y, 4.7, SILVER);
                self.dot(x, y, 3.2, WASH);
            }
        }
        for row in [nano::TOP, nano::BOTTOM] {
            for k in row {
                let [x, y] = Controller::Nano.position(k);
                let d = if y < 50. { 1. } else { -1. };
                self.line(x, y, x, y + d * 28., 1.4, rgb(0x3394bf));
                self.line(
                    x,
                    y + d * 28.,
                    x + (184. - x) * 0.14,
                    y + d * 45.,
                    1.4,
                    rgb(0x3394bf),
                );
                self.dot(
                    x,
                    y,
                    8.2,
                    if matches!(k, 20 | 28 | 31) {
                        rgb(0xffac62)
                    } else {
                        GOLD
                    },
                );
                self.dot(x, y, 5.8, rgb(0x142436));
                self.rect(x - 3.1, y - 3.1, 6.2, 6.2, 1., SILVER);
                self.rect(x - 2.7, y - 2.9, 4.1, 4.1, 0., WHITE);
                let name = match k {
                    0 => "RX".into(),
                    1 => "TX".into(),
                    27 | nano::RESET2 => "RST".into(),
                    24 => "REF".into(),
                    28 => "3V3".into(),
                    3 | 5 | 6 | 9 | 10 | 11 => format!("~{k}"),
                    _ => Controller::Nano.pin_name(k),
                };
                self.label(x, y + d * 16., 9.2, WHITE, &name);
            }
        }
        // Mini USB connector, converter and crystal
        self.rect(0., 42., 77., 64., 4., DARK);
        self.rect(0., 40., 76., 63., 4., STEEL);
        self.rect(2., 42., 71., 56., 3., SILVER);
        self.rect(3., 48., 68., 34., 2., rgb(0xe6edf2));
        self.rect(4., 55., 68., 10., 1., WHITE);
        self.rect(5., 41., 5., 60., 1., rgb(0xf8fafc));
        for y in [54., 83.] {
            self.rect(34., y, 14., 6., 1., STEEL);
        }
        self.label(108., 45., 14., WHITE, "NANO");
        self.rect(88., 57., 37., 31., 4., SILVER);
        self.rect(90., 59., 33., 26., 3., WHITE);
        self.dot(106.5, 72., 11., rgb(0x892932));
        self.dot(106.5, 71., 9., rgb(0xe54141));
        self.dot(104., 68., 4., rgb(0xff7361));
        self.label(106., 98., 9., WHITE, "RESET");
        for i in 0..8 {
            let t = (i as f32 - 3.5) * 5.5;
            for d in [-1., 1.] {
                for e in [-1., 1.] {
                    self.line(184. + t, 73. + d * 23., 184. + t, 73. + d * 31., 3., SILVER);
                    self.line(184. + e * 23., 73. + t, 184. + e * 31., 73. + t, 3., SILVER);
                }
            }
        }
        self.rect(158., 47., 52., 52., 4., rgb(0x081321));
        self.rect(160., 49., 48., 47., 3., DARK);
        self.dot(166., 55., 2.8, STEEL);
        self.label(184., 68., 8., SILVER, "ATMEGA");
        self.label(184., 80., 10., SILVER, "328P");
        self.rect(226., 43., 17., 46., 8., STEEL);
        self.rect(227., 44., 15., 42., 7., SILVER);
        self.rect(230., 46., 9., 37., 4., WHITE);
        for (i, (label, lit)) in [("L", level > 0), ("ON", on), ("TX", false), ("RX", false)]
            .into_iter()
            .enumerate()
        {
            let y = 46. + 17. * i as f32;
            self.rect(257., y - 4., 17., 8., 1., SILVER);
            self.rect(
                260.,
                y - 4.,
                11.,
                8.,
                1.,
                if lit {
                    if i == 0 { GOLD } else { rgb(0x8fff7a) }
                } else {
                    STEEL
                },
            );
            self.label(289., y, 9., WHITE, label);
        }
        self.rect(317., 43., 40., 60., 3., DARK);
        for k in 32..38 {
            let [x, y] = Controller::Nano.position(k);
            self.rect(x - 6., y - 6., 12., 12., 1., rgb(0x111e2c));
            self.rect(x - 4., y - 4., 8., 8., 1., GOLD);
            self.rect(x - 3., y - 3., 4., 5., 1., rgb(0xffefb8));
        }
    }

    pub(super) fn n20(&self, angle: f32) {
        let brass = rgb(0xc89136);
        let edge = rgb(0x895821);
        for y in [27., 61.] {
            self.rect(4., y - 5., 25., 10., 2., brass);
            self.dot(9., y, 7., if y < 44. { COLORS[0] } else { DARK });
            self.label(
                10.,
                y + if y < 44. { -14. } else { 14. },
                14.,
                DARK,
                if y < 44. { "+" } else { "−" },
            );
        }
        self.rect(19., 14., 114., 65., 9., DARK);
        self.rect(20., 15., 28., 58., 6., rgb(0xbe3633));
        self.rect(22., 20., 17., 16., 3., rgb(0xf3604f));
        self.rect(34., 8., 96., 72., 6., STEEL);
        for (y, h, c) in [
            (10., 65., 0xbbcbd8),
            (14., 52., 0xd6e0e9),
            (22., 25., 0xf4f7fa),
            (25., 10., 0xffffff),
        ] {
            self.rect(36., y, 92., h, 3., rgb(c));
        }
        self.rect(42., 11., 4., 63., 1., SILVER);
        for y in [16., 60.] {
            self.rect(55., y, 13., 8., 3., DARK);
        }
        self.label(88., 43., 17., DARK, "N20");
        self.rect(120., 6., 61., 76., 2., edge);
        self.rect(123., 9., 55., 69., 1., rgb(0x422c18));
        for (x, y, r) in [(143., 29., 17.), (159., 54., 19.), (140., 66., 10.)] {
            self.dot(x, y, r, brass);
            self.dot(x, y, r - 2., GOLD);
            self.dot(x, y, r - 5., brass);
            self.dot(x, y, 4., STEEL);
        }
        for x in [117., 170.] {
            self.rect(x, 2., 14., 84., 2., edge);
            self.rect(x + 1., 3., 11., 80., 1., brass);
            self.rect(x + 2., 3., 7., 75., 1., GOLD);
            self.line(x + 3., 5., x + 3., 79., 2., rgb(0xffec9e));
        }
        for y in [10., 78.] {
            self.line(128., y, 172., y, 4., GOLD);
        }
        self.rect(182., 27., 11., 34., 3., brass);
        self.rect(184., 29., 7., 25., 1., GOLD);
        self.rect(192., 34., 38., 20., 2., STEEL);
        self.rect(192., 35., 37., 14., 2., SILVER);
        self.rect(193., 36., 35., 6., 2., WHITE);
        if angle.cos() >= 0. {
            self.line(
                200.,
                44. + angle.sin() * 7.,
                226.,
                44. + angle.sin() * 7.,
                3.,
                BLUE,
            );
        }
        // End-face index remains visible during the full turn.
        self.dot(176., 44., 11., edge);
        self.dot(176., 44., 9., SILVER);
        self.dot(176. + angle.sin() * 5., 44. - angle.cos() * 5., 2.5, BLUE);
    }

    pub(super) fn servo(&self, part: &Part, angle: f32) {
        let small = part.kind == Component::Sg90;
        let [w, h] = part.size();
        let mid = h / 2.;
        let (dark, body, bright) = if small {
            (0x083b91, 0x1265ce, 0x409aff)
        } else {
            (0x0d1520, 0x253343, 0x47586b)
        };
        let x = w - mid - 12.;
        for (i, (col, t)) in [(rgb(0xf49815), "S"), (COLORS[0], "+"), (rgb(0x603622), "−")]
            .into_iter()
            .enumerate()
        {
            let y = mid + (i as f32 - 1.) * 17.;
            self.line(12., y, 56., y, 7., col);
            self.line(
                15.,
                y - 1.6,
                50.,
                y - 1.6,
                1.2,
                Color32::from_white_alpha(120),
            );
            self.label(31., y - 7., 10., DARK, t);
        }
        self.rect(0., mid - 26., 22., 52., 3., DARK);
        for y in [mid - 17., mid, mid + 17.] {
            self.rect(3., y - 5., 10., 10., 1., rgb(0x0a1422));
        }
        self.rect(43., mid - 29., w - 44., 58., 5., rgb(dark));
        for u in [51., w - 9.] {
            for v in [mid - 17., mid + 17.] {
                self.dot(u, v, 6., rgb(bright));
                self.dot(u, v, 4., WASH);
            }
        }
        self.rect(
            59.,
            10.,
            w - 76.,
            h - 16.,
            7.,
            Color32::from_black_alpha(45),
        );
        self.rect(58., 7., w - 76., h - 14., 7., rgb(dark));
        self.rect(60., 9., w - 81., h - 21., 6., rgb(body));
        self.line(63., 12., w - 25., 12., 2., rgb(bright));
        for (u, v) in [
            (67., 17.),
            (67., h - 17.),
            (w - 27., 17.),
            (w - 27., h - 17.),
        ] {
            self.screw(u, v, 5.);
        }
        self.rect(67., mid - 21., x - 95., 42., 3., rgb(dark));
        self.label(
            (67. + x - 28.) * 0.5,
            mid - 6.,
            if small { 12. } else { 14. },
            WHITE,
            if small { "SG90" } else { "MG996" },
        );
        self.label((67. + x - 28.) * 0.5, mid + 9., 9., GOLD, "SERVO");
        self.dot(x, mid, 25., rgb(bright));
        self.dot(x, mid, 22., rgb(dark));
        for i in 0..=12 {
            let a = i as f32 * std::f32::consts::PI / 12.;
            let r = mid - 11.;
            self.dot(
                x - r * a.cos(),
                mid - r * a.sin(),
                if i % 3 == 0 { 2.1 } else { 1. },
                SILVER,
            );
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        let arm = |r: f32| self.xy(x - r * cos, mid - r * sin);
        let len = mid - 16.;
        for (width, c) in [(15., STEEL), (12., WHITE)] {
            self.p
                .line_segment([arm(-12.), arm(len)], Stroke::new(width * self.s, c));
            self.dot(x - len * cos, mid - len * sin, width * 0.5, c);
        }
        for i in 0..4 {
            let r = len - i as f32 * 7.;
            self.dot(x - r * cos, mid - r * sin, 2., DARK);
        }
        self.dot(x, mid, 12., WHITE);
        self.screw(x, mid, 7.);
    }
    pub(super) fn meter(&self, kind: Component, value: Option<f64>, preview: bool) {
        let volts = kind == Component::Voltmeter;
        let tint = if volts { rgb(0x51e6d3) } else { rgb(0xffc65c) };
        let face = rgb(0x33465a);
        self.rect(2., 4., 184., 118., 11., Color32::from_black_alpha(46));
        self.rect(0., 0., 184., 118., 11., rgb(0x142436));
        self.rect(2., 2., 180., 110., 9., STEEL);
        self.rect(3., 4., 178., 110., 9., face);
        self.rect(9., 10., 166., 63., 5., rgb(0x7f93a5));
        self.rect(9., 9., 166., 62., 5., rgb(0x0b1722));
        if preview || self.s < 0.4 {
            self.p.text(
                self.xy(92., 40.),
                Align2::CENTER_CENTER,
                if volts { "V" } else { "A" },
                FontId::monospace(48. * self.s),
                tint,
            );
            self.line(22., 26., 48., 26., 4., tint);
            for x in [22., 32., 42.] {
                self.line(x, 35., x + 6., 35., 3., tint);
            }
        } else {
            self.label(31., 22., 11., SILVER, "DC");
            self.line(46., 20., 60., 20., 1.5, SILVER);
            for x in [46., 51., 56.] {
                self.line(x, 24., x + 3., 24., 1.4, SILVER);
            }
            self.dot(160., 22., 3., if value.is_some() { tint } else { STEEL });
            let (n, unit) = properties::reading(kind, value);
            let ink = if value.is_some() { tint } else { SILVER };
            self.p.text(
                self.xy(123., 47.),
                Align2::RIGHT_CENTER,
                &n,
                FontId::monospace(self.s * (166. / n.len() as f32).min(30.)),
                ink,
            );
            self.label(147., 49., if unit == "мкА" { 15. } else { 19. }, ink, unit);
        }
        for (x, c) in [(28., COLORS[0]), (156., rgb(0x101923))] {
            self.dot(x, 97., 15., STEEL);
            self.dot(x, 97., 14., c);
            self.dot(x, 97., 8., GOLD);
            self.dot(x, 97., 6., DARK);
        }
        self.label(60., 97., 13., WHITE, if volts { "V+" } else { "A+" });
        self.label(122., 97., 12., WHITE, "COM");
        for y in [90., 96., 102.] {
            self.line(80., y, 100., y, 2., DARK);
        }
        self.line(12., 78., 172., 78., 2., tint);
    }

    pub(super) fn supply(&self, part: &Part, trip: bool) {
        self.rect(3., 6., 229., 148., 9., Color32::from_black_alpha(42));
        self.rect(0., 0., 230., 149., 9., DARK);
        self.rect(2., 2., 226., 143., 8., SILVER);
        self.rect(4., 4., 222., 138., 6., rgb(0xecf1f6));
        self.rect(11., 12., 210., 79., 6., rgb(0x111f2c));
        self.label(40., 27., 11., SILVER, "DC OUT");
        self.label(146., 27., 11., SILVER, "LIMIT");
        self.dot(207., 27., 4., if trip { COLORS[0] } else { rgb(0x4bddab) });
        self.label(
            66.,
            57.,
            23.,
            if trip { COLORS[0] } else { rgb(0x53ebd7) },
            &if trip {
                "OFF".into()
            } else {
                format!("{:.2} V", part.mv() as f32 / 1000.)
            },
        );
        self.label(
            166.,
            57.,
            if part.rating() > 99990 { 16. } else { 20. },
            GOLD,
            &format!("{:.2} W", part.rating() as f32 / 1000.),
        );
        for (x, t, col) in [(169., "+", COLORS[0]), (209., "−", DARK)] {
            self.label(x, 101., 16., col, t);
            self.dot(x, 126., 15., STEEL);
            self.dot(x, 125., 14., col);
            self.dot(x, 126., 8., GOLD);
            self.dot(x, 126., 6., DARK);
        }
        for x in [34., 86.] {
            self.dot(x, 118., 20., STEEL);
            self.dot(x, 117., 18., DARK);
            self.dot(x, 116., 14., rgb(0x45566a));
            self.line(x, 116., x + 7., 106., 3., WHITE);
        }
        for i in 0..5 {
            self.line(
                119.,
                106. + i as f32 * 6.,
                139.,
                106. + i as f32 * 6.,
                2.,
                STEEL,
            );
        }
    }
}
