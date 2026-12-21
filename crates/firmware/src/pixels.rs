//! Frame-level model of the RGB subset of Adafruit_NeoPixel.
use crate::{Res, Simulation};
#[derive(Clone, Copy, Debug)]
pub(crate) enum Command {
    Init,
    Begin,
    Set,
    Color,
    Show,
    Clear,
    Count,
    Brightness,
    Fill,
    Get,
}
impl Command {
    pub fn method(name: &str, n: usize) -> Option<Self> {
        Some(match (name, n) {
            ("begin", 0) => Self::Begin,
            ("show", 0) => Self::Show,
            ("clear", 0) => Self::Clear,
            ("numPixels", 0) => Self::Count,
            ("setBrightness", 1) => Self::Brightness,
            ("fill", 1) => Self::Fill,
            ("getPixelColor", 1) => Self::Get,
            ("setPixelColor", 2 | 4) => Self::Set,
            ("Color", 3) => Self::Color,
            _ => return None,
        })
    }
}
#[derive(Default)]
pub(crate) struct Strip {
    pin: u8,
    enabled: bool,
    brightness: u8,
    buffer: Vec<i32>,
    displayed: Vec<[u8; 3]>,
}
impl Simulation {
    pub fn pixels(&self, part: usize) -> &[[u8; 3]] {
        if let Some(Some((pin, start))) = self.signals.strip_input.get(part)
            && let Some(strip) = self.strips.iter().find(|s| s.pin == *pin && s.enabled)
        {
            return strip.displayed.get(*start..).unwrap_or_default();
        }
        &[]
    }

    pub(crate) fn pixel_command(&mut self, id: usize, command: Command) -> Res<i32> {
        use Command::*;
        match command {
            Init => {
                let pin = self.pop();
                let count = self.pop();
                if !(0..20).contains(&pin) || !(1..=1024).contains(&count) {
                    return Err("NeoPixel ожидает от 1 до 1024 пикселей и контакт Uno".into());
                }
                self.strips.push(Strip {
                    pin: pin as u8,
                    brightness: 255,
                    buffer: vec![0; count as usize],
                    displayed: vec![[0; 3]; count as usize],
                    enabled: false,
                });
            }
            Color => {
                let b = self.pop() as u8;
                let g = self.pop() as u8;
                let r = self.pop() as u8;
                return Ok(i32::from_be_bytes([0, r, g, b]));
            }
            _ if id >= self.strips.len() => return Err("Лента ещё не инициализирована".into()),
            Begin => {
                self.strips[id].enabled = true;
            }
            Count => return Ok(self.strips[id].buffer.len() as i32),
            Brightness => {
                let b = self.pop();
                self.strips[id].brightness = b.clamp(0, 255) as u8;
            }
            Set => {
                let color = self.pop();
                let index = self.pop() as usize;
                if let Some(c) = self.strips[id].buffer.get_mut(index) {
                    *c = color;
                }
            }
            Get => {
                let index = self.pop() as usize;
                return Ok(*self.strips[id].buffer.get(index).unwrap_or(&0));
            }
            Fill => {
                let color = self.pop();
                self.strips[id].buffer.fill(color);
            }
            Clear => self.strips[id].buffer.fill(0),
            Show => {
                let strip = &mut self.strips[id];
                if !strip.enabled {
                    return Err("Вызовите begin() перед show()".into());
                }
                for (led, c) in strip.displayed.iter_mut().zip(&strip.buffer) {
                    let [_, r, g, b] = c.to_be_bytes();
                    *led = [r, g, b]
                        .map(|channel| (channel as u16 * strip.brightness as u16 / 255) as u8);
                }
            }
        }
        Ok(0)
    }
}
