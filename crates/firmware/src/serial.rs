//! In-memory serial link between one simulated board and its monitor.
use super::{Res, Simulation};
use crate::compiler::PrintValue;
use std::collections::VecDeque;

const RX_LIMIT: usize = 4096;

#[derive(Default)]
pub(super) struct Port {
    pub rx: VecDeque<u8>,
    // Serial.write emits a single byte, which can split a UTF-8 code point.
    partial: Vec<u8>,
}
impl Port {
    fn append(&mut self, out: &mut String, bytes: &[u8]) {
        if self.partial.is_empty()
            && let Ok(text) = std::str::from_utf8(bytes)
        {
            out.push_str(text);
            return;
        }
        self.partial.extend_from_slice(bytes);
        while !self.partial.is_empty() {
            match std::str::from_utf8(&self.partial) {
                Ok(text) => {
                    out.push_str(text);
                    self.partial.clear();
                }
                Err(e) => {
                    let valid = e.valid_up_to();
                    out.push_str(std::str::from_utf8(&self.partial[..valid]).unwrap());
                    self.partial.drain(..valid);
                    let Some(len) = e.error_len() else {
                        break;
                    };
                    out.push(char::REPLACEMENT_CHARACTER);
                    self.partial.drain(..len);
                }
            }
        }
    }
}
impl Simulation {
    /// Queue the exact UTF-8 bytes including any terminator selected by the sender.
    /// A rejected command never leaves a half-written message in the sketch.
    pub fn serial_send(&mut self, message: &str) -> Res<()> {
        if message.len() > RX_LIMIT - self.port.rx.len() {
            return Err(format!(
                "Буфер приёма заполнен. Свободно {} из {RX_LIMIT} байт.",
                RX_LIMIT - self.port.rx.len()
            ));
        }
        self.port.rx.extend(message.bytes());
        Ok(())
    }
    pub fn serial_pending(&self) -> usize {
        self.port.rx.len()
    }
    pub(super) fn serial_print(&mut self, value: PrintValue, newline: bool) -> i32 {
        let single;
        let number;
        let bytes = match value {
            PrintValue::Text(i) => self.sketch.strings[i].as_bytes(),
            PrintValue::Byte => {
                single = [self.pop() as u8];
                &single
            }
            PrintValue::Number => {
                number = self.pop().to_string();
                number.as_bytes()
            }
        };
        let count = bytes.len() + usize::from(newline);
        self.port.append(&mut self.serial, bytes);
        if newline {
            self.port.append(&mut self.serial, b"\n");
        }
        if self.serial.len() > 16384 {
            let end = self.serial.ceil_char_boundary(self.serial.len() - 12288);
            self.serial.drain(..end);
        }
        count as i32
    }
}
