//! Construction of a principle diagram from electrical nodes, in paper mm.
use super::*;
use solidarcad_firmware::{
    Kind::{self, *},
    Part, Pin, Scene, cnc,
};
use std::collections::{BTreeMap, HashMap};

struct Device {
    kind: Option<Kind>, // None = controller
    reference: String,
    title: String,
    value: String,
    ports: Vec<Port>,
}
struct Port {
    name: String,
    net: Option<usize>,
    id: u8,
    y: f64,
}

fn description(p: &Part) -> (&'static str, &'static str, String) {
    let v = p.value;
    let volts = fmt(p.mv() as f64 / 1000.);
    let nominal = || firmware::nominal(p).replace('.', ",");
    let empty = String::new();
    match p.kind {
        Resistor => ("R", "Резистор", nominal()),
        Pot => ("R", "Потенциометр", empty),
        Ceramic => ("C", "Конденсатор керамический", nominal()),
        Electrolytic => ("C", "Конденсатор электролитический", nominal()),
        Led => ("HL", "Светодиод", empty),
        Button => ("SB", "Выключатель кнопочный", empty),
        Supply => (
            "G",
            "Источник постоянного напряжения",
            format!("{volts} В, {} Вт", fmt(p.rating() as f64 / 1000.)),
        ),
        TtMotor | N20 => (
            "M",
            if p.kind == N20 {
                "Двигатель N20"
            } else {
                "Двигатель TT"
            },
            format!("{volts} В, {} об/мин", p.rating()),
        ),
        Nema17 => ("M", "NEMA 17", format!("{v} шаг/об")),
        Sg90 => ("M", "Сервопривод SG90", empty),
        Mg996 => ("M", "Сервопривод MG996R", empty),
        LeftMotor => ("M", "Привод левый", empty),
        RightMotor => ("M", "Привод правый", empty),
        LeftSensor => ("B", "Датчик левый", empty),
        RightSensor => ("B", "Датчик правый", empty),
        LineSensor => ("B", "Датчик линии", empty),
        HcSr04 => ("B", "Дальномер HC-SR04", empty),
        Ws2812b => ("A", "Лента WS2812B", format!("Светодиоды, {v} шт.")),
        L298N => (
            "A",
            "Драйвер L298N",
            ["", "ENA", "ENB", "ENA, ENB"][v as usize].into(),
        ),
        CncShield => (
            "A",
            "CNC Shield V3",
            ["", "A = X", "A = Y", "A = Z"][v as usize].into(),
        ),
        A4988 => (
            "A",
            "Драйвер A4988",
            if v == 0 {
                "Полный шаг".into()
            } else {
                format!("1/{} шага", cnc::MICRO[v as usize])
            },
        ),
        Voltmeter => ("PV", "Вольтметр", empty),
        Ammeter => ("PA", "Амперметр", empty),
        Oscilloscope => ("P", "Осциллограф", empty),
        Breadboard => ("X", "Макетная плата", empty),
    }
}
fn contact(s: &Scene, Pin(i, k): Pin) -> String {
    if i == 0 {
        return s.controller.pin_name(k);
    }
    let n = k as usize;
    match s.parts[i - 1].kind {
        CncShield => cnc::shield_label(k),
        A4988 => cnc::DRIVER[n].into(),
        Nema17 => cnc::COILS[n].into(),
        HcSr04 => ["VCC","TRIG","ECHO","GND"][n].into(),
        L298N => firmware::DRIVER[n].into(),
        Ws2812b => firmware::STRIP[n].into(),
        Oscilloscope => ["A", "B", "GND"][n].into(),
        LineSensor | LeftSensor | RightSensor | LeftMotor | RightMotor | Sg90 | Mg996 => {
            ["SIG", "V+", "GND"][n].into()
        }
        _ => (k + 1).to_string(),
    }
}
fn devices(scene: &Scene) -> Result<(Vec<Device>, usize)> {
    let groups = scene.schematic_nets()?;
    let mut node = HashMap::new();
    for (id, pins) in groups.iter().enumerate() {
        for &pin in pins {
            node.insert(pin, id);
        }
    }
    let mut counts = HashMap::new();
    let mut items = vec![];
    for i in usize::from(!scene.has_board)..=scene.parts.len() {
        let part = i.checked_sub(1).map(|p| &scene.parts[p]);
        let kind = part.map(|p| p.kind);
        // Strips are conductors, not symbols in a principle diagram.
        if kind == Some(Breadboard)
            && (scene.has_board || scene.parts.iter().any(|p| p.kind != Breadboard))
        {
            continue;
        }
        let (prefix, title, value) =
            part.map(description)
                .unwrap_or(("A", scene.controller.title(), String::new()));
        let index = counts.entry(prefix).or_insert(0);
        *index += 1;
        let mut ports = vec![];
        let total = kind.map_or(solidarcad_firmware::nano::COUNT, Kind::ports);
        for k in 0..total {
            let pin = Pin(i, k);
            let net = node.get(&pin).copied();
            if net.is_some() || total <= 3 {
                ports.push(Port {
                    name: contact(scene, pin),
                    net,
                    id: k,
                    y: 0.,
                });
            }
        }
        if kind == Some(Pot) {
            ports.swap(0, 1); // upper end, wiper, lower end
        }
        items.push(Device {
            kind,
            reference: format!("{prefix}{index}"),
            title: title.into(),
            value,
            ports,
        });
    }
    Ok((items, groups.len()))
}

mod editing;
#[cfg(test)]
mod tests;
pub(super) use editing::Edit;
mod modules;
mod rotation;
mod routing;
mod wires;
use routing::{DOWN, LEFT, RIGHT, Terminal, UP};

// Original documents stored offsets directly under each sketch name.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Layout {
    #[serde(flatten)]
    offsets: BTreeMap<String, Pt>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    turns: BTreeMap<String, u8>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    routes: BTreeMap<String, Vec<Pt>>,
}
impl Layout {
    fn is_empty(&self) -> bool {
        self.offsets.is_empty() && self.turns.is_empty() && self.routes.is_empty()
    }
}
#[derive(Clone, Debug)]
struct Wire {
    key: String,
    points: Vec<Pt>,
}

pub(super) type Layouts = BTreeMap<String, Layout>;

#[derive(Clone, Copy, Debug)]
struct Bounds {
    lo: Pt,
    hi: Pt,
}
impl Bounds {
    fn around([x, y]: Pt, w: f64, h: f64) -> Self {
        Self {
            lo: [x - w, y - h],
            hi: [x + w, y + h],
        }
    }
    fn pad(self, d: f64) -> Self {
        Self {
            lo: self.lo.map(|v| v - d),
            hi: self.hi.map(|v| v + d),
        }
    }
    fn inside(self, p: Pt) -> bool {
        (0..2).all(|i| self.lo[i] <= p[i] && p[i] <= self.hi[i])
    }
    fn overlaps(self, b: Self) -> bool {
        (0..2).all(|i| self.lo[i] < b.hi[i] && self.hi[i] > b.lo[i])
    }
    fn center(self) -> Pt {
        std::array::from_fn(|i| (self.lo[i] + self.hi[i]) * 0.5)
    }
}

struct Target {
    key: String,
    title: String,
    bounds: Bounds,
    label: bool,
}

struct Drawing<'a> {
    sheet: Sheet,
    layout: &'a Layout,
    targets: Vec<Target>,
    terminals: Vec<Terminal>,
}

impl Drawing<'_> {
    fn target(&mut self, d: &Device, role: &str, bounds: Bounds) {
        let title = match role {
            "ref" => format!("Обозначение {}", d.reference),
            "value" => format!("Номинал {}", d.reference),
            "name" => format!("Название {}", d.reference),
            _ => format!("{} · {}", d.reference, d.title),
        };
        self.targets.push(Target {
            key: d.key(role),
            title,
            bounds,
            label: role != "body",
        });
    }
    fn label(&mut self, d: &Device, role: &str, at: Pt, w: f64, h: f64, text: &str) {
        if text.is_empty() {
            return;
        }
        let shift = self
            .layout
            .offsets
            .get(&d.key(role))
            .copied()
            .unwrap_or_default();
        let pos = [at[0] + shift[0], at[1] + shift[1]];
        self.sheet.cell(pos[0], pos[1], w, h, text);
        let width = self.sheet.font.width(text, h).min(w);
        self.target(
            d,
            role,
            Bounds::around(pos, width * 0.5 + 0.35, h * 0.5 + 0.4),
        );
    }
}

fn led(s: &mut Sheet, u: f64, y: f64) {
    s.paths.push((
        1,
        vec![
            [u - 3., y - 2.5],
            [u + 3., y - 2.5],
            [u, y + 2.5],
            [u - 3., y - 2.5],
        ],
    ));
    s.line(1, u - 3., y + 2.5, u + 3., y + 2.5);
    for dy in [-2., 1.] {
        s.line(0, u + 3., y + dy, u + 7., y + dy - 4.);
        s.arrow(u + 7., y + dy - 4., u + 3., y + dy);
    }
}

impl Device {
    fn key(&self, role: &str) -> String {
        format!("{}:{}:{role}", self.reference, self.title)
    }
    fn symbol(&self) -> bool {
        self.kind.is_some_and(|k| k.ports() == 2 || k == Pot)
    }
    fn rows(&self) -> usize {
        if self.symbol() {
            if self.kind == Some(Pot) { 6 } else { 5 }
        } else {
            self.ports.len().max(1) + 3
        }
    }
    fn position(&mut self, top: f64, pitch: f64) {
        if self.symbol() {
            let y = top + self.rows() as f64 * pitch * 0.5;
            let n = self.ports.len() - 1;
            for (i, p) in self.ports.iter_mut().enumerate() {
                p.y = y + if i == 0 {
                    -10.
                } else if i == n {
                    10.
                } else {
                    0.
                };
            }
        } else {
            for (i, p) in self.ports.iter_mut().enumerate() {
                p.y = top + (2.5 + i as f64) * pitch;
            }
        }
    }
    fn draw(&self, out: &mut Drawing, x: f64, top: f64, pitch: f64, sign: f64) {
        let offset = out
            .layout
            .offsets
            .get(&self.key("body"))
            .copied()
            .unwrap_or_default();
        let x = x + offset[0];
        if !self.symbol() {
            return self.module(out, x, top, offset, pitch, sign);
        }
        let a = self.ports[0].y + offset[1];
        let last = self.ports.last().unwrap();
        let b = last.y + offset[1];
        let y = (a + b) * 0.5;
        let u = x + sign * 13.;
        let kind = self.kind.unwrap();
        let mut body = Bounds::around([u, y], if kind == Led { 7. } else { 6. }, 8.);
        if kind == Pot {
            if sign > 0. {
                body.lo[0] = x + 2.;
            } else {
                body.hi[0] = x - 2.;
            }
        }
        out.target(self, "body", body);
        out.label(
            self,
            "ref",
            [u + sign * 19., y - 3.5],
            21.,
            3.5,
            &self.reference,
        );
        out.label(
            self,
            "value",
            [u + sign * 19., y + 3.5],
            21.,
            2.5,
            &self.value,
        );
        let s = &mut out.sheet;
        out.terminals
            .push(Terminal::new([u, a], self.ports[0].net, DOWN));
        out.terminals.push(Terminal::new([u, b], last.net, UP));
        if kind == Pot {
            s.line(0, x, y, u - sign * 2., y);
            s.arrow(u - sign * 2., y, x, y);
            out.terminals.push(Terminal::new(
                [x, y],
                self.ports[1].net,
                if sign > 0. { RIGHT } else { LEFT },
            ));
        }
        let gap = match kind {
            Resistor | Pot => {
                s.rect(u - 2., y - 5., 4., 10.);
                5.
            }
            Led => {
                led(s, u, y);
                2.5
            }
            Ceramic | Electrolytic | Supply => {
                s.line(1, u - 4., y - 1., u + 4., y - 1.);
                let r = if kind == Supply { 2. } else { 4. };
                s.line(1, u - r, y + 1., u + r, y + 1.);
                if kind != Ceramic {
                    s.text(u - 4., y - 4., 2.5, "+");
                }
                1.
            }
            Button => {
                s.ring(u, y - 4., 0.65);
                s.ring(u, y + 4., 0.65);
                s.line(1, u, y + 4., u - 4., y - 3.);
                s.line(0, u - 2., y, u - 6., y);
                s.line(0, u - 6., y - 2., u - 6., y + 2.);
                4.
            }
            _ => {
                s.ring(u, y, 5.);
                s.text(
                    u,
                    y,
                    3.5,
                    match kind {
                        Ammeter => "A",
                        Voltmeter => "V",
                        _ => "M",
                    },
                );
                s.text(u - 4., y - 6., 2.5, "+");
                5.
            }
        };
        s.line(0, u, a, u, y - gap);
        s.line(0, u, y + gap, u, b);
    }
}
fn parts_table(s: &mut Sheet, items: &[Device]) {
    let mut order: Vec<_> = items.iter().collect();
    order.sort_by_key(|d| {
        (
            d.reference.trim_end_matches(char::is_numeric),
            d.reference.len(),
            &d.reference,
        )
    });
    let x = s.w - 190.;
    let bottom = s.h - 72.;
    let y = bottom - 15. - 8. * items.len() as f64;
    s.rect(x, y, 185., bottom - y);
    for a in [20., 130., 140.] {
        s.line(1, x + a, y, x + a, bottom);
    }
    s.line(1, x, y + 15., x + 185., y + 15.);
    s.text(x + 10., y + 5., 2.5, "Поз.");
    s.cell(x + 10., y + 10., 18., 2.5, "обозначение");
    for (u, label) in [(75., "Наименование"), (135., "Кол."), (162.5, "Примечание")]
    {
        s.text(x + u, y + 7.5, 3.5, label);
    }
    for (i, d) in order.iter().enumerate() {
        let v = y + 19. + 8. * i as f64;
        if i > 0 {
            s.line(0, x, v - 4., x + 185., v - 4.);
        }
        s.text(x + 10., v, 3.5, &d.reference);
        s.cell(x + 75., v, 105., 3.5, &d.title);
        s.text(x + 135., v, 3.5, "1");
        s.cell(x + 162.5, v, 42., 3.5, &d.value);
    }
}

fn arrange(
    items: &mut [Device],
    sides: &[usize],
    heights: [usize; 2],
    right: f64,
    bottom: f64,
    pitch: f64,
) -> Vec<Origin> {
    let edge = [82., right - 58.];
    let mut top = heights
        .map(|h| 12. + ((bottom - 12. - pitch * (h as f64 + 0.5)) / (2. * pitch)).floor() * pitch);
    top[1] += pitch / 2.;
    let mut origins = vec![];
    for (d, &side) in items.iter_mut().zip(sides) {
        origins.push(top[side]);
        d.position(top[side], pitch);
        top[side] += d.rows() as f64 * pitch;
    }
    // Order the controller by the opposite terminals. With a single
    // controller, align matching rows directly when spacing allows.
    if items[0].kind.is_none() && !items[0].ports.is_empty() {
        let mut opposite = BTreeMap::new();
        for (d, &side) in items.iter().zip(sides) {
            if side == 1 {
                for p in &d.ports {
                    if let Some(n) = p.net {
                        opposite.entry(n).or_insert(p.y);
                    }
                }
            }
        }
        let board = &mut items[0];
        let target = |p: &Port| {
            p.net
                .and_then(|n| opposite.get(&n).copied())
                .unwrap_or(f64::INFINITY)
        };
        board.ports.sort_by(|a, b| target(a).total_cmp(&target(b)));
        if sides.iter().filter(|&&v| v == 0).count() == 1
            && board.ports.len() > 1
            && target(&board.ports[0]) >= 25.
            && board.ports.iter().all(|p| target(p).is_finite())
            && board
                .ports
                .windows(2)
                .all(|p| (target(&p[1]) - target(&p[0]) - pitch).abs() < 0.01)
        {
            for p in &mut board.ports {
                p.y = target(p);
            }
        } else {
            board.position(origins[0], pitch);
        }
    }

    origins
        .into_iter()
        .zip(sides)
        .map(|(top, &side)| Origin {
            x: edge[side],
            top,
            sign: if side == 0 { -1. } else { 1. },
        })
        .collect()
}
struct Origin {
    x: f64,
    top: f64,
    sign: f64,
}
pub(super) struct Diagram {
    name: String,
    items: Vec<Device>,
    origins: Vec<Origin>,
    pitch: f64,
    nets: Vec<String>,
    wires: Vec<Wire>,
    size: Pt,
    ordinal: usize,
    index: usize,
    total: usize,
    targets: Vec<Target>,
    distributed: bool,
    stale: bool,
}
impl Diagram {
    fn render(&self, c: &Settings, layout: &Layout) -> Result<(Sheet, Vec<Target>, Vec<Wire>)> {
        let [w, h] = self.size;
        let mut out = Drawing {
            sheet: Sheet {
                w,
                h,
                font: c.font,
                circuit: Some(self.name.clone()),
                ..Sheet::blank()
            },
            layout,
            targets: vec![],
            terminals: vec![],
        };
        for (d, o) in self.items.iter().zip(&self.origins) {
            out.place(d, o, self.pitch);
        }
        let paper = Bounds {
            lo: [24., 9.],
            hi: [w - 9., h - 9.],
        };
        let table = Bounds {
            lo: [w - 193., h - 90. - 8. * self.items.len() as f64],
            hi: [w, h],
        };
        let mut obstacles = vec![table];
        for t in &out.targets {
            let b = t.bounds;
            if !paper.inside(b.lo) || !paper.inside(b.hi) || b.overlaps(table) {
                return Err(format!("{} вне поля схемы", t.title).into());
            }
            if obstacles.iter().skip(1).any(|&r| b.pad(0.55).overlaps(r)) {
                return Err(format!("{} перекрывает другой объект", t.title).into());
            }
            obstacles.push(b);
        }
        let mut s = out.sheet;
        let wires = routing::connect(
            &mut s,
            &out.terminals,
            &obstacles,
            &self.nets,
            self.distributed,
            &layout.routes,
        )?;
        parts_table(&mut s, &self.items);
        let base = c
            .code
            .trim()
            .trim_end_matches("СБ")
            .trim_end_matches("Э3")
            .trim();
        let code = if self.ordinal == 0 {
            format!("{base} Э3")
        } else {
            format!("{base} Э3.{}", self.ordinal)
        };
        s.stamp(c, &self.name, code.trim(), "", self.index, self.total);
        Ok((s, out.targets, wires))
    }
}
pub(super) fn create(
    scene: &Scene,
    name: &str,
    c: &Settings,
    ordinal: usize,
    index: usize,
    total: usize,
) -> Result<Sheet> {
    let (mut items, count) = devices(scene)?;
    if items.is_empty() {
        return Err("Пустая схема Arduino".into());
    }
    let mut heights = [0, 0];
    let mut sides = vec![];
    for (i, d) in items.iter().enumerate() {
        let side =
            usize::from(i > 0 && (heights[0] >= heights[1] || i <= 2 && items[0].kind.is_none()));
        sides.push(side);
        heights[side] += d.rows();
    }
    let rows = heights[0].max(heights[1]) as f64 + 0.5;
    let table = 87. + items.len() as f64 * 8.;

    let mut pitch = 7.;
    let mut size = [1189., 841.];
    let mut origins = vec![];
    for (w, h) in [
        (210., 297.),
        (420., 297.),
        (594., 420.),
        (841., 594.),
        (1189., 841.),
    ] {
        let (right, bottom) = if w == 210. {
            (205., h - table - 12.)
        } else {
            (w - 198., h - 14.)
        };
        pitch = if rows * 8. <= bottom - 12. { 8. } else { 7. };
        if h - table >= 12. && rows * pitch <= bottom - 12. && count as f64 * 3. <= right - 140. {
            size = [w, h];
            origins = arrange(&mut items, &sides, heights, right, bottom, pitch);
            break;
        }
    }
    let distributed = origins.is_empty();
    if distributed {
        let (mut x, mut top) = (81., 15.);
        for d in &mut items {
            let h = d.rows() as f64 * pitch;
            if top + h > size[1] - 24. {
                x += 87.;
                top = 15.;
            }
            d.position(top, pitch);
            origins.push(Origin { x, top, sign: -1. });
            top += h;
        }
    }
    // Key a net by its physical terminals, independently of numbering or routing order.
    let mut contacts = vec![vec![]; count];
    for d in &items {
        for p in &d.ports {
            if let Some(n) = p.net {
                contacts[n].push(format!("{}.{}", d.reference, p.id));
            }
        }
    }
    let nets = contacts
        .into_iter()
        .map(|mut ids| {
            ids.sort();
            ids.join(" ")
        })
        .collect();
    let mut diagram = Diagram {
        name: name.into(),
        items,
        origins,
        pitch,
        nets,
        wires: vec![],
        size,
        ordinal,
        index,
        total,
        targets: vec![],
        distributed,
        stale: false,
    };
    let empty = Layout::default();
    let offsets = c.circuit_layouts.get(name).unwrap_or(&empty);
    let (mut sheet, targets, wires) = match diagram.render(c, offsets) {
        Ok(rendered) => rendered,
        Err(_) if !offsets.is_empty() => {
            // A changed circuit may no longer fit its saved layout.
            diagram.stale = true;
            diagram.render(c, &empty)?
        }
        Err(e) => return Err(e),
    };
    diagram.targets = targets;
    diagram.wires = wires;
    sheet.diagram = Some(Box::new(diagram));
    Ok(sheet)
}
