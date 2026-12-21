//! Two high-impedance channels. Each 1 ms bin retains the actual DC level or
//! the pulse parameters for that tick, so zooming never aliases PWM into DC.
use crate::{Board, Mode};
use std::collections::VecDeque;

pub const TIME_US: [u32; 13] = [
    100, 200, 500, 1000, 2000, 5000, 10_000, 20_000, 50_000, 100_000, 200_000, 500_000, 1_000_000,
];
pub const VOLTS: [f32; 8] = [0.05, 0.1, 0.2, 0.5, 1., 2., 5., 10.];
pub const COLUMNS: u32 = 10;
pub const ROWS: u32 = 8;
// Retain an extra period for synchronizing the sweep.
const HISTORY_MS: usize = TIME_US[TIME_US.len() - 1] as usize * COLUMNS as usize / 1000 + 20;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Scale {
    pub time: usize,
    pub voltage: usize,
}
impl Default for Scale {
    fn default() -> Self {
        Self {
            time: 9,
            voltage: 4,
        }
    }
}
impl Scale {
    pub const COUNT: u64 = (TIME_US.len() * VOLTS.len()) as u64;
    // Use the ordinary component value slot for the pair of preset indices.
    pub fn from_value(value: u64) -> Self {
        if value >= Self::COUNT {
            return Self::default();
        }
        Self {
            time: value as usize / VOLTS.len(),
            voltage: value as usize % VOLTS.len(),
        }
    }
    pub fn value(self) -> u64 {
        (self.time * VOLTS.len() + self.voltage) as u64
    }
    pub fn span_us(self) -> u64 {
        u64::from(TIME_US[self.time] * COLUMNS)
    }
    pub fn volts(self) -> f32 {
        VOLTS[self.voltage]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Wave {
    #[default]
    Open,
    Level(f32),
    Pulse {
        period_us: u16,
        high_us: u16,
    },
}
impl Wave {
    pub(crate) fn pin(board: &Board, pin: u8, volts: Option<f64>) -> Self {
        let k = pin as usize;
        if board.modes.get(k) == Some(&Mode::Output) {
            if let Some(angle) = board.servo[k] {
                return Self::Pulse {
                    period_us: 20_000,
                    high_us: crate::servo::pulse_us(angle),
                };
            }
            let duty = board.pwm[k];
            if (1..255).contains(&duty) {
                // Approximate the classic Uno/Nano PWM timers at 16 MHz, prescaler 64.
                let period = if matches!(pin, 5 | 6) { 1024 } else { 2040 };
                return Self::Pulse {
                    period_us: period,
                    high_us: ((u32::from(period) * u32::from(duty) + 127) / 255) as u16,
                };
            }
        }
        Self::dc(volts)
    }
    pub(crate) fn dc(volts: Option<f64>) -> Self {
        volts.map_or(Wave::Open, |v| Self::Level(v as f32))
    }
    fn at(self, t: u64) -> Option<f32> {
        match self {
            Self::Open => None,
            Self::Level(v) => Some(v),
            Self::Pulse { period_us, high_us } => {
                Some(if t % u64::from(period_us) < u64::from(high_us) {
                    5.
                } else {
                    0.
                })
            }
        }
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Input {
    pub controller: crate::Controller,
    pub part: usize,
    pub ground: bool,
    pub pins: [Option<u8>; 2],
    pub waves: [Wave; 2],
}

pub struct Trace {
    pub part: usize,
    end_ms: u64,
    history: VecDeque<[Wave; 2]>,
}
impl Trace {
    pub(crate) fn new(part: usize) -> Self {
        Self {
            part,
            end_ms: 0,
            history: VecDeque::new(),
        }
    }
    pub(crate) fn capture(&mut self, ms: u64, input: &Input) {
        if self.history.len() >= HISTORY_MS {
            self.history.pop_front();
        }
        self.end_ms = ms + 1;
        self.history.push_back(input.waves);
    }
    pub fn end_us(&self) -> u64 {
        self.end_ms * 1000
    }
    pub fn start_us(&self) -> u64 {
        self.end_us() - self.history.len() as u64 * 1000
    }
    fn wave(&self, ch: usize, us: u64) -> Option<Wave> {
        let bin = us.checked_sub(self.start_us())? / 1000;
        self.history.get(bin as usize)?.get(ch).copied()
    }
    pub fn at(&self, ch: usize, us: u64) -> Option<f32> {
        self.wave(ch, us)?.at(us)
    }
    pub fn has_signal(&self, ch: usize, from: u64, to: u64) -> bool {
        let start = from.saturating_sub(self.start_us()) / 1000;
        let end = to.saturating_sub(self.start_us()).div_ceil(1000);
        let len = self.history.len() as u64;
        start < end
            && self
                .history
                .range(start.min(len) as usize..end.min(len) as usize)
                .any(|sample| sample.get(ch).is_some_and(|v| *v != Wave::Open))
    }
    pub fn sweep_start(&self, scale: Scale, sync: bool) -> u64 {
        let start = self.end_us().saturating_sub(scale.span_us());
        if sync && let Some(last) = self.history.back() {
            for wave in last {
                if let Wave::Pulse { period_us, .. } = wave {
                    let period = u64::from(*period_us);
                    if scale.span_us() >= period {
                        return (start - start % period).max(self.start_us());
                    }
                }
            }
        }
        start
    }

    /// Horizontal segments [start, end) at a known level. Gaps are floating inputs.
    pub fn segments(&self, ch: usize, start: u64, end: u64, mut visit: impl FnMut(u64, u64, f32)) {
        let mut t = start.max(self.start_us());
        let end = end.min(self.end_us());
        let mut pending = None;
        while t < end {
            let Some(wave) = self.wave(ch, t) else { break };
            let mut next = ((t / 1000 + 1) * 1000).min(end);
            if let Wave::Pulse { period_us, high_us } = wave {
                let phase = t % u64::from(period_us);
                let edge = if phase < u64::from(high_us) {
                    high_us
                } else {
                    period_us
                };
                next = next.min(t + u64::from(edge) - phase);
            }
            let v = wave.at(t);
            if let Some((from, old)) = pending
                && v != Some(old)
            {
                visit(from, t, old);
                pending = None;
            }
            if pending.is_none()
                && let Some(v) = v
            {
                pending = Some((t, v));
            }
            t = next;
        }
        if let Some((from, v)) = pending {
            visit(from, t, v);
        }
    }
}
