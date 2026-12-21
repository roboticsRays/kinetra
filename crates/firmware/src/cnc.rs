//! StepStick and CNC Shield V3. Socket positions are part of the circuit,
//! just as for components inserted into the breadboard.
use crate::{Controller, Kind::*, Part, Point, Scene};
pub const AXES: [&str; 4] = ["X", "Y", "Z", "A"];
pub const DRIVER: [&str; 16] = [
    "EN", "MS1", "MS2", "MS3", "RST", "SLP", "STEP", "DIR", "VMOT", "GND", "2B", "2A", "1A", "1B",
    "VDD", "GND",
];
pub const COILS: [&str; 4] = ["2B", "2A", "1A", "1B"];
pub const CONTROL: [u8; 9] = [8, 2, 5, 3, 6, 4, 7, 12, 13];
pub const AUX: [&str; 9] = [
    "X LIM", "Y LIM", "Z LIM", "SpEn", "SpDir", "Abort", "Hold", "Start", "Cool",
];
pub const PORTS: u8 = 39;
pub const MICRO: [u8; 5] = [1, 2, 4, 8, 16];

/// Jumper setting 0 gives A its own signals. 1..=3 mirror X, Y, Z.
pub fn control_axis(socket: u8, jumper: u64) -> u8 {
    if socket == 3 && (1..=3).contains(&jumper) {
        jumper as u8 - 1
    } else {
        socket
    }
}
pub fn shield_pad(k: u8) -> Point {
    match k {
        0 => [14., 100.],
        1 => [14., 69.],
        2..=4 => [14., 190. + 23. * f32::from(k - 2)],
        5..=12 => [53. + 40. * f32::from(k - 5), 12.],
        13..=28 => {
            let [x, y] = socket([0., 0.], (k - 13) / 4);
            [x + 128., y + 29. + 22. * f32::from((k - 13) % 4)]
        }
        _ => [
            201.,
            45. + 141. * f32::from((k - 29) / 5) + 24. * f32::from((k - 29) % 5),
        ],
    }
}
pub fn shield_label(k: u8) -> String {
    match k {
        0 => "VMOT (+)".into(),
        1 | 3 | 38 => "GND".into(),
        2 => "5V".into(),
        4 => "EN · D8".into(),
        5..=12 => format!(
            "{} {} · D{}",
            AXES[((k - 5) / 2) as usize],
            if k % 2 == 1 { "STEP" } else { "DIR" },
            CONTROL[(k - 4) as usize]
        ),
        13..=28 => format!(
            "{} · {}",
            AXES[((k - 13) / 4) as usize],
            COILS[((k - 13) % 4) as usize]
        ),
        29..=33 => format!("{} · D{}", AUX[(k - 29) as usize], k - 20),
        _ => format!("{} · A{}", AUX[(k - 29) as usize], k - 34),
    }
}
pub fn socket(pos: Point, axis: u8) -> Point {
    [
        pos[0] + 43. + 169. * f32::from(1 - axis % 2),
        pos[1] + 33. + 141. * f32::from(axis / 2),
    ]
}
pub fn on_uno(board: Point) -> Point {
    [board[0] + 36., board[1] + 2.]
}
fn near(a: Point, b: Point, margin: f32) -> bool {
    (a[0] - b[0]).abs() <= margin && (a[1] - b[1]).abs() <= margin
}
impl Scene {
    pub fn shield_on_uno(&self, p: &Part) -> bool {
        p.kind == CncShield
            && self.has_board
            && self.controller == Controller::Uno
            && near(p.pos, on_uno(self.board), 0.01)
    }
    /// Index of the carrier in parts (zero-based), and the socket on it.
    pub fn driver_socket(&self, p: &Part) -> Option<(usize, u8)> {
        if p.kind != A4988 {
            return None;
        }
        self.parts
            .iter()
            .enumerate()
            .filter(|(_, b)| b.kind == CncShield)
            .find_map(|(i, b)| {
                (0..4)
                    .find(|&a| near(p.pos, socket(b.pos, a), 0.01))
                    .map(|a| (i, a))
            })
    }
    pub fn snap_cnc(&self, p: &Part, skip: Option<usize>) -> Option<Point> {
        let free = |target| {
            !self.parts.iter().enumerate().any(|(i, other)| {
                Some(i) != skip && other.kind == p.kind && near(other.pos, target, 0.01)
            })
        };
        match p.kind {
            CncShield if self.has_board && self.controller == Controller::Uno => {
                let target = on_uno(self.board);
                (near(p.pos, target, 115.) && free(target)).then_some(target)
            }
            A4988 => self
                .parts
                .iter()
                .rev()
                .filter(|b| b.kind == CncShield)
                .find_map(|b| {
                    (0..4)
                        .map(|a| socket(b.pos, a))
                        .find(|&t| near(p.pos, t, 60.) && free(t))
                }),
            _ => None,
        }
    }
}
/// A resolved driver input and its attached motor, indexed into Scene::parts.
#[derive(Clone, Copy, Debug)]
pub struct Drive {
    pub driver: usize,
    pub motor: Option<usize>,
    pub step: bool,
    pub enabled: bool,
    pub micro: u8,
    pub direction: i8,
}
