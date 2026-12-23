mod meters;
mod stepper;
use crate::cnc;
mod passive;
mod power;
use crate::world::{Point, World};
use crate::{Controller, nano, uno};
use crate::{breadboard, scope};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const VCC: u8 = 20;
pub const GND: u8 = 21;
pub const MAX_PARTS: usize = 48;
pub const MAX_WIRES: usize = 192;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Pin(pub usize, pub u8); // zero is the controller, parts are numbered from one
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Led,
    Resistor,
    Button,
    Pot,
    Ceramic,
    Electrolytic,
    L298N,
    Ws2812b,
    TtMotor,
    N20,
    Nema17,
    A4988,
    CncShield,
    Sg90,
    Mg996,
    Supply,
    Voltmeter,
    Ammeter,
    Oscilloscope,
    LeftSensor,
    LineSensor,
    HcSr04,
    RightSensor,
    LeftMotor,
    RightMotor,
    Breadboard,
}
use Kind::*;
impl Kind {
    pub fn ports(self) -> u8 {
        match self {
            Led | Resistor | Button | Ceramic | Electrolytic | TtMotor | N20 | Supply
            | Voltmeter | Ammeter => 2,
            L298N => 13,
            Nema17 | HcSr04 => 4,
            A4988 => 16,
            CncShield => cnc::PORTS,
            Ws2812b => 6,
            Breadboard => breadboard::HOLES,
            _ => 3,
        }
    }
    pub fn size(self) -> Point {
        match self {
            Led => [47., 72.],
            Ceramic => [49., 72.],
            Electrolytic => [52., 89.],
            Pot => [70., 89.],
            L298N => [300., 240.],
            HcSr04 => [184., 104.],
            TtMotor => [256., 112.],
            N20 => [231., 88.],
            Nema17 => [226., 186.],
            A4988 => [106., 124.],
            CncShield => [398., 310.],
            Sg90 => [197., 114.],
            Mg996 => [242., 132.],
            Oscilloscope => [394., 272.],
            Voltmeter | Ammeter => [186., 122.],
            Supply => [232., 154.],
            Ws2812b => [356., 72.],
            Resistor => [92., 28.],
            Breadboard => breadboard::SIZE,
            _ => [132., 80.],
        }
    }
    pub fn side(self) -> usize {
        usize::from(matches!(self, RightSensor | RightMotor))
    }
    pub fn dc(self) -> bool {
        matches!(self, TtMotor | N20)
    }
    pub fn servo(self) -> bool {
        matches!(self, Sg90 | Mg996)
    }
    pub fn motor(self) -> bool {
        matches!(self, LeftMotor | RightMotor)
    }
    pub fn sensor(self) -> bool {
        matches!(self, LeftSensor | RightSensor)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub kind: Kind,
    /// Persistent identity within a linked circuit. Pin indices may be renumbered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<u64>,
    /// 1 = left, 2 = right. Negative reverses motor polarity. Zero is a free shaft.
    #[serde(default, skip_serializing_if = "no_drive")]
    pub drive: i8,
    /// STEP body number (one-based, zero for an indicator) and local axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shaft: Option<(usize, usize)>,
    pub pos: Point,
    #[serde(default)]
    // Ohms, picofarads, 10-bit wiper position, enable jumpers or pixel count.
    // DC motors use rated RPM, supplies mW, servos degrees.
    pub value: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub millivolts: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vertical: bool,
}
fn no_drive(drive: &i8) -> bool {
    *drive == 0
}
impl Part {
    pub fn new(kind: Kind, pos: Point) -> Self {
        let value = match kind {
            Resistor => 330,
            Pot => 512,
            Ceramic => 100_000,
            Electrolytic => 100_000_000,
            L298N => 3,
            Ws2812b => 8,
            Sg90 | Mg996 => 90,
            Supply => 10_000,
            TtMotor => 200,
            N20 => 300,
            Nema17 => 200,
            Oscilloscope => scope::Scale::default().value(),
            _ => 0,
        };
        Self {
            kind,
            device: None,
            drive: 0,
            shaft: None,
            pos,
            value,
            millivolts: None,
            vertical: kind == Resistor,
        }
    }
    pub fn mv(&self) -> u32 {
        self.millivolts
            .unwrap_or(if self.kind == N20 { 6000 } else { 5000 })
    }
    pub fn rating(&self) -> u64 {
        // Old TT scenes stored 0 before RPM became editable.
        if self.value == 0 && (self.kind.dc() || self.kind == Supply) {
            Self::new(self.kind, self.pos).value
        } else {
            self.value
        }
    }
    pub fn value_range(&self) -> std::ops::RangeInclusive<u64> {
        match self.kind {
            Resistor => 0..=100_000_000,
            Ceramic | Electrolytic => 1..=100_000_000_000,
            L298N | CncShield => 0..=3,
            A4988 => 0..=4,
            Nema17 => 1..=2000,
            TtMotor | N20 => 0..=100_000,
            Supply => 0..=1_000_000,
            Sg90 | Mg996 => 0..=180,
            Ws2812b => 1..=64,
            Oscilloscope => 0..=scope::Scale::COUNT - 1,
            _ => 0..=1023,
        }
    }
    pub fn pad(&self, k: u8) -> Point {
        if let Some(pads) = breadboard::footprint(self)
            && k < 2
        {
            return pads[k as usize];
        }
        match self.kind {
            Breadboard => breadboard::socket(k),
            HcSr04 => [32. + 40. * f32::from(k), 94.],
            Pot => [16., 81.],
            Oscilloscope => [24., 60. + 76. * f32::from(k)],
            Voltmeter | Ammeter => [if k == 0 { 28. } else { 156. }, 97.],
            Supply => [if k == 0 { 169. } else { 209. }, 126.],
            Nema17 => [9., 60. + 22. * f32::from(k)],
            CncShield => cnc::shield_pad(k),
            A4988 => [if k < 8 { 8. } else { 98. }, 9.5 + 15. * f32::from(k % 8)],
            N20 => [9., 27. + 34. * f32::from(k)],
            Sg90 | Mg996 => [8., self.size()[1] * 0.5 + 17. * (f32::from(k) - 1.)],
            TtMotor => [10., 37. + 38. * k as f32],
            L298N => match k {
                0..=2 => [32. + k as f32 * 33., 211.],
                3..=8 => [143. + (k - 3) as f32 * 28., 218.],
                9 => [20., 60.],
                10 => [20., 98.],
                11 => [280., 98.],
                _ => [280., 60.],
            },
            Ws2812b => [
                if k < 3 { 10. } else { self.size()[0] - 10. },
                14. + f32::from(k % 3) * 22.,
            ],
            _ => [26. + 40. * k as f32, 69.],
        }
    }
    pub fn size(&self) -> Point {
        if self.kind == Ws2812b {
            [84. + self.value as f32 * 34., 72.]
        } else if self.vertical && self.kind == Resistor {
            [28., 130.]
        } else {
            self.kind.size()
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    pub a: Pin,
    pub b: Pin,
    pub color: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<Point>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssemblyLink {
    pub id: u64,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assembly: Option<AssemblyLink>,
    #[serde(default = "uno_present")]
    // Serialized as "uno" for compatibility with lab/1 and lab/2.
    #[serde(rename = "uno")]
    pub has_board: bool,
    #[serde(default, skip_serializing_if = "Controller::is_uno")]
    pub controller: Controller,
    pub board: Point,
    pub parts: Vec<Part>,
    pub wires: Vec<Wire>,
    #[serde(default, skip_serializing_if = "default_world")]
    pub world: World,
}
fn default_world(world: &World) -> bool {
    *world == World::default()
}
fn uno_present() -> bool {
    true
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            assembly: None,
            has_board: false,
            controller: Controller::Uno,
            board: [231., 103.],
            parts: vec![],
            wires: vec![],
            world: World::default(),
        }
    }
}
impl Scene {
    fn connected(&self, pin: Pin) -> bool {
        self.wires.iter().any(|w| w.a == pin || w.b == pin)
    }
    pub fn check(&self) -> Result<(), String> {
        // Editing coordinates are independent of both the viewport and the robot world.
        let finite = |p: &Point| p.iter().all(|v| v.is_finite());
        if !finite(&self.board)
            || self.parts.len() > MAX_PARTS
            || self.wires.len() > MAX_WIRES
            || !self.world.valid()
        {
            return Err("Проверьте размеры схемы и полигона".into());
        }
        if self.parts.iter().filter(|p| p.kind == Breadboard).count() > breadboard::LIMIT {
            return Err("Доступно до четырёх макетных плат".into());
        }
        if self
            .assembly
            .as_ref()
            .is_some_and(|a| a.id == 0 || a.path.is_empty() || a.path.len() > 4096)
        {
            return Err("Проверьте ссылку на сборку".into());
        }
        let mut devices = HashSet::new();
        let mut motors = [false; 2];
        let mut sockets = HashSet::new();
        let mut mounted = false;
        for p in &self.parts {
            if p.device.is_some_and(|id| id == 0 || !devices.insert(id))
                || p.shaft
                    .is_some_and(|(body, axis)| !(1..=5000).contains(&body) || axis >= 3)
                || (p.drive != 0 && (!p.kind.dc() || p.drive.unsigned_abs() > 2))
            {
                return Err("Проверьте привязки устройств и приводов".into());
            }
            if !finite(&p.pos)
                || !p.value_range().contains(&p.value)
                || p.millivolts.is_some_and(|v| match p.kind {
                    Supply => v > 48_000,
                    TtMotor | N20 => !(100..=48_000).contains(&v),
                    _ => true,
                })
                || (p.vertical && p.kind != Resistor)
            {
                return Err("Проверьте положение и значение компонента".into());
            }
            if self.shield_on_uno(p) && std::mem::replace(&mut mounted, true) {
                return Err("На Uno уже установлена CNC Shield".into());
            }
            if self.driver_socket(p).is_some_and(|s| !sockets.insert(s)) {
                return Err("Гнездо CNC Shield уже занято".into());
            }
            if p.kind.motor() && std::mem::replace(&mut motors[p.kind.side()], true) {
                return Err("Для каждой стороны можно поставить один привод".into());
            }
        }
        let mut pairs = HashSet::new();
        let valid = |Pin(i, p)| {
            if i == 0 {
                self.has_board && self.controller.accepts(p)
            } else {
                self.parts.get(i - 1).is_some_and(|c| p < c.kind.ports())
            }
        };
        for w in &self.wires {
            if !valid(w.a)
                || !valid(w.b)
                || w.a == w.b
                || w.color >= 6
                || w.via.len() > 16
                || !w.via.iter().all(finite)
            {
                return Err("Недопустимый контакт или маршрут провода".into());
            }
            if pairs.contains(&(w.b, w.a)) || !pairs.insert((w.a, w.b)) {
                return Err("Эти контакты уже соединены".into());
            }
        }
        Ok(())
    }
    pub fn remove(&mut self, id: usize) {
        if id == 0 {
            self.has_board = false;
            self.controller = Controller::Uno;
            self.wires.retain(|w| w.a.0 != 0 && w.b.0 != 0);
            return;
        }
        if id > self.parts.len() {
            return;
        }
        let removed = self.parts.remove(id - 1);
        if removed.kind == HcSr04 {
            self.world
                .sonars
                .retain(|probe| Some(probe.device) != removed.device);
        }
        if removed.kind == LineSensor {
            self.world
                .line_sensors
                .retain(|probe| Some(probe.device) != removed.device);
        }
        self.wires.retain(|w| w.a.0 != id && w.b.0 != id);
        for w in &mut self.wires {
            for p in [&mut w.a, &mut w.b] {
                if p.0 > id {
                    p.0 -= 1;
                }
            }
        }
    }
    pub fn encode(&self) -> Result<String, String> {
        self.check()?;
        let linked = self.assembly.is_some()
            || self.world.chassis.is_some()
            || self
                .parts
                .iter()
                .any(|p| p.device.is_some() || p.drive != 0 || p.shaft.is_some());
        let version = if linked {
            "solidarcad.lab/3"
        } else {
            "solidarcad.lab/2"
        };
        serde_json::to_string_pretty(&(version, self)).map_err(|e| e.to_string())
    }
    pub fn decode(s: &str) -> Result<Self, String> {
        if s.len() > 1024 * 1024 {
            return Err("Схема больше 1 МБ".into());
        }
        let (version, scene): (String, Scene) =
            serde_json::from_str(s).map_err(|e| e.to_string())?;
        if !matches!(
            version.as_str(),
            "solidarcad.lab/1" | "solidarcad.lab/2" | "solidarcad.lab/3"
        ) {
            return Err("Неизвестная версия схемы".into());
        }
        scene.check()?;
        Ok(scene)
    }
}

impl Scene {
    /// Connected terminals in stable component/pin order. Breadboard strips
    /// and duplicate controller pads are resolved by the simulator's Layout.
    pub fn schematic_nets(&self) -> Result<Vec<Vec<Pin>>, String> {
        self.check()?;
        let mut pins = std::collections::BTreeSet::new();
        let nets = Nets::wired(self, |Pin(i, k)| {
            if i == 0 || self.parts[i - 1].kind != Breadboard {
                pins.insert((i, k));
            }
        });
        let mut by_node = std::collections::BTreeMap::new();
        for (i, k) in pins {
            let pin = Pin(i, k);
            by_node
                .entry(nets.root(pin))
                .or_insert_with(Vec::new)
                .push(pin);
        }
        let mut groups: Vec<_> = by_node.into_values().collect();
        groups.sort_by_key(|pins| (pins[0].0, pins[0].1));
        Ok(groups)
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    #[default]
    Input,
    Output,
    Pullup,
}
#[derive(Default)]
pub struct Board {
    pub(crate) echo: Vec<bool>,
    pub modes: [Mode; 20],
    pub pwm: [u8; 20],
    pub servo: [Option<u8>; 20],
}

const N: usize =
    nano::COUNT as usize + cnc::PORTS as usize * MAX_PARTS + breadboard::STRIPS * breadboard::LIMIT;
#[derive(Clone, Copy)]
struct Layout {
    parts: [Option<(usize, Kind)>; MAX_PARTS],
    len: usize,
}
impl Layout {
    fn new(scene: &Scene) -> Self {
        let mut layout = Self {
            parts: [None; MAX_PARTS],
            len: nano::COUNT as usize,
        };
        for (i, p) in scene.parts.iter().enumerate() {
            layout.parts[i] = Some((layout.len, p.kind));
            layout.len += if p.kind == Breadboard {
                breadboard::STRIPS
            } else {
                p.kind.ports() as usize
            };
        }
        layout
    }
    fn index(&self, Pin(i, p): Pin) -> Option<usize> {
        if i == 0 {
            return (p < nano::COUNT && p != uno::NC).then_some(uno::net(if p == nano::RESET2 {
                uno::RESET
            } else {
                p
            }) as usize);
        }
        let (base, kind) = (*self.parts.get(i - 1)?)?;
        (p < kind.ports()).then(|| {
            base + if kind == Breadboard {
                breadboard::strip(p)
            } else {
                p as usize
            }
        })
    }
    fn slot(&self, p: Pin) -> usize {
        self.index(p).expect("validated pin")
    }
}
#[derive(Clone)]
struct Nets([usize; N], Layout);
impl Nets {
    // Physical wiring only. Probes, switches and zero-ohm parts remain
    // separate symbols in a drawing regardless of the simulation state.
    fn wired(scene: &Scene, mut terminal: impl FnMut(Pin)) -> Self {
        let mut nets = Nets(std::array::from_fn(|i| i), Layout::new(scene));
        let mut connect = |a, b| {
            terminal(a);
            terminal(b);
            nets.join(a, b)
        };
        for w in &scene.wires {
            connect(w.a, w.b)
        }
        for (i, p) in scene.parts.iter().enumerate() {
            if let Some((a, b, _)) = scene.seat(p, 0.01) {
                connect(Pin(i + 1, 0), a);
                connect(Pin(i + 1, 1), b);
                if p.kind == Pot {
                    connect(Pin(i + 1, 2), Pin(a.0, a.1 - 1));
                }
            }
        }
        stepper::connect(scene, connect);
        // Internally common contacts do not create external leads.
        for (i, p) in scene.parts.iter().enumerate() {
            let pin = |k| Pin(i + 1, k);
            match p.kind {
                Ws2812b => {
                    nets.join(pin(0), pin(3));
                    nets.join(pin(2), pin(5));
                }
                CncShield => {
                    nets.join(pin(1), pin(3));
                    nets.join(pin(3), pin(38));
                }
                A4988 => nets.join(pin(9), pin(15)),
                _ => {}
            }
        }
        nets
    }
    fn root(&self, p: Pin) -> usize {
        let mut i = self.1.slot(p);
        while self.0[i] != i {
            i = self.0[i]
        }
        i
    }
    fn join(&mut self, a: Pin, b: Pin) {
        let i = self.root(a);
        self.0[i] = self.root(b)
    }
}

/// A floating node is distinct from a driven zero (important for LED polarity).
pub struct Signals {
    pub(crate) echo_pins: [Option<usize>; 20],
    layout: Layout,
    pub voltage: [Option<u16>; N],
    pub drive: [u8; 2],
    pub steppers: Vec<cnc::Drive>,
    pub servo_target: [Option<u8>; MAX_PARTS],
    /// Signed DC voltage (V) or branch current (A), indexed by part.
    /// No reading when the probes float or an ideal parallel path makes the current ambiguous.
    pub meter: [Option<f64>; MAX_PARTS],
    pub scopes: Vec<scope::Input>,
    pub load_w: [f32; MAX_PARTS],
    pub overload: [bool; MAX_PARTS],
    pub led: [u8; MAX_PARTS],
    pub strip_input: [Option<(u8, usize)>; MAX_PARTS],
    pub unpowered: [bool; MAX_PARTS],
    pub missing_resistor: bool,
}
impl Signals {
    pub fn at(&self, p: Pin) -> Option<u16> {
        self.voltage[self.layout.index(p)?]
    }
}
pub fn solve(
    scene: &Scene,
    board: &Board,
    sensors: &crate::Robot,
    charge: &mut [f64; MAX_PARTS],
    step: bool,
) -> Result<Signals, String> {
    let previous = *charge;
    let mut result = solve_once(scene, board, sensors, charge, step, &[false; MAX_PARTS])?;
    if result.overload.contains(&true) {
        *charge = previous;
        let mut protected = solve_once(scene, board, sensors, charge, step, &result.overload)?;
        protected.overload = result.overload;
        protected.load_w = result.load_w;
        result = protected;
    }
    Ok(result)
}
fn solve_once(
    scene: &Scene,
    board: &Board,
    sensors: &crate::Robot,
    charge: &mut [f64; MAX_PARTS],
    step: bool,
    disabled: &[bool; MAX_PARTS],
) -> Result<Signals, String> {
    let mut nets = Nets::wired(scene, |_| {});
    let layout = nets.1;
    for (i, p) in scene.parts.iter().enumerate() {
        if p.kind == Button && p.value != 0 || p.kind == Resistor && p.value == 0 {
            nets.join(Pin(i + 1, 0), Pin(i + 1, 1))
        }
    }
    // Preserve the nodes on either side of each ideal current probe for KCL.
    let probes = meters::Probes::connect(scene, &mut nets);
    let mut drivers = Vec::new();
    let mut strong = [None; N];
    let mut pullup = Vec::new();
    let mut set = |strong: &mut [Option<u16>; N], pin: Pin, v: u16| -> Result<(), String> {
        let node = nets.root(pin);
        if probes.is_some() {
            drivers.push(pin);
        }
        if strong[node].replace(v).is_some_and(|x| x != v) {
            if probes.as_ref().is_some_and(|p| p.on_node(&nets, node)) {
                return Err(
                    "Короткое замыкание. Включите амперметр последовательно, в разрыв ветви."
                        .into(),
                );
            }
            return Err(
                "Короткое замыкание или конфликт выходов. Проверьте питание и контакты.".into(),
            );
        }
        Ok(())
    };
    let mut source = [None; N];
    for (i, p) in scene.parts.iter().enumerate() {
        if p.kind != Supply {
            continue;
        }
        let hi = Pin(i + 1, 0);
        let lo = Pin(i + 1, 1);
        set(&mut strong, lo, 0)?;
        if !disabled[i] {
            if source[nets.root(hi)].replace(i).is_some() {
                return Err("Положительные выходы двух источников соединены".into());
            }
            set(&mut strong, hi, ((p.mv() * 1023 + 2500) / 5000) as u16)?;
        }
    }
    if scene.has_board {
        set(&mut strong, Pin(0, VCC), 1023)?;
        set(&mut strong, Pin(0, GND), 0)?;
        set(&mut strong, Pin(0, uno::V3), 675)?;
        for (i, m) in board.modes.iter().enumerate() {
            let pin = Pin(0, i as u8);
            match m {
                Mode::Output => set(
                    &mut strong,
                    pin,
                    ((board.pwm[i] as u32 * 1023 + 127) / 255) as u16,
                )?,
                Mode::Pullup => pullup.push(pin),
                _ => {}
            }
        }
    }
    let mut out = Signals {
        echo_pins: [None; 20],
        steppers: Vec::new(),
        servo_target: [None; MAX_PARTS],
        meter: [None; MAX_PARTS],
        scopes: Vec::new(),
        load_w: [0.; MAX_PARTS],
        overload: [false; MAX_PARTS],
        layout,
        voltage: [None; N],
        drive: [0; 2],
        led: [0; MAX_PARTS],
        strip_input: [None; MAX_PARTS],
        unpowered: [false; MAX_PARTS],
        missing_resistor: false,
    };
    for (i, p) in scene.parts.iter().enumerate() {
        let pin = |k| Pin(i + 1, k);
        let same = |k, rail| nets.root(pin(k)) == nets.root(Pin(0, rail));
        let voltage = |k| strong[nets.root(pin(k))].unwrap_or(0);
        let rail = |k| {
            (900..=1260).contains(&voltage(k))
                && (same(k, VCC)
                    || source[nets.root(pin(k))]
                        .is_some_and(|s| nets.root(Pin(s + 1, 1)) == nets.root(Pin(0, GND))))
        };
        let powered = match p.kind {
            Sg90 | Mg996 => {
                let powered = if scene.has_board {
                    rail(1) && same(2, GND)
                } else {
                    (900..=1260).contains(&voltage(1))
                        && source[nets.root(pin(1))]
                            .is_some_and(|s| nets.root(Pin(s + 1, 1)) == nets.root(pin(2)))
                };
                if powered && scene.has_board && !same(0, GND) && !same(0, VCC) {
                    out.servo_target[i] = board.servo.iter().enumerate().find_map(|(k, angle)| {
                        (nets.root(Pin(0, k as u8)) == nets.root(pin(0)))
                            .then_some(*angle)
                            .flatten()
                    });
                }
                powered
            }
            Pot => same(1, VCC) && same(2, GND) || same(2, VCC) && same(1, GND),
            L298N => {
                same(1, GND)
                    && rail(2)
                    && voltage(0) > 0
                    && source[nets.root(pin(0))]
                        .is_none_or(|s| nets.root(Pin(s + 1, 1)) == nets.root(pin(1)))
            }
            Ws2812b => rail(0) && same(2, GND),
            LineSensor => rail(1) && same(2, GND),
            HcSr04 => rail(0) && same(3, GND),
            k if k.motor() || k.sensor() => same(1, VCC) && same(2, GND),
            _ => continue,
        };
        out.unpowered[i] = !powered;
        if !powered {
            continue;
        }
        if p.kind == HcSr04 {
            let high = board.echo.get(i).copied().unwrap_or(false);
            set(&mut strong, pin(2), if high { 1023 } else { 0 })?;
            if scene.has_board {
                for (n, device) in out.echo_pins.iter_mut().enumerate() {
                    if nets.root(Pin(0, n as u8)) == nets.root(pin(2)) {
                        *device = Some(i);
                    }
                }
            }
        }
        if p.kind.sensor() {
            set(&mut strong, pin(0), sensors.sensors[p.kind.side()])?;
        } else if p.kind == LineSensor {
            set(
                &mut strong,
                pin(0),
                sensors.line_reading(&scene.world, p.device),
            )?;
        }
        if p.kind == L298N {
            let vs = u64::from(strong[nets.root(pin(0))].unwrap_or(0));
            let vs_source = source[nets.root(pin(0))];
            for (mask, enable, input, output) in [(1, 3, 4, 9), (2, 8, 6, 11)] {
                let read = |k| strong[nets.root(pin(k))].unwrap_or(0);
                let duty = if p.value & mask != 0 {
                    1023
                } else {
                    read(enable)
                };
                if duty == 0 {
                    continue;
                }
                let levels = [read(input), read(input + 1)];
                for k in 0..2 {
                    let level = (u64::from(levels[k].min(1023)) * u64::from(duty.min(1023)) * vs
                        / (1023 * 1023)) as u16;
                    let dest = pin(output + k as u8);
                    set(&mut strong, dest, level)?;
                    source[nets.root(dest)] = vs_source;
                }
            }
        }
    }
    // A motor directly between two driven rails needs a common return.
    for (i, _) in scene.parts.iter().enumerate().filter(|(_, p)| p.kind.dc()) {
        let a = nets.root(Pin(i + 1, 0));
        let b = nets.root(Pin(i + 1, 1));
        if let (Some(va), Some(vb)) = (strong[a], strong[b]) {
            let (high, low) = if va >= vb { (a, b) } else { (b, a) };
            if let Some(s) = source[high] {
                out.unpowered[i] = source[low] != Some(s) && low != nets.root(Pin(s + 1, 1));
            }
        }
    }
    let mut solution = passive::solve(scene, &nets, &strong, &pullup, charge, step, &mut out);
    for (i, v) in out.voltage.iter_mut().enumerate().take(layout.len) {
        let mut j = i;
        while nets.0[j] != j {
            j = nets.0[j];
        }
        *v = solution.levels[j].map(|v| v.round().clamp(0., u16::MAX as f64) as u16);
    }
    if scene.parts.iter().any(|p| p.kind == Ws2812b) {
        // Follow data from the actual Uno pin, through series resistors and chained strips.
        let mut data = [None; N];
        for pin in 0..20 {
            data[nets.root(Pin(0, pin))] = Some((pin, 0));
        }
        data[nets.root(Pin(0, GND))] = None;
        data[nets.root(Pin(0, VCC))] = None;
        for _ in 0..scene.parts.len() {
            let mut changed = false;
            for (i, p) in scene.parts.iter().enumerate() {
                let node = |k| nets.root(Pin(i + 1, k));
                if p.kind == Resistor {
                    for k in [0, 1] {
                        if data[node(k)].is_none()
                            && data[node(1 - k)].is_some()
                            && strong[node(k)].is_none()
                        {
                            data[node(k)] = data[node(1 - k)];
                            changed = true;
                        }
                    }
                } else if p.kind == Ws2812b
                    && !out.unpowered[i]
                    && let Some((pin, start)) = data[node(1)]
                {
                    out.strip_input[i] = Some((pin, start));
                    if data[node(4)].is_none() && strong[node(4)].is_none() {
                        data[node(4)] = Some((pin, start + p.value as usize));
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }
    for (i, p) in scene.parts.iter().enumerate() {
        let a = Pin(i + 1, 0);
        if p.kind.motor() && !out.unpowered[i] {
            out.drive[p.kind.side()] = ((out.at(a).unwrap_or(0) as u32 * 255 + 511) / 1023) as u8
        }
    }
    for (i, p) in scene.parts.iter().enumerate() {
        if p.kind != Oscilloscope {
            continue;
        }
        let pin = |k| Pin(i + 1, k);
        let reference = nets.root(pin(2));
        let ground =
            scene.has_board && reference == nets.root(Pin(0, GND))
                || scene.parts.iter().enumerate().any(|(s, supply)| {
                    supply.kind == Supply && reference == nets.root(Pin(s + 1, 1))
                });
        let mut input = scope::Input {
            controller: scene.controller,
            part: i,
            ground,
            ..Default::default()
        };
        for ch in 0..2 {
            let at = pin(ch as u8);
            let root = nets.root(at);
            // Net identity matters: several pins can have exactly the same DC level.
            if scene.has_board {
                input.pins[ch] = (0..nano::COUNT)
                    .filter(|&k| scene.controller.accepts(k) && nets.root(Pin(0, k)) == root)
                    .min_by_key(|&k| match k {
                        k if board.modes.get(k as usize) == Some(&Mode::Output) => 0,
                        GND | VCC | uno::V3 => 1,
                        _ => 2,
                    });
            }
            if ground {
                let v = solution.volts(&nets, at);
                input.waves[ch] = match input.pins[ch] {
                    Some(k) => scope::Wave::pin(board, k, v),
                    None => scope::Wave::dc(v),
                };
            }
        }
        out.scopes.push(input);
    }
    stepper::resolve(scene, &nets, &mut solution, &mut out);
    power::loads(scene, &nets, &mut solution, &mut out);
    if let Some(probes) = probes {
        probes.measure(&drivers, &solution.flows, &mut out);
    }
    Ok(out)
}

#[cfg(test)]
mod diagram_tests {
    use super::*;
    #[test]
    fn resolves_strips_seated_parts_and_sockets() {
        let scene =
            Scene::decode(include_str!("../../../examples/Blink/Blink.sldrcircuit")).unwrap();
        let nets = scene.schematic_nets().unwrap();
        assert_eq!(
            nets,
            vec![
                vec![Pin(0, 13), Pin(2, 0)],
                vec![Pin(0, 29), Pin(3, 1)],
                vec![Pin(2, 1), Pin(3, 0)]
            ]
        );
        let scene = Scene::decode(include_str!(
            "../../../examples/CncShield/CncShield.sldrcircuit"
        ))
        .unwrap();
        let nets = scene.schematic_nets().unwrap();
        assert!(nets.contains(&vec![Pin(0, 2), Pin(1, 5), Pin(2, 6)]));
        assert!(nets.contains(&vec![Pin(1, 13), Pin(2, 10), Pin(3, 0)]));
    }
    #[test]
    fn switch_state_and_probes_do_not_merge_schematic_terminals() {
        for kind in [Button, Ammeter, Resistor] {
            let mut part = Part::new(kind, [0., 0.]);
            part.value = u64::from(kind == Button);
            let scene = Scene {
                has_board: true,
                parts: vec![part],
                wires: (0..2)
                    .map(|i| Wire {
                        a: Pin(0, i),
                        b: Pin(1, i),
                        color: 0,
                        via: vec![],
                    })
                    .collect(),
                ..Default::default()
            };
            assert_eq!(scene.schematic_nets().unwrap().len(), 2);
        }
    }
}
