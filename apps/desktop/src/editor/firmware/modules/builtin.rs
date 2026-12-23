//! Lightweight, versioned visual models for devices without a vendor STEP.
//! Coordinates in mm. A component's origin is the centre of its footprint at Z=0.
use super::*;

#[cfg(test)]
#[test]
fn all_standard_parts_have_portable_geometry() -> Result<()> {
    for kind in [
        "uno",
        "nano",
        "led",
        "resistor",
        "button",
        "pot",
        "ceramic",
        "electrolytic",
        "l298n",
        "ws2812b",
        "tt",
        "n20",
        "nema17",
        "a4988",
        "cncshield",
        "sg90",
        "mg996",
        "supply",
        "voltmeter",
        "ammeter",
        "oscilloscope",
        "sensor",
        "line",
        "hc-sr04",
        "motor",
        "breadboard",
    ] {
        let (_, model) = Model::standard(kind, 64);
        let reopened: Model = serde_json::from_slice(&serde_json::to_vec(&model)?)?;
        let g = reopened.geometry()?;
        assert!(g.size.iter().all(|v| v.is_finite() && *v > 0.), "{kind}");
        for piece in &g.pieces {
            let m = &piece.mesh;
            assert!(!m.triangles.is_empty() && m.triangles.len() == m.tri_face.len());
            assert!(
                m.triangles
                    .iter()
                    .flatten()
                    .all(|i| (*i as usize) < m.positions.len())
            );
        }
    }
    Ok(())
}

pub(super) const PREFIX: &str = "kinetra:device:1:";
const DARK: [u8; 3] = [40, 51, 65];
const STEEL: [u8; 3] = [178, 195, 207];
const GOLD: [u8; 3] = [242, 180, 62];
const BLUE: [u8; 3] = [31, 108, 198];
const WHITE: [u8; 3] = [230, 237, 241];
const RED: [u8; 3] = [206, 57, 55];
const GREEN: [u8; 3] = [24, 152, 109];
const PCB: [u8; 3] = [10, 139, 154];

impl Model {
    pub(in crate::editor::firmware) fn standard(kind: &str, count: u64) -> (String, Self) {
        let id = format!(
            "{PREFIX}{kind}:{}",
            if kind == "ws2812b" { count } else { 1 }
        );
        (
            id.clone(),
            Self {
                file: format!("Встроенная модель · {}", kind.to_uppercase()),
                data: id.into(),
                geometry: Default::default(),
                queued: Default::default(),
            },
        )
    }
}

#[derive(Default)]
struct Kit(Vec<Piece>);
impl Kit {
    fn separate(&mut self, label: &str, rgb: [u8; 3], center: [f64; 3]) {
        self.0.push(Piece {
            mesh: Mesh::default(),
            color: [rgb[0], rgb[1], rgb[2], 255],
            name: label.into(),
            center,
        });
    }
    // Append a capped prism. Combine fixed solids by finish to keep picking and
    // display inexpensive even for a breadboard with 170 sockets.
    fn prism(&mut self, c: [u8; 3], p: [f64; 3], d: [f64; 3], sides: usize) {
        let id = if self
            .0
            .last()
            .is_some_and(|q| q.name != "Корпус" && q.color[..3] == c)
        {
            self.0.len() - 1
        } else if let Some(i) = self
            .0
            .iter()
            .position(|q| q.name == "Корпус" && q.color[..3] == c)
        {
            i
        } else {
            self.separate("Корпус", c, p);
            self.0.len() - 1
        };
        let mesh = &mut self.0[id].mesh;
        let base = mesh.positions.len() as u32;
        for z in [0., d[2]] {
            for j in 0..sides {
                let (x, y) = if sides == 4 {
                    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)][j]
                } else {
                    let (y, x) = (std::f64::consts::TAU * j as f64 / sides as f64).sin_cos();
                    (x, y)
                };
                mesh.positions
                    .push([p[0] + x * d[0] * 0.5, p[1] + y * d[1] * 0.5, p[2] + z].into());
            }
        }
        let mut face = |a, b, c| {
            mesh.triangles.push([base + a, base + b, base + c]);
            mesh.tri_face.push(mesh.tri_face.len() as u32);
        };
        let n = sides as u32;
        for i in 0..n {
            let j = (i + 1) % n;
            face(i, j, j + n);
            face(i, j + n, i + n);
            if i > 0 && j > 0 {
                face(0, j, i);
                face(n, i + n, j + n);
            }
        }
    }
    fn block(&mut self, c: [u8; 3], p: [f64; 3], d: [f64; 3]) {
        self.prism(c, p, d, 4)
    }
    fn round(&mut self, c: [u8; 3], p: [f64; 3], dia: f64, h: f64) {
        self.prism(c, p, [dia, dia, h], if dia < 2. { 10 } else { 28 });
    }
    fn header(&mut self, x: f64, y: f64, n: usize, z: f64) {
        self.block(DARK, [x, y, z], [n as f64 * 2.54, 2.55, 7.8]);
        for i in 0..n {
            let px = x + 2.54 * (i as f64 - (n - 1) as f64 * 0.5);
            self.block([112, 125, 137], [px, y, z + 7.8], [1.7, 1.7, 0.12]);
            self.block([10, 16, 25], [px, y, z + 7.92], [1.15, 1.15, 0.05]);
        }
    }
    fn motor(&mut self, k: &str) {
        let (w, h, z, c, ax, arm) = match k {
            "sg90" => (23., 12., 23., BLUE, -5.5, 15.),
            "mg996" => (41., 20., 38., DARK, -10., 23.),
            "nema17" => (42., 42., 40., DARK, 0., 0.),
            "n20" => (12., 10., 25., GOLD, 0., 0.),
            _ => (22., 37., 20., [246, 185, 22], 0., 0.),
        };
        let shaft = if arm > 0. {
            6.
        } else if k == "nema17" {
            22.
        } else {
            10.
        };
        self.separate("Вал", WHITE, [ax, 0., z]);
        self.round(WHITE, [ax, 0., z], if arm > 0. { 6. } else { 5. }, shaft);
        if arm > 0. {
            self.block(
                WHITE,
                [ax + arm * 0.5, 0., z + shaft - 1.6],
                [arm, 3.8, 1.6],
            );
            self.round(WHITE, [ax + arm, 0., z + shaft - 1.6], 3.8, 1.6);
            self.round(DARK, [ax, 0., z + shaft], 2.2, 0.35);
            for s in [-1., 1.] {
                self.block(c, [s * (w * 0.5 + 2.5), 0., z - 5.], [5., h, 2.]);
                self.round(STEEL, [s * (w * 0.5 + 2.5), 0., z - 3.], 2.5, 0.2);
            }
            self.round(c, [ax, 0., z], h, 3.);
            self.block(c, [0., 0., 0.], [w, h, z]);
            for l in [3., z - 4.] {
                self.block([21, 44, 74], [0., 0., l], [w + 0.2, h + 0.2, 0.7]);
            }
        } else {
            self.block(WHITE, [2.8, 0., z + shaft - 1.8], [4., 1.5, 1.8]);
            if k == "nema17" {
                self.block(DARK, [0., 0., 7.], [w - 0.8, h - 0.8, z - 14.]);
                for bottom in [0., z - 7.] {
                    self.block(STEEL, [0., 0., bottom], [w, h, 7.]);
                }
                self.round(STEEL, [0., 0., z], 22., 2.);
                self.round(DARK, [0., 0., z + 2.], 8., 0.2);
                for x in [-15.5, 15.5] {
                    for y in [-15.5, 15.5] {
                        self.round(DARK, [x, y, z], 3.3, 0.15);
                    }
                }
            } else if k == "n20" {
                self.block(STEEL, [0., 0., 0.], [w, h, 16.]);
                for b in [16., z - 1.] {
                    self.block(c, [0., 0., b], [w, h, 1.]);
                }
                for x in [-3., 3.] {
                    self.round(GOLD, [x, 0., 17.], 5., 7.);
                }
            } else {
                self.block(c, [0., 0., 0.], [w, h, z]);
                self.block(STEEL, [0., -29., 1.], [19., 21., 17.]);
                self.block(DARK, [0., -40.5, 1.], [18., 3., 17.]);
                self.round(c, [0., 0., z], 13., 1.);
                for x in [-7., 7.] {
                    for y in [-13., 13.] {
                        self.round(STEEL, [x, y, z], 2.3, 0.7);
                    }
                }
            }
        }
    }
}

pub(super) fn build(data: &str) -> Result<Geometry> {
    let (kind, n) = data
        .strip_prefix(PREFIX)
        .and_then(|s| s.split_once(':'))
        .ok_or("Некорректная модель")?;
    let n = n.parse::<usize>()?;
    if !(1..=64).contains(&n) {
        return Err("Недопустимое число пикселей".into());
    }
    let mut b = Kit::default();
    match kind {
        "hc-sr04" => {
            // Build face-up, then rotate the transducers toward local +Y.
            b.block(BLUE, [0., 0., 0.], [45., 20., 1.6]);
            for x in [-12.5, 12.5] {
                b.round(DARK, [x, 0., 1.6], 16.2, 0.8);
                b.round(STEEL, [x, 0., 2.4], 16., 12.);
                b.round(WHITE, [x, 0., 14.4], 15.7, 0.56);
                b.round(DARK, [x, 0., 14.96], 13.2, 0.01);
                for i in -3..=3 {
                    let a = i as f64 * 1.6;
                    let width = 2. * (40. - a * a).sqrt();
                    b.block([98, 112, 123], [x + a, 0., 14.97], [0.22, width, 0.03]);
                    b.block([98, 112, 123], [x, a, 14.97], [width, 0.22, 0.03]);
                }
            }
            b.block(DARK, [0., 7.5, 1.6], [10., 2.5, 2.4]);
            for i in 0..4 {
                b.block(GOLD, [(i as f64 - 1.5) * 2.54, 7.5, 4.], [0.65, 0.65, 5.]);
            }
            b.block(STEEL, [0., -4., 1.6], [6., 3., 1.6]);
            let mut pose = assembly::Pose::default();
            pose.rotate([1., 0., 0.], -std::f64::consts::FRAC_PI_2, [0.; 3]);
            for p in &mut b.0 {
                transform(&mut p.mesh, pose);
                p.center = pose.point(p.center);
            }
        }
        "line" => {
            b.block(GREEN, [0., 0., 4.], [12., 32., 1.6]);
            b.header(0., -13., 3, 5.6);
            b.block(DARK, [0., -8., 5.6], [6., 3., 1.4]);
            for x in [-4., 4.] {
                b.block(STEEL, [x, -8., 5.6], [1.2, 2., 0.6]);
            }
            // The IR emitter and receiver look down through the front of the PCB.
            b.block(DARK, [0., 10., 1.], [11., 7., 3.]);
            for (x, color) in [(-2.6, BLUE), (2.6, [38, 33, 78])] {
                b.round(color, [x, 10., 0.], 4.6, 1.);
                b.round(GOLD, [x, 10., 5.6], 1.6, 0.3);
            }
            b.block(WHITE, [0., 14.5, 5.6], [9., 0.65, 0.15]);
        }
        "sg90" | "mg996" | "nema17" | "tt" | "n20" | "motor" => b.motor(kind),
        "uno" | "nano" => {
            let small = kind == "nano";
            let (w, h) = if small { (45., 18.) } else { (68.6, 53.4) };
            b.separate("D13", GOLD, [0.; 3]);
            b.block(GOLD, [-w * 0.18, h * 0.21, 1.6], [2.6, 1.6, 1.]);
            b.block(PCB, [0.; 3], [w, h, 1.6]);
            if small {
                for y in [-7.4, 7.4] {
                    b.header(0., y, 15, 1.6);
                }
                b.block(STEEL, [-19., 0., 1.6], [9., 8., 4.]);
                b.block(DARK, [0., 0., 1.6], [8., 8., 1.6]);
                b.block(RED, [11., 0., 1.6], [4., 4., 2.]);
            } else {
                for (x, y, n) in [
                    (-8., 24., 10),
                    (16.8, 24., 8),
                    (0., -24., 8),
                    (19.8, -24., 6),
                ] {
                    b.header(x, y, n, 1.6);
                }
                b.block(STEEL, [-30., 10., 1.6], [16., 12., 11.]);
                b.block(DARK, [-30., -15., 1.6], [14., 9., 10.]);
                b.block(DARK, [9., -10., 1.6], [35., 8., 4.]);
                for i in 0..14 {
                    for y in [-14.5, -5.5] {
                        b.block(STEEL, [2.54 * i as f64 - 7.5, y, 1.6], [0.8, 1.2, 2.]);
                    }
                }
                b.block(DARK, [-14., 6., 1.6], [7., 7., 2.]);
                b.block(STEEL, [-29., 22., 1.6], [6., 6., 2.]);
                b.round(RED, [-29., 22., 3.6], 3.8, 1.5);
                for x in [-19., -13.] {
                    b.round(STEEL, [x, -16., 1.6], 5., 8.);
                }
                for x in [-24., 31.] {
                    for y in [-20., 20.] {
                        b.round(WHITE, [x, y, 1.6], 4.6, 0.12);
                        b.round(DARK, [x, y, 1.72], 3.1, 0.1);
                    }
                }
                for x in [9., 17.] {
                    b.round(WHITE, [x, 7., 1.6], 9., 0.15);
                    b.round(PCB, [x, 7., 1.75], 6., 0.1);
                }
            }
        }
        "led" => {
            b.separate("Линза", RED, [0.; 3]);
            b.round(RED, [0., 0., 3.], 5.8, 1.);
            b.round(RED, [0., 0., 4.], 5., 5.);
            for (i, d) in [4.8, 4.35, 3.6, 2.4].into_iter().enumerate() {
                b.round(RED, [0., 0., 9. + i as f64 * 0.5], d, 0.5);
            }
            for x in [-1.27, 1.27] {
                b.block(STEEL, [x, 0., 0.], [0.5, 0.5, 3.]);
            }
        }
        "ws2812b" => {
            let w = n as f64 * 16.67;
            for i in 0..n {
                let x = (i as f64 + 0.5) * 16.67 - w * 0.5;
                b.separate("Линза", WHITE, [x, 0., 1.]);
                b.round(WHITE, [x, 0., 2.], 4.2, 0.4);
            }
            b.block([53, 67, 81], [0.; 3], [w, 10., 0.7]);
            for i in 0..n {
                let x = (i as f64 + 0.5) * 16.67 - w * 0.5;
                b.block(WHITE, [x, 0., 0.7], [5., 5., 1.3]);
                for y in [-3., 0., 3.] {
                    b.block(GOLD, [x + 7., y, 0.7], [1.8, 2., 0.12]);
                }
            }
        }
        "breadboard" => {
            b.block(WHITE, [0.; 3], [46., 35., 7.]);
            b.block([153, 171, 187], [0., 0., 7.], [46., 3., 0.1]);
            for i in -8..=8 {
                for j in 0..5 {
                    for s in [-1., 1.] {
                        b.block(
                            [90, 105, 124],
                            [i as f64 * 2.54, s * (4. + j as f64 * 2.54), 7.],
                            [1.25, 1.25, 0.1],
                        );
                    }
                }
            }
        }
        "resistor" => {
            b.block(STEEL, [0., 0., 1.], [10., 0.55, 0.55]);
            b.block([221, 183, 125], [0.; 3], [6.5, 2.5, 2.5]);
            for (x, c) in [(-2., RED), (-1., RED), (0., DARK), (2., GOLD)] {
                b.block(c, [x, 0., 0.], [0.5, 2.6, 2.6]);
            }
        }
        "ceramic" | "electrolytic" => {
            for x in [-1.25, 1.25] {
                b.round(STEEL, [x, 0., 0.], 0.5, 3.);
            }
            if kind == "ceramic" {
                b.block([233, 140, 54], [0., 0., 3.], [6., 2.5, 6.]);
            } else {
                b.round(DARK, [0., 0., 3.], 8., 12.);
                b.round(STEEL, [0., 0., 15.], 7.5, 0.35);
            }
        }
        "pot" | "button" => {
            let pot = kind == "pot";
            let w = if pot { 12. } else { 6. };
            b.block(STEEL, [0.; 3], [w, w, 4.]);
            b.round(
                if pot { BLUE } else { RED },
                [0., 0., 4.],
                w * 0.72,
                if pot { 9. } else { 2. },
            );
            if pot {
                b.separate("Метка", WHITE, [0., 0., 13.]);
                b.block(WHITE, [2., 0., 13.], [4., 0.7, 0.25]);
            }
        }
        "sensor" | "l298n" | "a4988" | "cncshield" => {
            let (w, h) = match kind {
                "sensor" => (32., 14.),
                "l298n" => (43., 43.),
                "a4988" => (20., 15.),
                _ => (68., 53.),
            };
            b.block(
                if kind == "sensor" { GREEN } else { RED },
                [0.; 3],
                [w, h, 1.6],
            );
            if kind == "cncshield" {
                for x in [-23., -8., 7., 22.] {
                    for y in [-8., 8.] {
                        b.block(DARK, [x, y, 1.6], [13., 3., 7.]);
                    }
                }
                for y in [-22., 22.] {
                    b.header(4., y, 16, 1.6);
                }
                b.block(GREEN, [-27., -20., 1.6], [10., 10., 10.]);
            } else if kind == "l298n" {
                for i in -5..=5 {
                    b.block(DARK, [i as f64 * 2., 9., 1.6], [1., 15., 20.]);
                }
                b.block(DARK, [0., 2., 1.6], [22., 2., 20.]);
                for x in [-15., 15.] {
                    b.round(STEEL, [x, -4., 1.6], 7., 10.);
                }
                for x in [-14., 0., 14.] {
                    b.block(BLUE, [x, -16., 1.6], [12., 9., 11.]);
                    for dx in [-2.7, 2.7] {
                        b.round(STEEL, [x + dx, -16., 12.6], 3.4, 0.2);
                    }
                }
            } else {
                b.block(DARK, [0., 0., 1.6], [6., 6., 2.]);
                for y in [-5.8, 5.8] {
                    for j in 0..8 {
                        b.block(GOLD, [j as f64 * 2.54 - 9., y, 1.6], [0.8, 0.8, 4.]);
                    }
                }
                b.round(STEEL, [6., 0., 1.6], 4., 2.);
            }
        }
        "supply" | "ammeter" | "voltmeter" | "oscilloscope" => {
            let w = if matches!(kind, "supply" | "oscilloscope") {
                58.
            } else {
                36.
            };
            b.block([92, 115, 141], [0.; 3], [w, 31., 18.]);
            b.block(DARK, [0., 5., 18.], [w - 6., 15., 0.6]);
            b.block([30, 141, 155], [0., 5., 18.6], [w - 10., 11., 0.2]);
            for x in [-9., 9.] {
                b.round(if x < 0. { RED } else { DARK }, [x, -9., 18.], 6., 3.);
            }
        }
        _ => return Err("Неизвестный тип устройства".into()),
    }
    let (lo, hi) = view::scene_bounds(&b.0.iter().map(|p| (&p.mesh, false)).collect::<Vec<_>>());
    let size = std::array::from_fn(|i| (hi[i] - lo[i]) as f64);
    let mut pose = assembly::Pose::default();
    pose.t = [
        -(lo[0] + hi[0]) as f64 * 0.5,
        -(lo[1] + hi[1]) as f64 * 0.5,
        -lo[2] as f64,
    ];
    for p in &mut b.0 {
        transform(&mut p.mesh, pose);
        p.center = pose.point(p.center);
    }
    Ok(Geometry {
        pieces: b.0,
        size,
        warnings: 0,
    })
}
