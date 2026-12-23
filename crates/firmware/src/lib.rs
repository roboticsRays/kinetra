//! Offline Uno/Nano simulator. Sketches can only address the virtual board and clock.
pub mod breadboard;
mod circuit;
pub mod cnc;
mod compiler;
mod motor;
pub mod nano;
pub mod scope;
mod serial;
mod servo;
mod sonar;
pub use nano::Controller;
pub use sonar::{Beam, OBSTACLE_HEIGHT};
mod pixels;
pub mod uno;
mod world;
pub use circuit::{
    AssemblyLink, Board, GND, Kind, MAX_PARTS, MAX_WIRES, Mode, Part, Pin, Scene, Signals, VCC,
    Wire,
};
use compiler::{Op, Var};
pub use compiler::{Sketch, compile};
pub use motor::Motor;
pub use world::{
    Chassis, FIELD, LineProbe, Point, Robot, SensorPose, Traction, Wheel, World, distance,
};
type Res<T> = Result<T, String>;

pub fn inspect(scene: &Scene) -> Res<Signals> {
    scene.check()?;
    circuit::solve(
        scene,
        &Board::default(),
        &Robot::at_start(&scene.world),
        &mut [0.; MAX_PARTS],
        false,
    )
}
struct Frame {
    base: usize,
    ret: usize,
}
pub struct Simulation {
    pub board: Board,
    sonars: Vec<sonar::Channel>,
    pub robot: Robot,
    pub motors: [Motor; MAX_PARTS],
    /// Signed shaft position in sixteenths of a full step.
    pub step_units: [i64; MAX_PARTS],
    step_high: [bool; MAX_PARTS],
    pub angles: [f32; MAX_PARTS],
    manual_angles: [u8; MAX_PARTS],
    channels: [servo::Channel; 12],
    pub signals: Signals,
    traces: Vec<scope::Trace>,
    pub millis: u64,
    pub serial: String,
    port: serial::Port,
    strips: Vec<pixels::Strip>,
    sketch: Sketch,
    ip: usize,
    globals: Vec<i32>,
    frames: Vec<Frame>,
    stack: Vec<i32>,
    wake_us: u64,
    last_loop: u64,
    loop_address: usize,
    stalled: usize,
    dirty_io: bool,
    charge: [f64; MAX_PARTS],
}

impl Simulation {
    pub fn new(sketch: Sketch, scene: &Scene) -> Res<Self> {
        if !scene.has_board && !scene.parts.iter().any(|p| p.kind == Kind::Supply) {
            return Err("Добавьте Arduino Uno, Nano или источник питания".into());
        }
        Ok(Self {
            globals: vec![0; sketch.globals],
            strips: vec![],
            sketch,
            board: Board {
                echo: vec![false; scene.parts.len()],
                ..Board::default()
            },
            sonars: scene
                .parts
                .iter()
                .enumerate()
                .filter(|(_, part)| part.kind == Kind::HcSr04)
                .map(|(i, _)| sonar::Channel::new(i))
                .collect(),
            signals: inspect(scene)?,
            traces: scene
                .parts
                .iter()
                .enumerate()
                .filter(|(_, p)| p.kind == Kind::Oscilloscope)
                .map(|(i, _)| scope::Trace::new(i))
                .collect(),
            robot: Robot::at_start(&scene.world),
            motors: [Motor::default(); MAX_PARTS],
            step_units: [0; MAX_PARTS],
            step_high: [false; MAX_PARTS],
            angles: std::array::from_fn(|i| {
                scene
                    .parts
                    .get(i)
                    .filter(|p| p.kind.servo())
                    .map_or(0., |p| p.value as f32)
            }),
            channels: [servo::Channel::default(); 12],
            manual_angles: std::array::from_fn(|i| {
                scene
                    .parts
                    .get(i)
                    .filter(|p| p.kind.servo())
                    .map_or(0, |p| p.value as u8)
            }),
            millis: 0,
            serial: String::new(),
            port: serial::Port::default(),
            ip: 0,
            frames: vec![],
            stack: vec![],
            wake_us: 0,
            last_loop: 0,
            loop_address: 0,
            stalled: 0,
            dirty_io: false,
            charge: [0.; MAX_PARTS],
        })
    }
    pub fn trace(&self, part: usize) -> Option<&scope::Trace> {
        self.traces.iter().find(|t| t.part == part)
    }
    fn sync(&mut self, scene: &Scene) -> Res<()> {
        if self.dirty_io {
            self.signals =
                circuit::solve(scene, &self.board, &self.robot, &mut self.charge, false)?;
            self.dirty_io = false;
        }
        Ok(())
    }
    fn sample_steps(&mut self, scene: &Scene) {
        for d in &self.signals.steppers {
            let rising = d.step && !self.step_high[d.driver];
            self.step_high[d.driver] = d.step;
            if rising
                && d.enabled
                && let Some(m) = d.motor
            {
                self.step_units[m] += i64::from(d.direction) * (16 / i64::from(d.micro));
                let turn = scene.parts[m].value as i64 * 16;
                self.angles[m] = 360. * self.step_units[m].rem_euclid(turn) as f32 / turn as f32;
            }
        }
    }
    /// At most one loop without delays per millisecond. delay suspends at the
    /// current instruction, including inside setup, nested calls and loops.
    pub fn advance(&mut self, scene: &Scene, ms: u32) -> Res<()> {
        scene.check()?;
        self.dirty_io = true;
        let dynamic = scene
            .parts
            .iter()
            .any(|p| matches!(p.kind, Kind::Ceramic | Kind::Electrolytic));
        let actuators = scene
            .parts
            .iter()
            .enumerate()
            .filter(|(_, part)| part.kind.dc() || part.kind.servo())
            .map(|(i, _)| i);
        for _ in 0..ms {
            self.echo_levels(self.millis * 1000);
            if scene.has_board && self.millis >= self.wake_us / 1000 {
                self.wake_us = self.wake_us.max(self.millis * 1000);
                if let Err(e) = self.execute(scene) {
                    let line = self.sketch.code[self.ip.saturating_sub(1)].1;
                    return Err(format!("Строка {line}. {e}"));
                }
            }
            if dynamic {
                self.signals =
                    circuit::solve(scene, &self.board, &self.robot, &mut self.charge, true)?;
            } else {
                self.sync(scene)?;
            }
            self.sample_steps(scene);
            for (trace, input) in self.traces.iter_mut().zip(&self.signals.scopes) {
                trace.capture(self.millis, input);
            }
            for i in actuators.clone() {
                let p = &scene.parts[i];
                if p.kind.dc() {
                    let terminal = |k| self.signals.at(Pin(i + 1, k));
                    self.motors[i].step(
                        terminal(0)
                            .zip(terminal(1))
                            .filter(|_| !self.signals.unpowered[i]),
                        p,
                    );
                } else if !self.signals.unpowered[i] {
                    // A detached servo holds its last position until adjusted manually.
                    let manual = p.value as u8;
                    if self.manual_angles[i] != manual && self.signals.servo_target[i].is_none() {
                        self.angles[i] = f32::from(manual);
                    }
                    self.manual_angles[i] = manual;
                    let Some(command) = self.signals.servo_target[i] else {
                        continue;
                    };
                    let target = f32::from(command);
                    let speed = if p.kind == Kind::Sg90 { 0.5 } else { 0.35 };
                    self.angles[i] += (target - self.angles[i]).clamp(-speed, speed);
                }
            }
            let sensors = self.robot.sensors;
            let readings = self.robot.readings;
            if let Some(chassis) = &scene.world.chassis
                && let Some(contact) = &chassis.traction
            {
                self.robot
                    .step_contact(scene, chassis, contact, &self.motors);
            } else if let Some(chassis) = &scene.world.chassis {
                let mut rpm = [0.; 2];
                let mut count = [0u32; 2];
                for i in actuators.clone() {
                    let drive = scene.parts[i].drive;
                    if drive != 0 {
                        let side = drive.unsigned_abs() as usize - 1;
                        rpm[side] += self.motors[i].rpm * f32::from(drive.signum());
                        count[side] += 1;
                    }
                }
                for (speed, n) in rpm.iter_mut().zip(count) {
                    *speed /= n.max(1) as f32;
                }
                self.robot.step_chassis(&scene.world, chassis, rpm);
            } else if self.signals.drive != [0; 2] || self.robot.velocity != [0.; 2] {
                self.robot.step(&scene.world, self.signals.drive);
            }
            self.dirty_io = sensors != self.robot.sensors || readings != self.robot.readings;
            self.millis += 1;
        }
        self.echo_levels(self.millis * 1000);
        self.sync(scene)
    }
    fn get(&mut self, v: Var) -> &mut i32 {
        match v {
            Var::Global(i) => &mut self.globals[i],
            Var::Local(i) => &mut self.stack[self.frames.last().unwrap().base + i],
        }
    }
    fn pop(&mut self) -> i32 {
        self.stack.pop().unwrap()
    }
    fn execute(&mut self, scene: &Scene) -> Res<()> {
        for _ in 0..2048 {
            if self.stack.len() > 8192 {
                return Err("Стек скетча переполнен".into());
            }
            // The previous tick may have yielded exactly at the loop entry.
            // Count this invocation before reading any bytes from the port.
            if self.ip == self.loop_address && self.frames.is_empty() {
                self.last_loop = self.wake_us;
            }
            let op = self.sketch.code[self.ip].0;
            self.ip += 1;
            match op {
                Op::Number(n) => self.stack.push(n),
                Op::Read(v) => {
                    let n = *self.get(v);
                    self.stack.push(n)
                }
                Op::Store(v) => *self.get(v) = self.pop(),
                Op::Drop => {
                    self.pop();
                }
                Op::Unary(op) => {
                    let a = self.pop();
                    self.stack.push(match op {
                        "!" => i32::from(a == 0),
                        "-" => a.wrapping_neg(),
                        "~" => !a,
                        _ => a,
                    })
                }
                Op::Binary(op) => {
                    let b = self.pop();
                    let a = self.pop();
                    self.stack.push(match op {
                        "+" => a.wrapping_add(b),
                        "-" => a.wrapping_sub(b),
                        "*" => a.wrapping_mul(b),
                        "/" | "%" if b == 0 => return Err("Деление на ноль".into()),
                        "/" => a.wrapping_div(b),
                        "%" => a.wrapping_rem(b),
                        "<<" => a.wrapping_shl(b as u32),
                        ">>" => a.wrapping_shr(b as u32),
                        "&" => a & b,
                        "|" => a | b,
                        "^" => a ^ b,
                        "==" => i32::from(a == b),
                        "!=" => i32::from(a != b),
                        ">=" => i32::from(a >= b),
                        "<=" => i32::from(a <= b),
                        ">" => i32::from(a > b),
                        "<" => i32::from(a < b),
                        _ => unreachable!(),
                    });
                }
                Op::Jump(i) => self.ip = i,
                Op::Unless(i) => {
                    if self.pop() == 0 {
                        self.ip = i
                    }
                }
                Op::Call(address, locals, n) => {
                    if self.frames.len() >= 32 {
                        return Err("Слишком много вложенных вызовов".into());
                    }
                    let base = self.stack.len() - n;
                    self.frames.push(Frame { base, ret: self.ip });
                    self.stack.resize(base + locals, 0);
                    self.ip = address;
                }
                Op::Return => {
                    let value = self.pop();
                    let f = self.frames.pop().unwrap();
                    self.stack.truncate(f.base);
                    self.stack.push(value);
                    self.ip = f.ret;
                }
                Op::Print(value, newline) => {
                    let count = self.serial_print(value, newline);
                    self.stack.push(count);
                }
                Op::Servo(id, command) => {
                    let result = self.servo_command(id, command)?;
                    self.stack.push(result);
                }
                Op::Pixel(id, method) => {
                    let result = self.pixel_command(id, method)?;
                    self.stack.push(result);
                }
                Op::Builtin(f) => {
                    let v = self.builtin(f, scene)?;
                    self.stack.push(v);
                    if self.wake_us / 1000 > self.millis {
                        self.stalled = 0;
                        return Ok(());
                    }
                }
                Op::EndSetup => {
                    self.loop_address = self.ip;
                    self.last_loop = self.wake_us
                }
                Op::EndLoop => {
                    self.ip = self.loop_address;
                    self.stalled = 0;
                    if self.last_loop == self.wake_us {
                        return Ok(());
                    }
                    self.last_loop = self.wake_us;
                }
            }
        }
        self.stalled += 1;
        if self.stalled >= 128 {
            return Err("Слишком длинный цикл без delay(). Проверьте условие выхода.".into());
        }
        Ok(())
    }
    fn builtin(&mut self, f: &str, scene: &Scene) -> Res<i32> {
        // A sketch can sample the leading/trailing edge within a single physics tick.
        self.echo_levels(self.wake_us);
        match f {
            "millis" => return Ok(self.millis as i32),
            "micros" => return Ok(self.wake_us as i32),
            "pulseIn" => return self.pulse_in(scene),
            "Serial.available" => return Ok(self.serial_pending() as i32),
            "Serial.read" => return Ok(self.port.rx.pop_front().map_or(-1, i32::from)),
            "Serial.peek" => return Ok(self.port.rx.front().copied().map_or(-1, i32::from)),
            "Serial.begin" => {
                self.pop();
            }
            "delay" | "delayMicroseconds" => {
                let d = self.pop();
                if d < 0 {
                    return Err("Отрицательная задержка".into());
                }
                self.wake_us += d as u64 * if f == "delay" { 1000 } else { 1 };
            }
            "map" => {
                let high = self.pop() as i128;
                let low = self.pop() as i128;
                let b = self.pop() as i128;
                let a = self.pop() as i128;
                let v = self.pop() as i128;
                if b == a {
                    return Err("Пустой диапазон map()".into());
                }
                return Ok(((v - a) * (high - low) / (b - a) + low) as i32);
            }
            "constrain" => {
                let max = self.pop();
                let min = self.pop();
                let v = self.pop();
                if max < min {
                    return Err("Проверьте границы constrain()".into());
                }
                return Ok(v.clamp(min, max));
            }
            "min" => return Ok(self.pop().min(self.pop())),
            "max" => return Ok(self.pop().max(self.pop())),
            "abs" => return Ok(self.pop().wrapping_abs()),
            _ => {
                let read = matches!(f, "digitalRead" | "analogRead");
                let v = if read { 0 } else { self.pop() };
                let mut pin = self.pop();
                if f == "analogRead" && (0..8).contains(&pin) {
                    pin += 14
                }
                if f == "analogRead"
                    && (20..=21).contains(&pin)
                    && scene.controller == Controller::Nano
                {
                    self.sync(scene)?;
                    let k = if pin == 20 { nano::A6 } else { nano::A7 };
                    return Ok(i32::from(self.signals.at(Pin(0, k)).unwrap_or(0).min(1023)));
                }
                if !(0..20).contains(&pin) || f == "analogRead" && pin < 14 {
                    return Err(format!("Нет контакта {pin} для {f}()"));
                }
                let i = pin as usize;
                if read {
                    self.sync(scene)?;
                    let level = self.signals.at(Pin(0, pin as u8)).unwrap_or(0).min(1023);
                    return Ok(if f == "analogRead" {
                        level as i32
                    } else {
                        i32::from(level >= 512)
                    });
                }
                let mode = &mut self.board.modes[i];
                let pwm = &mut self.board.pwm[i];
                match f {
                    "pinMode" => {
                        *mode = match v {
                            0 => Mode::Input,
                            1 => Mode::Output,
                            2 => Mode::Pullup,
                            _ => return Err("Неизвестный режим pinMode".into()),
                        }
                    }
                    "digitalWrite" if *mode != Mode::Output => {
                        *mode = if v != 0 { Mode::Pullup } else { Mode::Input }
                    }
                    "digitalWrite" => *pwm = if v == 0 { 0 } else { 255 },
                    "analogWrite" => {
                        *mode = Mode::Output;
                        *pwm = if matches!(i, 3 | 5 | 6 | 9 | 10 | 11) {
                            v.clamp(0, 255) as u8
                        } else if v >= 128 {
                            255
                        } else {
                            0
                        };
                    }
                    _ => unreachable!(),
                }
                self.dirty_io = true;
                // Two STEP writes may occur in the same millisecond.
                if !self.signals.steppers.is_empty() || !self.sonars.is_empty() {
                    self.sync(scene)?;
                    self.sample_steps(scene);
                    self.sample_triggers(scene);
                }
            }
        }
        Ok(0)
    }
}
