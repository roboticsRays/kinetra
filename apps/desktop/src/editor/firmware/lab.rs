//! One sketch, its circuit, and a disposable virtual Uno. Only the circuit
//! is persisted. Undo never resumes a stale program.
use super::*;
use solidarcad_firmware::{Controller, nano};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Board(Controller),
    Device(Component),
}
use solidarcad_firmware::{
    self as sim, Kind as Component, Part, Pin, Point, Scene, Simulation, Wire, breadboard as bb,
    uno,
};
mod canvas;
mod library;
mod monitor;
mod paint;
mod properties;
pub(in crate::editor) use properties::{DRIVER, STRIP, nominal};
mod scope;
#[cfg(test)]
mod tests;
mod wire;

const ERROR: Color32 = Color32::from_rgb(183, 54, 46);
const COLORS: [Color32; 6] = [
    Color32::from_rgb(222, 60, 55),
    Color32::from_rgb(41, 54, 75),
    Color32::from_rgb(33, 147, 101),
    Color32::from_rgb(23, 106, 242),
    Color32::from_rgb(227, 151, 20),
    Color32::from_rgb(148, 78, 196),
];

#[derive(PartialEq, Clone, Copy)]
enum Selection {
    Part(usize),
    Wire(usize),
}
struct Drag {
    id: usize,
    from: Point,
    before: Scene,
}
#[derive(Default)]
struct Tools {
    selected: Option<Selection>,
    pending: Option<(Pin, Vec<Point>)>,
    drag: Option<Drag>,
    bending: Option<wire::BendDrag>,
    bend: Option<(usize, usize)>,
    pan: bool,
    scope: Option<scope::Panel>,
    tuning: Option<usize>,
    unit: Option<(usize, Component, usize)>,
    color: usize,
}
pub(super) struct Lab {
    pub(super) scene: Scene,
    pub(super) stage: simulation::Stage,
    saved: Scene,
    disk: Option<String>,
    load_error: Option<String>,
    undo: Vec<Scene>,
    redo: Vec<Scene>,
    tools: Tools,
    query: String,
    placed: bool,
    hand: bool,
    grid: bool,
    zoom: f32,
    center: Pos2,
    pub(super) sim: Option<Simulation>,
    monitor: monitor::Monitor,
    pub(super) running: bool,
    last: f64,
    note: String,
    error: bool,
}

fn motor_readout(motor: sim::Motor) -> String {
    if motor.rpm.abs() < 0.5 {
        return "Остановлен".to_owned();
    }
    format!(
        "{} · {:.0} об/мин",
        if motor.rpm > 0. {
            "Вперёд"
        } else {
            "Назад"
        },
        motor.rpm.abs()
    )
}

impl Lab {
    pub(super) fn title(&self) -> &'static str {
        if self.scene.has_board {
            self.scene.controller.title()
        } else if self.scene.parts.iter().any(|p| p.kind == Component::Supply) {
            "Без платы"
        } else {
            "Arduino Uno R3"
        }
    }
    pub(super) fn new(scene: Scene) -> Self {
        let mut lab = Self {
            stage: Default::default(),
            saved: scene.clone(),
            scene,
            disk: None,
            load_error: None,
            undo: vec![],
            redo: vec![],
            tools: Tools {
                color: 3,
                ..Default::default()
            },
            query: String::new(),
            placed: false,
            hand: false,
            grid: true,
            zoom: 1.,
            center: canvas::HOME,
            sim: None,
            monitor: monitor::Monitor::default(),
            running: false,
            last: 0.,
            note: String::new(),
            error: false,
        };
        lab.fit();
        lab
    }
    fn path(path: &Path) -> std::path::PathBuf {
        path.with_extension("sldrcircuit")
    }
    pub(super) fn load(path: &Path) -> Self {
        let file = Self::path(path);
        let read = || -> Result<Self> {
            if file.is_symlink() {
                return Err("Ссылка вместо файла схемы".into());
            }
            if !file.try_exists()? {
                return Ok(Self::new(Scene::default()));
            }
            if !file.is_file() || file.metadata()?.len() > 1024 * 1024 {
                return Err("Нужен файл схемы до 1 МБ".into());
            }
            let text = std::fs::read_to_string(&file)?;
            let mut lab = Self::new(Scene::decode(&text)?);
            lab.disk = Some(text);
            Ok(lab)
        };
        read().unwrap_or_else(|e| {
            let mut lab = Self::new(Scene::default());
            lab.load_error = Some(format!(
                "Не открыта схема {}. {e}. Сохраните под новым именем.",
                file.display()
            ));
            lab
        })
    }
    pub(super) fn placeholder(&self) -> bool {
        self.disk.is_none() && !self.dirty() && !self.scene.has_board && self.scene.parts.is_empty()
    }
    pub(super) fn drawing_scene(&self) -> Result<&Scene> {
        if let Some(msg) = &self.load_error {
            return Err(msg.clone().into());
        }
        Ok(&self.scene)
    }
    pub(super) fn dirty(&self) -> bool {
        self.scene != self.saved
    }
    pub(super) fn prepare(&self, path: &Path, same: bool) -> Result<Option<String>> {
        let file = Self::path(path);
        if same {
            if let Some(msg) = &self.load_error {
                return Err(msg.clone().into());
            }
            if !self.dirty() && self.disk.is_some() {
                return Ok(None);
            }
        }
        let expected = if same { self.disk.as_ref() } else { None };
        if file.is_symlink()
            || match expected {
                Some(data) => {
                    !file.is_file()
                        || file.metadata()?.len() != data.len() as u64
                        || std::fs::read_to_string(&file)? != *data
                }
                None => file.try_exists()?,
            }
        {
            return Err(format!(
                "Схема уже существует или изменена извне. Выберите новый путь для {}",
                file.display()
            )
            .into());
        }
        Ok(Some(self.scene.encode()?))
    }
    pub(super) fn stage(&self, save: &mut storage::Batch, path: &Path, same: bool) -> Result<Option<String>> {
        let data = self.prepare(path, same)?;
        if let Some(ref data) = data {
            let expected = self.disk.as_ref().filter(|_| same).map(|s| storage::digest(s.as_bytes()));
            save.add(&Self::path(path), data.as_bytes(), expected)?;
        }
        Ok(data)
    }
    pub(super) fn saved_scene(&mut self, data: String) {
        self.disk = Some(data);
        self.load_error = None;
        self.saved = self.scene.clone();
    }
    pub(super) fn stop(&mut self) {
        self.sim = None;
        self.monitor.reset();
        self.running = false;
        self.note.clear();
        self.error = false;
    }
    fn fail(&mut self, msg: String) {
        self.stop();
        self.error = true;
        self.note = msg;
    }
    fn prepare_sim(&mut self, code: &str) -> std::result::Result<Simulation, String> {
        if let Some(msg) = &self.load_error {
            return Err(msg.clone());
        }
        let mut sim = Simulation::new(
            sim::compile(if self.scene.has_board { code } else { STARTER })?,
            &self.scene,
        )?;
        sim.advance(&self.scene, 1)?;
        Ok(sim)
    }
    // Previews advance only a separate copy of the bundled sketch.
    pub(super) fn example_preview(scene: Scene, code: &str) -> Self {
        let mut lab = Self::new(scene);
        lab.grid = false;
        lab.sim = lab.prepare_sim(code).ok();
        if lab
            .scene
            .parts
            .iter()
            .any(|p| p.kind == Component::Oscilloscope)
        {
            lab.advance(12);
        }
        lab
    }
    pub(super) fn paint_preview(&self, painter: &Painter, area: Rect) {
        let view = canvas::View::new(area, self.zoom, self.center);
        self.paint(&painter.with_clip_rect(area), view, None, None);
    }
    pub(super) fn wired_pin(&self, name: &str) -> bool {
        for p in &self.scene.parts {
            if let Some((b, axis)) = self.scene.driver_socket(p)
                && self.scene.shield_on_uno(&self.scene.parts[b])
            {
                let pins = &sim::cnc::CONTROL;
                let axis = sim::cnc::control_axis(axis, self.scene.parts[b].value);
                let idx = 1 + 2 * usize::from(axis);
                if [pins[0], pins[idx], pins[idx + 1]].iter().any(|&pin| {
                    self.scene
                        .controller
                        .pin_name(pin)
                        .eq_ignore_ascii_case(name)
                }) {
                    return true;
                }
            }
        }
        self.scene
            .wires
            .iter()
            .flat_map(|w| [w.a, w.b])
            .any(|Pin(id, k)| {
                id == 0 && self.scene.controller.pin_name(k).eq_ignore_ascii_case(name)
            })
    }
    pub(super) fn focus_controls(&mut self) {
        if let Some(i) = self
            .scene
            .parts
            .iter()
            .position(|p| matches!(p.kind, Component::Pot | Component::Oscilloscope))
        {
            self.tools.selected = Some(Selection::Part(i + 1));
        }
    }
    pub(super) fn start(&mut self, code: &str, now: f64, verify: bool) {
        self.stop();
        match self.prepare_sim(code) {
            Ok(_) if verify => self.note = "Скетч разобран, схема и первый такт проверены.".into(),
            Ok(sim) => {
                self.sim = Some(sim);
                self.running = true;
                self.last = now;
            }
            Err(e) => self.fail(e),
        }
    }
    fn advance(&mut self, ms: u32) {
        if let Some(sim) = &mut self.sim
            && let Err(e) = sim.advance(&self.scene, ms)
        {
            self.fail(e)
        }
    }
    pub(super) fn remember(&mut self, previous: Scene) {
        if previous == self.scene {
            return;
        }
        if let Err(e) = self.scene.check() {
            self.scene = previous;
            self.tools = Tools {
                color: self.tools.color,
                ..Default::default()
            };
            self.fail(e);
            return;
        }
        self.stop();
        self.record(previous);
    }
    fn record(&mut self, previous: Scene) {
        self.redo.clear();
        if self.undo.len() >= 64 {
            self.undo.remove(0);
        }
        self.undo.push(previous);
    }
    fn change(&mut self, edit: impl FnOnce(&mut Scene)) {
        let old = self.scene.clone();
        edit(&mut self.scene);
        self.remember(old);
    }
    fn history(&mut self, forward: bool) {
        let (src, dst) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(s) = src.pop() {
            self.stage = Default::default();
            dst.push(std::mem::replace(&mut self.scene, s));
            self.tools = Tools {
                color: self.tools.color,
                ..Default::default()
            };
            self.stop()
        }
    }
    fn delete(&mut self) {
        self.tools.pending = None;
        if self.remove_bend() {
            return;
        }
        match self.tools.selected.take() {
            Some(Selection::Part(i)) => self.change(|s| s.remove(i)),
            Some(Selection::Wire(i)) => self.change(|s| {
                s.wires.remove(i);
            }),
            None => {}
        }
    }
    pub(super) fn tick(&mut self, ctx: &Context) {
        if !self.running {
            return;
        }
        let now = ctx.input(|i| i.time);
        let ms = ((now - self.last) * 1000.).floor().clamp(0., 100.) as u32;
        if ms > 0 {
            self.last = if ms == 100 {
                now
            } else {
                self.last + ms as f64 / 1000.
            };
            self.advance(ms)
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
    pub(super) fn controls(&mut self, ui: &mut Ui, code: &str) {
        let now = ui.input(|i| i.time);
        if ui
            .button("Проверить")
            .on_hover_text("Проверить скетч и первый такт в симуляторе")
            .clicked()
        {
            self.start(code, now, true)
        }
        let caption = if self.running {
            "Пауза"
        } else if self.sim.is_some() {
            "Продолжить"
        } else {
            "Запустить"
        };
        if ui.add_sized([108., 32.], primary(caption)).clicked() {
            if self.sim.is_none() {
                self.start(code, now, false)
            } else {
                self.running = !self.running;
                self.last = now;
            }
        }
        if ui
            .add_enabled(self.sim.is_some(), Button::new("Стоп"))
            .clicked()
        {
            self.stop()
        }
        if ui
            .add_enabled(!self.running, Button::new("+100 мс"))
            .on_hover_text("Выполнить 100 мс и остановиться на паузе")
            .clicked()
        {
            if self.sim.is_none() {
                self.start(code, now, false);
                self.running = false;
                self.advance(99)
            } else {
                self.advance(100)
            }
        }
        ui.monospace(format!(
            "{:.3} с",
            self.sim.as_ref().map_or(0, |s| s.millis) as f64 / 1000.
        ));
    }
    pub(super) fn status(&self, ui: &mut Ui) {
        if let Some(msg) = &self.load_error {
            ui.colored_label(ERROR, msg);
        } else if !self.note.is_empty() {
            ui.colored_label(if self.error { ERROR } else { ui.colors().good }, &self.note);
        } else if let Some(sim) = &self.sim {
            let count = self
                .scene
                .parts
                .iter()
                .filter(|p| p.kind == Component::Led)
                .count();
            let lit = sim.signals.led.iter().filter(|l| **l > 0).count();
            ui.colored_label(
                if self.running { ui.colors().good } else { ui.colors().muted },
                if self.running {
                    "Выполняется"
                } else {
                    "Пауза"
                },
            );
            if count > 0 {
                ui.monospace(format!(
                    "D13 {}   •   Горят {lit} из {count}",
                    if sim.board.pwm[13] > 0 { "HIGH" } else { "LOW" }
                ));
            }
            let mut total = 0;
            let mut active = 0;
            for (i, p) in self.scene.parts.iter().enumerate() {
                if p.kind == Component::Ws2812b {
                    total += p.value as usize;
                    active += sim
                        .pixels(i)
                        .iter()
                        .take(p.value as usize)
                        .filter(|&&c| c != [0; 3])
                        .count();
                }
            }
            if total > 0 {
                ui.monospace(format!("WS2812B   •   Светятся {active} из {total}"));
            }
            for (i, _) in self
                .scene
                .parts
                .iter()
                .enumerate()
                .filter(|(_, p)| p.kind.dc())
                .take(4)
            {
                let (code, _) = self.designation(i + 1);
                if let Some(tire) = self
                    .scene
                    .world
                    .chassis
                    .as_ref()
                    .and_then(|c| c.traction.as_ref())
                    .and_then(|g| {
                        g.wheels
                            .iter()
                            .find(|t| Some(t.device) == self.scene.parts[i].device)
                    })
                {
                    let mut wheel = sim.motors[i];
                    wheel.rpm *= f32::from(tire.sign);
                    let side = if tire.right < 0. {
                        "левое"
                    } else {
                        "правое"
                    };
                    ui.monospace(format!("{code} · {side}  {}", motor_readout(wheel)));
                } else {
                    ui.monospace(format!("{code}  {}", motor_readout(sim.motors[i])));
                }
            }
            for (i, _) in self
                .scene
                .parts
                .iter()
                .enumerate()
                .filter(|(_, p)| p.kind.servo())
                .take(3)
            {
                let (code, _) = self.designation(i + 1);
                if sim.signals.unpowered[i] {
                    ui.colored_label(ERROR, format!("{code} · Проверьте питание и GND"));
                } else {
                    ui.monospace(format!("{code}  {:.0}°", sim.angles[i]));
                }
            }
            for (i, _) in self
                .scene
                .parts
                .iter()
                .enumerate()
                .filter(|(_, p)| p.kind == Component::Nema17)
                .take(4)
            {
                let code = self.designation(i + 1).0;
                match sim.signals.steppers.iter().find(|d| d.motor == Some(i)) {
                    None => {
                        ui.colored_label(ERROR, format!("{code} · Проверьте драйвер и обмотки"));
                    }
                    Some(_) if sim.signals.unpowered[i] => {
                        ui.colored_label(ERROR, format!("{code} · Проверьте VMOT, VDD и GND"));
                    }
                    Some(d) => {
                        ui.monospace(format!(
                            "{code}  {:.1}°  {}",
                            sim.angles[i],
                            if d.enabled {
                                format!("1/{}", d.micro)
                            } else {
                                "Отключён".into()
                            }
                        ));
                    }
                }
            }
            if let Some(i) = sim.signals.overload.iter().position(|v| *v) {
                ui.colored_label(
                    ERROR,
                    format!(
                        "{} · Перегрузка {:.2} Вт, выход отключён",
                        self.designation(i + 1).0,
                        sim.signals.load_w[i]
                    ),
                );
            }
            if sim.signals.missing_resistor {
                ui.colored_label(ERROR, "Светодиод без резистора");
            } else if let Some(reason) = self.scene.parts.iter().enumerate().find_map(|(i, c)| {
                if c.kind != Component::Led {
                    return None;
                }
                match (sim.signals.at(Pin(i + 1, 0)), sim.signals.at(Pin(i + 1, 1))) {
                    (Some(a), Some(b)) if a < b => Some("Проверьте полярность светодиода"),
                    (None, _) | (_, None) => Some("Проверьте цепь светодиода и pinMode"),
                    _ => None,
                }
            }) {
                ui.colored_label(ERROR, reason);
            }
        } else if let Err(e) = sim::inspect(&self.scene) {
            ui.colored_label(ERROR, e);
        } else {
            ui.colored_label(
                ui.colors().muted,
                if self.title() == "Без платы" {
                    "Автономное питание • скетч не выполняется"
                } else {
                    "Симулятор   •   Подмножество Arduino C++"
                },
            );
        }
    }
}
