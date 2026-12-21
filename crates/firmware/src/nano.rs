//! Classic Nano, USB at the left. Pin IDs common to the Uno keep their IDs.
use crate::{GND, Point, VCC, uno};
use serde::{Deserialize, Serialize};

pub const SIZE: Point = [368., 146.];
pub const A6: u8 = uno::COUNT;
pub const A7: u8 = A6 + 1;
pub const RESET2: u8 = A7 + 1;
pub const COUNT: u8 = RESET2 + 1;
pub const TOP: [u8; 15] = [12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, GND, uno::RESET, 0, 1];
pub const BOTTOM: [u8; 15] = [
    13,
    uno::V3,
    uno::AREF,
    14,
    15,
    16,
    17,
    18,
    19,
    A6,
    A7,
    VCC,
    RESET2,
    uno::GND1,
    uno::VIN,
];

#[derive(Default, Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Controller {
    #[default]
    Uno,
    Nano,
}
impl Controller {
    pub fn is_uno(&self) -> bool {
        *self == Self::Uno
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Uno => "Arduino Uno R3",
            Self::Nano => "Arduino Nano",
        }
    }
    pub fn size(self) -> Point {
        if self.is_uno() { uno::SIZE } else { SIZE }
    }
    pub fn accepts(self, k: u8) -> bool {
        if self.is_uno() {
            k < uno::COUNT && k != uno::NC
        } else {
            TOP.contains(&k) || BOTTOM.contains(&k) || (32..=37).contains(&k)
        }
    }
    pub fn position(self, k: u8) -> Point {
        if self.is_uno() {
            return uno::position(k);
        }
        for (row, y) in [(TOP, 11.), (BOTTOM, 135.)] {
            if let Some(i) = row.iter().position(|&id| id == k) {
                return [40. + 22. * i as f32, y];
            }
        }
        let n = k - uno::ICSP;
        [327. + 20. * f32::from(n % 2), 53. + 20. * f32::from(n / 2)]
    }
    pub fn pin_name(self, k: u8) -> String {
        match k {
            A6 => "A6".into(),
            A7 => "A7".into(),
            RESET2 => "RESET".into(),
            _ => uno::name(k),
        }
    }
    pub fn description(self, k: u8) -> String {
        match k {
            A6 | A7 => format!("{} · только аналоговый вход", self.pin_name(k)),
            RESET2 => uno::description(uno::RESET),
            _ => uno::description(k),
        }
    }
}
