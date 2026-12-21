use super::*;
use sim::cnc;
const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
impl Draw<'_> {
    fn cnc_pad(&self, x: f32, y: f32) {
        self.rect(x - 6.5, y - 6.5, 13., 13., 2., rgb(0x121c26));
        self.rect(x - 4., y - 4., 8., 8., 1., rgb(0x536071));
        self.rect(x - 3., y - 3., 6., 6., 1., GOLD);
        self.rect(x - 2., y - 2., 4., 4., 0., DARK);
    }
    pub(super) fn nema(&self, angle: f32, on: bool) {
        let face = |inset: f32, z: f32, c| {
            let pts = [
                (0., 18.),
                (18., 0.),
                (164., 0.),
                (182., 18.),
                (182., 164.),
                (164., 182.),
                (18., 182.),
                (0., 164.),
            ];
            let shrink = |v: f32| inset + v * (1. - inset / 91.);
            self.p.add(Shape::convex_polygon(
                pts.into_iter()
                    .map(|(x, y)| self.xy(42. + shrink(x), z + shrink(y)))
                    .collect(),
                c,
                Stroke::NONE,
            ));
        };
        self.rect(0., 42., 53., 102., 5., DARK);
        self.rect(2., 44., 46., 98., 4., rgb(0xe4e9ef));
        for (i, name) in cnc::COILS.iter().enumerate() {
            let y = 60. + 22. * i as f32;
            self.rect(2., y - 9., 5., 18., 1., COLORS[[3, 2, 0, 1][i]]);
            self.cnc_pad(10., y);
            self.label(29., y, 10., DARK, name);
        }
        face(0., 4., rgb(0x151f2a));
        face(0., 0., rgb(0x617184));
        face(2., 0., rgb(0xe3edf3));
        face(5., 0., rgb(0x718094));
        face(8., 0., rgb(0x243241));
        face(11., 0., rgb(0x354352));
        for x in [65., 201.] {
            for y in [23., 159.] {
                for (r, c) in [
                    (12., 0x192735),
                    (10., 0xacbac4),
                    (8., 0xe9eff5),
                    (6., 0x18202d),
                ] {
                    self.dot(x, y, r, rgb(c));
                }
            }
        }
        let (x, y) = (133., 91.);
        for (r, c) in [
            (72., 0x1d2b37),
            (69., 0x566575),
            (66., 0x192332),
            (61., 0x314251),
            (52., 0x8292a2),
            (50., 0xe0e8ee),
            (47., 0xabbccc),
            (43., 0xc6d4de),
            (35., 0x79899a),
            (32., 0x26374a),
            (25., 0x111f2a),
            (22., 0x657988),
            (19., 0xf4f8fc),
            (16., 0xb6c4ce),
        ] {
            self.dot(x, y, r, rgb(c));
        }
        let radial = |deg: f32, r: f32| {
            let a = deg.to_radians();
            (x + r * a.sin(), y - r * a.cos())
        };
        for n in 0..40 {
            let major = n % 5 == 0;
            let (a, b) = radial(n as f32 * 9., if major { 54. } else { 57. });
            let (u, v) = radial(n as f32 * 9., 60.);
            self.line(
                a,
                b,
                u,
                v,
                if major { 2. } else { 1. },
                if major { WHITE } else { EDGE },
            );
        }
        let (u, v) = radial(angle, 47.);
        let (a, b) = radial(angle, 8.);
        self.line(a, b, u, v, 10., DARK);
        self.line(a, b, u, v, 6., rgb(0xff9c28));
        self.dot(u, v, 4., rgb(0xffc749));
        self.dot(x, y, 7., DARK);
        self.dot(x, y, 4., SILVER);
        self.label(x, 15., 12., WHITE, "NEMA 17");
        self.dot(91., 167., 3., if on { rgb(0x60efb1) } else { EDGE });
        self.label(x, 167., 12., WHITE, &format!("{angle:.1}°"));
    }
    pub(super) fn stepstick(&self, part: &Part, on: bool) {
        self.rect(0., 2., 106., 123., 5., rgb(0x083c36));
        self.rect(0., 0., 106., 122., 4., rgb(0x0d875e));
        self.rect(2., 2., 102., 118., 3., rgb(0x107554));
        for k in 0..16 {
            let [x, y] = part.pad(k);
            let dir = if k < 8 { 1. } else { -1. };
            self.line(x, y, 53., 62. + (y - 62.) * 0.4, 1.3, rgb(0x43a386));
            self.cnc_pad(x, y);
            if self.s >= 0.58 {
                self.label(x + dir * 17., y, 8., WHITE, cnc::DRIVER[k as usize]);
            }
        }
        self.label(51., 16., 9., WHITE, "A4988");
        for x in [41., 54.] {
            for y in [25., 80.] {
                self.rect(x, y, 11., 6., 1., SILVER);
                self.rect(x + 2., y, 7., 6., 0., DARK);
            }
        }
        self.rect(36., 37., 34., 37., 2., rgb(0x0a252b));
        for j in 0..6 {
            let x = 38. + 5.4 * j as f32;
            self.rect(x, 38., 4., 34., 1., rgb(0x718596));
            self.rect(x, 38., 2., 33., 1., rgb(0xe3f5ff));
        }
        self.rect(42., 94., 22., 22., 2., SILVER);
        self.dot(53., 105., 9., DARK);
        self.dot(53., 105., 7., rgb(0xe1e7e8));
        self.line(49., 109., 57., 101., 2., DARK);
        self.dot(69., 88., 2.8, if on { rgb(0xadff72) } else { GOLD });
    }
    pub(super) fn shield(&self, part: &Part, mounted: bool, on: bool) {
        self.rect(0., 2., 398., 308., 8., rgb(0x671827));
        self.rect(1., 0., 396., 307., 7., rgb(0xd73537));
        self.rect(4., 3., 390., 301., 6., rgb(0xb72331));
        for n in 0..8 {
            let x = 53. + n as f32 * 40.;
            self.line(x, 10., x - 16., 54., 2., rgb(0xef5350));
        }
        for a in 0..4 {
            let [x, y] = cnc::socket([0., 0.], a);
            self.rect(x - 2., y - 2., 110., 128., 3., rgb(0xf09d8f));
            self.rect(x, y, 106., 124., 2., rgb(0x962535));
            for pin in 0..8 {
                let b = y + 9.5 + pin as f32 * 15.;
                for u in [x + 8., x + 98.] {
                    self.line(u, b, u + 24., b, 1., rgb(0xe14d43));
                    self.cnc_pad(u, b);
                }
            }
            self.label(x + 53., y + 21., 17., WHITE, cnc::AXES[a as usize]);
            self.label(x + 53., y + 45., 10., WHITE, "A4988");
            self.label(x + 53., y + 105., 9., WHITE, "STEP / DIR");
            for k in 0..3 {
                for j in 0..2 {
                    self.cnc_pad(x + 37. + 16. * k as f32, y + 65. + 15. * j as f32);
                }
            }
            self.label(x + 128., y + 12., 13., WHITE, cnc::AXES[a as usize]);
            self.rect(x + 116., y + 18., 24., 88., 3., DARK);
            for k in 0..4 {
                self.rect(
                    x + 118.,
                    y + 21. + 22. * k as f32,
                    3.,
                    16.,
                    1.,
                    COLORS[[3, 2, 0, 1][k]],
                );
            }
            let cx = x + 128.;
            for (r, c) in [(11., DARK), (8., SILVER), (6., WHITE)] {
                self.dot(cx, y + 119., r, c);
            }
            self.line(cx - 6., y + 119., cx + 6., y + 119., 2., EDGE);
        }
        self.rect(135., 158., 124., 14., 2., rgb(0x8e182e));
        self.label(197., 165., 11., WHITE, "CNC SHIELD V3");
        self.label(
            197.,
            24.,
            9.,
            WHITE,
            if mounted {
                "ARDUINO UNO"
            } else {
                "STEP  /  DIR"
            },
        );
        self.rect(2., 51., 29., 67., 3., rgb(0x075488));
        for (y, l) in [(69., "−"), (100., "+")] {
            self.rect(3., y - 14., 26., 28., 3., rgb(0x289fdb));
            self.dot(14., y, 10., SILVER);
            self.label(33., y, 14., WHITE, l);
        }
        self.label(19., 40., 9., WHITE, "VMOT");
        self.rect(5., 126., 25., 26., 3., SILVER);
        self.dot(17., 139., 9., DARK);
        self.dot(17., 139., 6., rgb(0xed433d));
        self.dot(
            17.,
            167.,
            5.,
            if on { rgb(0x77ff8d) } else { rgb(0x6a202d) },
        );
        for (k, name) in ["5V", "−", "EN"].iter().enumerate() {
            self.label(31., 190. + k as f32 * 23., 9., WHITE, name);
        }
        for k in 0..cnc::PORTS {
            let [x, y] = part.pad(k);
            if k >= 2 {
                self.cnc_pad(x, y);
            }
            if (5..=12).contains(&k) {
                let a = cnc::AXES[((k - 5) / 2) as usize];
                self.label(
                    x + 15.,
                    y,
                    9.,
                    WHITE,
                    &format!("{a}{}", if k % 2 == 1 { "S" } else { "D" }),
                );
            }
            if k >= 29 && self.s >= 0.65 {
                let name =
                    ["X", "Y", "Z", "Sp", "Dir", "A0", "A1", "A2", "A3", "−"][(k - 29) as usize];
                self.label(188., y, 8., WHITE, name);
            }
            if (13..=28).contains(&k) && self.s >= 0.65 && (k - 13) / 4 % 2 == 0 {
                self.label(
                    x + 23.,
                    y - 6.,
                    8.,
                    WHITE,
                    cnc::COILS[((k - 13) % 4) as usize],
                );
            }
            if k < 2 {
                self.dot(x, y, 5., DARK);
                self.dot(x, y, 3., GOLD);
            }
        }
        for y in [264., 290.] {
            self.dot(17., y, 8., SILVER);
            self.dot(17., y, 5., DARK);
        }
    }
}
