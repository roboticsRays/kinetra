//! Physical contacts of the Uno Rev3. File IDs 0..=21 are stable since lab/1.
//! A pad and its alias have separate wire endpoints but share one circuit node.
use crate::{GND, Point, VCC};

pub const SIZE: Point = [438., 314.];
pub const HOME: Point = [16., 104.];
pub const SCL: u8 = 22;
pub const SDA: u8 = 23;
pub const AREF: u8 = 24;
pub const NC: u8 = 25;
pub const IOREF: u8 = 26;
pub const RESET: u8 = 27;
pub const V3: u8 = 28;
pub const GND1: u8 = 29;
pub const GND2: u8 = 30;
pub const VIN: u8 = 31;
pub const ICSP: u8 = 32;
pub const USB_ICSP: u8 = 38;
pub const COUNT: u8 = 44;

pub fn net(k: u8) -> u8 {
    match k {
        SCL => 19,
        SDA => 18,
        IOREF | 33 | 39 => VCC,
        GND1 | GND2 | 37 | 43 => GND,
        32 => 12,
        34 => 13,
        35 => 11,
        36 => RESET,
        _ => k,
    }
}
pub fn position(k: u8) -> Point {
    // Same viewBox as the board drawing, in PCB units.
    let top = |i: u8| [134. + i as f32 * 15. + if i >= 10 { 10. } else { 0. }, 16.];
    let bottom = |i: u8| [202. + i as f32 * 15. + if i >= 8 { 10. } else { 0. }, 298.];
    match k {
        0..=13 => top(17 - k),
        14..=19 => bottom(k - 6),
        VCC => bottom(4),
        GND => top(3),
        SCL..=AREF => top(k - SCL),
        NC..=V3 => bottom(k - NC),
        GND1..=VIN => bottom(k - GND1 + 5),
        ICSP..=37 => [
            398. + (k % 2) as f32 * 14.,
            116. + ((k - ICSP) / 2) as f32 * 14.,
        ],
        USB_ICSP..=43 => [
            138. - ((k - USB_ICSP) / 2) as f32 * 14.,
            64. + (k % 2) as f32 * 14.,
        ],
        _ => unreachable!("invalid Uno header"),
    }
}
pub fn name(k: u8) -> String {
    match k {
        0..=13 => format!("D{k}"),
        14..=19 => format!("A{}", k - 14),
        VCC => "5V".into(),
        GND | GND1 | GND2 => "GND".into(),
        SCL..=V3 => {
            ["SCL", "SDA", "AREF", "NC", "IOREF", "RESET", "3.3V"][(k - SCL) as usize].into()
        }
        VIN => "VIN".into(),
        ICSP..=43 => {
            let n = (k - ICSP) % 6;
            format!(
                "{} · {}",
                if k < USB_ICSP { "ICSP" } else { "ICSP1" },
                ["MISO", "5V", "SCK", "MOSI", "RESET", "GND"][n as usize]
            )
        }
        _ => String::new(),
    }
}
pub fn description(k: u8) -> String {
    let extra = match k {
        0 => "RX",
        1 => "TX",
        3 | 5 | 6 | 9 => "ШИМ",
        10 => "SS · ШИМ",
        11 => "MOSI · ШИМ",
        12 => "MISO",
        13 => "SCK · LED",
        18 => "SDA",
        19 => "SCL",
        SDA => "A4",
        SCL => "A5",
        IOREF => "5 В",
        NC => "резерв, не подключён",
        AREF => "вход опорного напряжения",
        VIN => "вход питания",
        RESET => "сброс",
        32 => "D12",
        34 => "D13",
        35 => "D11",
        38..=43 => "ATmega16U2",
        _ => "",
    };
    if extra.is_empty() {
        name(k)
    } else {
        format!("{} · {extra}", name(k))
    }
}
