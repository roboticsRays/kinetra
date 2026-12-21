//! Display-only controls must not reset a running sketch or re-sample its history.
use super::*;
use sim::scope::{COLUMNS, Input, ROWS, Scale, TIME_US, Trace, VOLTS, Wave};
mod plot;
use plot::Sweep;

const CHANNELS: [Color32; 2] = [
    Color32::from_rgb(255, 201, 72),
    Color32::from_rgb(60, 225, 222),
];
const SCREEN: Color32 = Color32::from_rgb(12, 26, 41);
const SOFT: Color32 = Color32::from_rgb(169, 193, 213);

fn time_unit(us: u64) -> String {
    if us >= 1_000_000 {
        format!("{} с", us as f64 / 1e6)
    } else if us >= 1000 {
        format!("{} мс", us as f64 / 1000.)
    } else {
        format!("{us} мкс")
    }
}
fn time_step(i: usize) -> String {
    format!("{}/дел", time_unit(u64::from(TIME_US[i])))
}
fn voltage_step(i: usize) -> String {
    let v = VOLTS[i];
    if v < 1. {
        format!("{:.0} мВ/дел", v * 1000.)
    } else {
        format!("{v} В/дел")
    }
}

pub(super) fn instrument(
    p: &Painter,
    corner: Pos2,
    s: f32,
    part: &Part,
    state: Option<(&Simulation, usize)>,
    preview: bool,
) {
    let pt = |x, y| corner + vec2(x, y) * s;
    let rect = |x, y, w, h| Rect::from_min_size(pt(x, y), vec2(w, h) * s);
    let text = |x, y, size, c, t: &str| {
        if s >= 0.36 {
            p.text(
                pt(x, y),
                Align2::CENTER_CENTER,
                t,
                FontId::proportional(size * s),
                c,
            );
        }
    };
    let rim = Color32::from_rgb(48, 66, 85);
    p.rect_filled(
        rect(4., 6., 390., 266.),
        13. * s,
        Color32::from_black_alpha(46),
    );
    p.rect_filled(rect(0., 0., 391., 267.), 12. * s, SCREEN);
    p.rect_filled(
        rect(2., 2., 387., 260.),
        11. * s,
        Color32::from_rgb(106, 128, 149),
    );
    p.rect_filled(rect(3., 4., 385., 259.), 10. * s, rim);
    p.rect_filled(rect(46., 10., 334., 246.), 7. * s, SCREEN);
    for (k, name) in ["A", "B", "GND"].into_iter().enumerate() {
        let [x, y] = part.pad(k as u8);
        let c = if k == 2 { SOFT } else { CHANNELS[k] };
        text(x, y - 25., if k == 2 { 11. } else { 14. }, c, name);
        for (r, fill) in [(16., SCREEN), (14., c), (10., rim), (7., SCREEN)] {
            p.circle_filled(pt(x, y), r * s, fill);
        }
    }
    let area = rect(57., 47., 312., 172.);
    if preview {
        for k in 0..=4 {
            p.vline(
                area.left() + area.width() * k as f32 / 4.,
                area.y_range(),
                Stroke::new(1., rim),
            );
        }
        for (i, c) in CHANNELS.iter().enumerate() {
            let y = 112. + i as f32 * 94.;
            let mut pts = vec![];
            for n in 0..(2 + i) {
                let w = 305. / (2 + i) as f32;
                let x = 60. + w * n as f32;
                pts.extend([
                    pt(x, y),
                    pt(x + w * 0.2, y),
                    pt(x + w * 0.2, y - 57.),
                    pt(x + w * 0.68, y - 57.),
                    pt(x + w * 0.68, y),
                    pt(x + w, y),
                ]);
            }
            p.add(Shape::line(pts, Stroke::new(1.7, *c)));
        }
        return;
    }
    let scale = Scale::from_value(part.value);
    let sweep = Sweep::new(state, scale);
    if s >= 0.36 || sweep.trace.is_some() && s >= 0.10 {
        sweep.paint(p, area, false);
    }
    for (ch, c) in CHANNELS.iter().enumerate() {
        let x = 135. + ch as f32 * 156.;
        text(x, 28., 14., *c, &sweep.caption(ch, false));
    }
    text(135., 237., 13., SOFT, &time_step(scale.time));
    text(291., 237., 13., SOFT, &voltage_step(scale.voltage));
}

pub(super) struct Panel {
    id: usize,
    offset: f32,
    back_us: f64,
}
impl Panel {
    pub fn new(id: usize) -> Self {
        Self {
            id,
            offset: 0.,
            back_us: 0.,
        }
    }
}

fn presets(ui: &mut Ui, tag: &str, current: &mut usize, len: usize, label: fn(usize) -> String) {
    ComboBox::from_id_salt(tag)
        .width(119.)
        .selected_text(label(*current))
        .show_ui(ui, |ui| {
            for i in 0..len {
                ui.selectable_value(current, i, label(i));
            }
        });
}

impl Lab {
    fn scope_scale(&mut self, ui: &mut Ui, id: usize) -> Scale {
        let mut scale = Scale::from_value(self.scene.parts[id - 1].value);
        let wide = ui.available_width() > 482.;
        if wide {
            ui.label("Время");
        }
        presets(ui, "scope-time", &mut scale.time, TIME_US.len(), time_step);
        if wide {
            ui.label("Напряжение");
        }
        presets(
            ui,
            "scope-volts",
            &mut scale.voltage,
            VOLTS.len(),
            voltage_step,
        );
        if self.scene.parts[id - 1].value != scale.value() {
            self.record(self.scene.clone());
            self.scene.parts[id - 1].value = scale.value();
        }
        scale
    }
    pub(super) fn scope_controls(&mut self, ui: &mut Ui, id: usize) {
        if ui.available_width() > 620. {
            ui.colored_label(BLUE, format!("{}  Осциллограф", self.designation(id).0));
            ui.separator();
        }
        self.scope_scale(ui, id);
        if ui
            .button("Развернуть")
            .on_hover_text("Открыть графики на всё поле схемы")
            .clicked()
        {
            self.tools.scope = Some(Panel::new(id));
        }
    }

    pub(super) fn scope_panel(&mut self, ui: &mut Ui) -> bool {
        let Some(mut view) = self.tools.scope.take() else {
            return false;
        };
        let id = view.id;
        if self.tools.selected != Some(Selection::Part(id))
            || self
                .scene
                .parts
                .get(id - 1)
                .is_none_or(|p| p.kind != Component::Oscilloscope)
        {
            return false;
        }
        let mut close = ui.input(|i| i.key_pressed(Key::Escape));
        let mut scale = Scale::from_value(self.scene.parts[id - 1].value);
        Frame::new().inner_margin(7).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                close |= ui.button("К схеме").clicked();
                ui.separator();
                scale = self.scope_scale(ui, id);
                if ui.button("Сбросить сдвиг").clicked() {
                    view.offset = 0.;
                    view.back_us = 0.;
                }
            });
        });
        if close {
            ui.ctx().request_repaint();
            return true;
        }
        let (body, res) = ui.allocate_exact_size(
            ui.available_size().max(vec2(1., 1.)),
            Sense::click_and_drag(),
        );
        let p = ui.painter_at(body);
        p.rect_filled(body, 7., SCREEN);
        let r = Rect::from_min_max(body.min + vec2(72., 62.), body.max - vec2(30., 67.));
        if r.width() < 100. || r.height() < 54. {
            p.text(
                body.center(),
                Align2::CENTER_CENTER,
                "Увеличьте область схемы",
                FontId::proportional(14.),
                SOFT,
            );
            self.tools.scope = Some(view);
            return true;
        }
        let mut sweep = Sweep::new(self.sim.as_ref().map(|s| (s, id - 1)), scale);
        let span = scale.span_us();
        if self.running || self.sim.is_none() {
            view.back_us = 0.;
        }
        if res.dragged() {
            let delta = res.drag_delta();
            view.offset = (view.offset
                + delta.y / r.height() * ROWS as f32 * scale.volts() * sweep.lanes().len() as f32)
                .clamp(-50., 50.);
            if !self.running {
                view.back_us += f64::from(delta.x / r.width()) * span as f64;
            }
        }
        if let Some(trace) = sweep.trace {
            let max = sweep.start.saturating_sub(trace.start_us());
            view.back_us = view.back_us.clamp(0., max as f64);
            sweep.start -= view.back_us.round() as u64;
        }
        sweep.offset = view.offset;
        for (ch, c) in CHANNELS.iter().enumerate() {
            let at = body.min + vec2(18. + ch as f32 * body.width() * 0.49, 25.);
            p.circle_filled(at, 4., *c);
            p.text(
                at + vec2(12., 0.),
                Align2::LEFT_CENTER,
                sweep.caption(ch, body.width() > 580.),
                FontId::monospace(if body.width() > 580. { 14. } else { 12. }),
                *c,
            );
        }
        sweep.paint(&p, r, true);
        for n in 0..=COLUMNS {
            if n % 2 == 1 && r.width() < 760. {
                continue;
            }
            let x = r.left() + r.width() * n as f32 / COLUMNS as f32;
            let tick = span * u64::from(n) / u64::from(COLUMNS);
            p.text(
                pos2(x, r.bottom() + 19.),
                Align2::CENTER_CENTER,
                if n == 0 {
                    "0".to_owned()
                } else {
                    time_unit(tick)
                },
                FontId::monospace(11.5),
                SOFT,
            );
        }
        let status = if let Some(cursor) = res.hover_pos().filter(|pt| r.contains(*pt))
            && let Some(trace) = sweep.trace
        {
            let us = sweep.start
                + (((cursor.x - r.left()) / r.width() * span as f32) as u64).min(span - 1);
            p.vline(cursor.x, r.y_range(), Stroke::new(1., SOFT));
            let reading = |ch| trace.at(ch, us).map_or("—".into(), |v| format!("{v:.3} В"));
            format!(
                "t = {:.6} с     A  {}     B  {}",
                us as f64 / 1e6,
                reading(0),
                reading(1)
            )
        } else if self.running {
            "Пауза остановит запись. Тяните график вверх или вниз для сдвига шкалы.".into()
        } else if self.sim.is_some() {
            "Пауза · Перетаскивайте график для просмотра истории".into()
        } else {
            "A и B — сигналы, GND — общий провод".into()
        };
        p.text(
            body.left_bottom() + vec2(15., -16.),
            Align2::LEFT_CENTER,
            status,
            FontId::proportional(12.),
            SOFT,
        );
        res.on_hover_cursor(CursorIcon::Crosshair);
        self.tools.scope = Some(view);
        true
    }
}
