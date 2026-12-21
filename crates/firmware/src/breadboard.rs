//! Mini breadboard. A socket has a physical identity even when several
//! sockets are punched into the same conducting strip.
use crate::{Kind, Part, Pin, Point, Scene};

pub const COLS: u8 = 17;
pub const HOLES: u8 = 14 * COLS;
pub const STRIPS: usize = 38;
pub const LIMIT: usize = 4;
pub const SIZE: Point = [374., 334.];
pub const PITCH: f32 = 19.;

// Rows a–j, then the upper +/− and lower +/− rails.
pub fn strip(hole: u8) -> usize {
    let row = hole / COLS;
    (match row {
        0..=4 => hole % COLS,
        5..=9 => COLS + hole % COLS,
        _ => 2 * COLS + row - 10,
    }) as usize
}

pub fn socket(hole: u8) -> Point {
    let row = hole / COLS;
    let y = match row {
        0..=4 => 72. + PITCH * row as f32,
        5..=9 => 186. + PITCH * (row - 5) as f32,
        10..=11 => 23. + PITCH * (row - 10) as f32,
        _ => 292. + PITCH * (row - 12) as f32,
    };
    [35. + PITCH * (hole % COLS) as f32, y]
}

pub fn name(hole: u8) -> String {
    let row = hole / COLS;
    let col = hole % COLS + 1;
    if row < 10 {
        format!("{}{col}", (b'a' + row) as char)
    } else {
        format!(
            "{} · {col}",
            ["верх +", "верх −", "низ +", "низ −"][(row - 10) as usize]
        )
    }
}

/// Pad offsets in component coordinates, including the 2-pitch centre gap.
pub fn footprint(part: &Part) -> Option<[Point; 2]> {
    match part.kind {
        Kind::Pot => Some([[35., 81.], [54., 81.]]),
        Kind::Ceramic => Some([[15., 64.], [34., 64.]]),
        Kind::Electrolytic => Some([[16.5, 81.], [35.5, 81.]]),
        Kind::Led => Some([[14., 64.], [33., 64.]]),
        Kind::Resistor if part.vertical => Some([[14., 8.], [14., 122.]]),
        Kind::Resistor => Some([[8., 14.], [84., 14.]]),
        _ => None,
    }
}
impl Scene {
    pub fn seat(&self, part: &Part, tolerance: f32) -> Option<(Pin, Pin, Point)> {
        let [[dx, dy], [ex, ey]] = footprint(part)?;
        let span = ((ex - dx) / PITCH).round() as u8;
        let mut best = tolerance * tolerance;
        let mut result = None;
        for (i, b) in self.parts.iter().enumerate() {
            if b.kind != Kind::Breadboard {
                continue;
            }
            let col = ((part.pos[0] + dx - b.pos[0] - 35.) / PITCH)
                .round()
                .clamp(0., (COLS - 1 - span) as f32) as u8;
            if part.kind == Kind::Pot && col == 0 {
                continue;
            }
            for row in 0..14 {
                let h = row * COLS + col;
                let [x, y] = socket(h);
                let pos = [b.pos[0] + x - dx, b.pos[1] + y - dy];
                let d = (part.pos[0] - pos[0]).powi(2) + (part.pos[1] - pos[1]).powi(2);
                if d > best {
                    continue;
                }
                let other = if part.vertical {
                    let Some(k) = (0..14)
                        .map(|r| r * COLS + col)
                        .find(|&k| socket(k)[1] == y + ey - dy)
                    else {
                        continue;
                    };
                    k
                } else {
                    h + span
                };
                best = d;
                result = Some((Pin(i + 1, h), Pin(i + 1, other), pos));
            }
        }
        result
    }
    pub fn blink() -> Self {
        Self::decode(include_str!("../../../examples/Blink/Blink.sldrcircuit"))
            .expect("packaged Blink circuit")
    }
}
