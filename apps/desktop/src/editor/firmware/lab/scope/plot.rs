use super::*;

const LINE: Color32 = Color32::from_rgb(39, 61, 80);
const ZERO: Color32 = Color32::from_rgb(91, 126, 145);
pub(super) struct Sweep<'a> {
    pub scale: Scale,
    pub start: u64,
    pub input: Option<&'a Input>,
    pub trace: Option<&'a Trace>,
    // Voltage at the first horizontal division above the bottom.
    pub offset: f32,
}

impl<'a> Sweep<'a> {
    pub fn new(state: Option<(&'a Simulation, usize)>, scale: Scale) -> Self {
        let trace = state.and_then(|(sim, i)| sim.trace(i));
        let input = state.and_then(|(sim, i)| sim.signals.scopes.iter().find(|p| p.part == i));
        Self {
            scale,
            start: trace.map_or(0, |t| t.sweep_start(scale, true)),
            input,
            trace,
            offset: 0.,
        }
    }
    pub fn caption(&self, ch: usize, detail: bool) -> String {
        let mut name = if ch == 0 { "A" } else { "B" }.to_owned();
        if let Some(input) = self.input {
            if let Some(k) = input.pins[ch] {
                name.push_str(&format!("  {}", input.controller.pin_name(k)));
            }
            match input.waves[ch] {
                Wave::Open => name.push_str("   —"),
                Wave::Level(v) => name.push_str(&format!("   {v:.2} В")),
                Wave::Pulse { period_us, high_us } => {
                    if detail {
                        name.push_str(&format!("   {:.1} Гц", 1e6 / f32::from(period_us)));
                    }
                    name.push_str(&format!(
                        "   {:.0}%",
                        100. * f32::from(high_us) / f32::from(period_us)
                    ));
                }
            }
        }
        name
    }
    pub fn hint(&self) -> Option<&'static str> {
        match self.input {
            None => Some("Запустите симуляцию"),
            Some(p) if !p.ground => Some("Подключите GND"),
            Some(p) if p.waves == [Wave::Open; 2] => Some("Нет сигнала на A и B"),
            _ => None,
        }
    }
    pub fn lanes(&self) -> Vec<usize> {
        // Keep a trace visible after its source becomes high impedance.
        let mut channels = Vec::new();
        if let Some(t) = self.trace {
            for ch in 0..2 {
                if t.has_signal(ch, self.start, self.start + self.scale.span_us()) {
                    channels.push(ch);
                }
            }
        }
        if channels.is_empty() {
            channels.push(0);
        }
        channels
    }
    pub fn paint(&self, p: &Painter, r: Rect, large: bool) {
        let channels = self.lanes();
        let gap = if large { 16. } else { 5. };
        let h = (r.height() + gap) / channels.len() as f32 - gap;
        if h <= 1. || r.width() <= 1. {
            return;
        }
        for (row, &ch) in channels.iter().enumerate() {
            let area =
                Rect::from_min_size(r.min + vec2(0., row as f32 * (h + gap)), vec2(r.width(), h));
            self.lane(p, area, ch, large);
        }
        if let Some(text) = self.hint()
            && self.input.is_none_or(|i| !i.ground)
        {
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(if large {
                    16.
                } else {
                    (r.width() / 21.).clamp(7., 20.)
                }),
                SOFT,
            );
        }
    }
    fn lane(&self, p: &Painter, r: Rect, ch: usize, large: bool) {
        let dv = self.scale.volts();
        let bottom = self.offset - dv;
        let y = |v: f32| r.bottom() - r.height() * (v - bottom) / (dv * ROWS as f32);
        for k in 0..=COLUMNS {
            let x = r.left() + r.width() * k as f32 / COLUMNS as f32;
            p.vline(x, r.y_range(), Stroke::new(0.9, LINE));
        }
        for k in 0..=ROWS {
            let level = bottom + dv * k as f32;
            let py = y(level);
            p.hline(r.x_range(), py, Stroke::new(0.9, LINE));
            if large && (r.height() >= 152. || k % 2 == 1) {
                let label: String = if level.abs() < 0.0001 {
                    "0".into()
                } else {
                    format!("{level:.2}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .into()
                };
                p.text(
                    pos2(r.left() - 9., py),
                    Align2::RIGHT_CENTER,
                    label,
                    FontId::monospace(11.5),
                    SOFT,
                );
            }
        }
        if (r.top()..=r.bottom()).contains(&y(0.)) {
            p.hline(r.x_range(), y(0.), Stroke::new(1., ZERO));
        }
        if large {
            p.text(
                pos2(r.left() - 56., r.top()),
                Align2::CENTER_CENTER,
                "В",
                FontId::proportional(11.),
                SOFT,
            );
            p.text(
                pos2(r.left() - 56., r.center().y),
                Align2::CENTER_CENTER,
                if ch == 0 { "A" } else { "B" },
                FontId::monospace(16.),
                CHANNELS[ch],
            );
        }
        let Some(t) = self.trace else { return };
        let clip = p.with_clip_rect(r.expand(1.).intersect(p.clip_rect()));
        let span = self.scale.span_us();
        let px = |us: u64| r.left() + r.width() * ((us - self.start) as f32 / span as f32);
        let style = Stroke::new(
            if large {
                1.8
            } else {
                (r.width() / 180.).clamp(1., 3.)
            },
            CHANNELS[ch],
        );
        let mut drawn = false;
        let mut visible = false;
        let mut previous = None;
        let mut points = Vec::new();
        // Collapse subpixel transitions into vertical ranges. A short pulse is
        // still visible on a long time base, with bounded geometry per column.
        let dense = span as f32 > r.width() * 500.;
        let mut ranges = if dense {
            vec![(f32::INFINITY, f32::NEG_INFINITY); r.width().ceil() as usize + 1]
        } else {
            Vec::new()
        };
        t.segments(ch, self.start, self.start + span, |a, b, v| {
            let x1 = px(a);
            let x2 = px(b);
            let py = y(v).clamp(r.top() - 2., r.bottom() + 2.);
            drawn = true;
            visible |= (r.top()..=r.bottom()).contains(&py);
            if dense {
                let left = (x1 - r.left()).floor() as usize;
                let right = (x2 - r.left()).floor() as usize;
                for (lo, hi) in ranges.iter_mut().take(right + 1).skip(left) {
                    *lo = lo.min(py);
                    *hi = hi.max(py);
                }
            } else {
                if previous.is_some_and(|end| end != a) {
                    clip.add(Shape::line(std::mem::take(&mut points), style));
                }
                points.extend([pos2(x1, py), pos2(x2, py)]);
                previous = Some(b);
            }
        });
        if dense {
            for (index, (lo, hi)) in ranges.into_iter().enumerate() {
                if lo > hi {
                    if points.len() > 1 {
                        clip.add(Shape::line(std::mem::take(&mut points), style));
                    } else {
                        points.clear();
                    }
                    continue;
                }
                let x = r.left() + index as f32;
                points.push(pos2(x, lo));
                if hi > lo {
                    points.push(pos2(x, hi));
                }
            }
        }
        if points.len() > 1 {
            clip.add(Shape::line(points, style));
        }
        if large && drawn && !visible {
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Сигнал за пределами шкалы",
                FontId::proportional(14.),
                SOFT,
            );
        } else if !drawn && self.input.is_some_and(|i| i.ground) {
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Нет сигнала",
                FontId::proportional((r.width() / 21.).clamp(7., 15.)),
                SOFT,
            );
        }
    }
}
