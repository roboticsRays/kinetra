//! Servo.h subset. The sketch commands travel over actual signal nets.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Command {
    Attach,
    Detach,
    Write,
    WriteMicros,
    Read,
    ReadMicros,
    Attached,
}
impl Command {
    pub fn method(name: &str, n: usize) -> Option<Self> {
        Some(match (name, n) {
            ("attach", 1) => Self::Attach,
            ("detach", 0) => Self::Detach,
            ("write", 1) => Self::Write,
            ("writeMicroseconds", 1) => Self::WriteMicros,
            ("read", 0) => Self::Read,
            ("readMicroseconds", 0) => Self::ReadMicros,
            ("attached", 0) => Self::Attached,
            _ => return None,
        })
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Channel {
    pin: Option<usize>,
    angle: u8,
}
impl Default for Channel {
    fn default() -> Self {
        Self {
            pin: None,
            angle: 90,
        }
    }
}
pub(crate) fn pulse_us(angle: u8) -> u16 {
    (544 + (u32::from(angle) * 1856 + 90) / 180) as u16
}
impl Simulation {
    pub(crate) fn servo_command(&mut self, id: usize, cmd: Command) -> Res<i32> {
        use Command::*;
        let mut ch = self.channels[id];
        match cmd {
            Read => return Ok(i32::from(ch.angle)),
            ReadMicros => return Ok(i32::from(pulse_us(ch.angle))),
            Attached => return Ok(i32::from(ch.pin.is_some())),
            Attach | Detach => {
                if let Some(old) = ch.pin.take() {
                    self.board.servo[old] = None;
                    self.board.modes[old] = Mode::Input;
                }
                if matches!(cmd, Attach) {
                    let pin = self.pop();
                    if !(0..20).contains(&pin) {
                        return Err("Servo.attach требует цифровой вывод D0–D13 или A0–A5".into());
                    }
                    let k = pin as usize;
                    if self.board.servo[k].is_some() {
                        return Err(format!("Вывод {} уже занят Servo", uno::name(k as u8)));
                    }
                    ch.pin = Some(k);
                    self.board.modes[k] = Mode::Output;
                }
            }
            Write | WriteMicros => {
                let x = self.pop();
                ch.angle = if matches!(cmd, WriteMicros) || x >= 544 {
                    (((x.clamp(544, 2400) - 544) * 180 + 928) / 1856) as u8
                } else {
                    x.clamp(0, 180) as u8
                };
            }
        }
        self.channels[id] = ch;
        if let Some(k) = ch.pin {
            self.board.servo[k] = Some(ch.angle);
        }
        self.dirty_io = true;
        Ok(if matches!(cmd, Attach) { id as i32 } else { 0 })
    }
}
