//! Nodal model for linear parts. Voltages use ADC counts and time steps are 1 ms.
use super::*;

pub(super) const COUNTS: f64 = 1023. / 5.;
pub(super) struct Solution {
    // Preserve fractional ADC counts until after the meter and branch calculations.
    pub levels: [Option<f64>; N],
    pub flows: Vec<(Pin, f64)>,
}
impl Solution {
    pub fn branch(&mut self, a: Pin, b: Pin, amps: f64) {
        self.flows.extend([(a, amps), (b, -amps)]);
    }
    pub fn volts(&self, nets: &Nets, pin: Pin) -> Option<f64> {
        Some(self.levels[nets.root(pin)]? / COUNTS)
    }
}
struct Branch {
    ends: [Pin; 2],
    conductance: f64,
    history: f64,
}

pub(super) fn solve(
    scene: &Scene,
    nets: &Nets,
    driven: &[Option<u16>; N],
    pullup: &[Pin],
    charge: &mut [f64; MAX_PARTS],
    step: bool,
    out: &mut Signals,
) -> Solution {
    let mut branches = Vec::new();
    for (i, p) in scene.parts.iter().enumerate() {
        let node = |k| Pin(i + 1, k);
        let ends = [node(0), node(1)];
        match p.kind {
            Resistor if p.value > 0 => branches.push(Branch {
                ends,
                conductance: 1. / p.value as f64,
                history: 0.,
            }),
            Pot => {
                for (k, position) in [(1, 1023 - p.value), (2, p.value)] {
                    let ohms = 10_000. * position as f64 / 1023.;
                    branches.push(Branch {
                        ends: [node(0), node(k)],
                        conductance: 1. / ohms.max(0.01),
                        history: 0.,
                    });
                }
            }
            Ceramic | Electrolytic => {
                // Backward Euler companion, with a near-ideal hold during reads within a tick.
                let conductance = if step { p.value as f64 * 1e-9 } else { 1e5 };
                branches.push(Branch {
                    ends,
                    conductance,
                    history: charge[i],
                });
            }
            _ => {}
        }
    }
    // Treat each internal pull-up as a separate branch, including its current.
    for &pin in pullup {
        branches.push(Branch {
            ends: [pin, Pin(0, VCC)],
            conductance: 1. / 20_000.,
            history: 0.,
        });
    }
    // Use the simulator's rated, no-load motor current as a linear load. This
    // also lets a series resistor and motor share a single, consistent current.
    for (i, p) in scene.parts.iter().enumerate().filter(|(_, p)| p.kind.dc()) {
        let ends = [Pin(i + 1, 0), Pin(i + 1, 1)];
        if out.unpowered[i] || ends.iter().any(|&pin| !scene.connected(pin)) {
            continue;
        }
        let rated = if p.kind == N20 { 0.15 } else { 0.20 };
        branches.push(Branch {
            ends,
            conductance: rated * 1000. / p.mv() as f64,
            history: 0.,
        });
    }
    let mut fixed = driven.map(|x| x.map(f64::from));
    // Keep the source setting exact, even below one ADC count.
    for (i, p) in scene.parts.iter().enumerate() {
        let n = nets.root(Pin(i + 1, 0));
        if p.kind == Supply && fixed[n].is_some() {
            fixed[n] = Some(p.mv() as f64 * COUNTS / 1000.);
        }
    }
    if scene.has_board {
        fixed[nets.root(Pin(0, uno::V3))] = Some(3.3 * COUNTS);
    }
    let mut nodes = Vec::new();
    let mut index = [usize::MAX; N];
    let mut include = |n: usize| {
        if driven[n].is_none() && index[n] == usize::MAX {
            index[n] = nodes.len();
            nodes.push(n);
        }
    };
    for edge in &branches {
        for n in edge.ends {
            include(nets.root(n));
        }
    }
    let n = nodes.len();
    // Invert the small conductance matrix alongside the voltage RHS. The diagonal
    // of the inverse estimates the source resistance seen by each indicator.
    let mut rows = vec![vec![0.; 2 * n + 1]; n];
    for (j, row) in rows.iter_mut().enumerate() {
        row[n + j] = 1.;
    }
    for b in &branches {
        for k in 0..2 {
            let from = nets.root(b.ends[k]);
            let to = nets.root(b.ends[1 - k]);
            if from == to || driven[from].is_some() {
                continue;
            }
            let i = index[from];
            let g = b.conductance;
            rows[i][i] += g;
            rows[i][2 * n] += g * if k == 0 { b.history } else { -b.history };
            if let Some(v) = fixed[to] {
                rows[i][2 * n] += g * v;
            } else {
                rows[i][index[to]] -= g;
            }
        }
    }
    for i in 0..n {
        let pivot = rows[i][i];
        if pivot.abs() < 1e-11 {
            continue;
        }
        for x in &mut rows[i] {
            *x /= pivot;
        }
        for j in 0..n {
            if j == i {
                continue;
            }
            let f = rows[j][i];
            if f == 0. {
                continue;
            }
            for k in i..=2 * n {
                rows[j][k] -= f * rows[i][k];
            }
        }
    }
    let level = |node: usize| -> Option<f64> {
        if let Some(v) = fixed[node] {
            return Some(v);
        }
        let r = rows.get(index[node])?;
        // Singular, floating networks have no absolute voltage.
        if r[..n]
            .iter()
            .enumerate()
            .any(|(j, &v)| (v - if j == index[node] { 1. } else { 0. }).abs() > 1e-6)
        {
            return None;
        }
        Some(r[2 * n])
    };
    let mut result = Solution {
        levels: fixed,
        flows: Vec::new(),
    };
    for &node in &nodes {
        result.levels[node] = level(node);
    }
    // A red indicator has a nominal 2 V forward drop. The inverse already
    // computed above gives the change at every node per amp of LED current.
    // Keep the original open-circuit brightness / PWM model for rendering.
    let z = |a: usize, b: usize| {
        if index[a] == usize::MAX || index[b] == usize::MAX {
            0.
        } else {
            rows[index[a]][n + index[b]]
        }
    };
    for (i, p) in scene.parts.iter().enumerate() {
        if p.kind != Led {
            continue;
        }
        let (anode, cathode) = (Pin(i + 1, 0), Pin(i + 1, 1));
        let (a, b) = (nets.root(anode), nets.root(cathode));
        let (Some(va), Some(vb)) = (level(a), level(b)) else {
            continue;
        };
        let r = (z(a, a) + z(b, b) - z(a, b) - z(b, a)).max(0.);
        let brightness = (va - vb).max(0.) * 255. / 1023.;
        out.led[i] = (brightness * 330. / r.max(330.)).round() as u8;
        let direct = driven[a].is_some() && driven[b].is_some();
        out.missing_resistor |= out.led[i] > 0 && direct;
        let forward = (result.levels[a].unwrap() - result.levels[b].unwrap()) / COUNTS;
        if forward <= 2. {
            continue;
        }
        let amps = if direct {
            0.01
        } else {
            (forward - 2.) / r.max(0.01)
        };
        result.branch(anode, cathode, amps);
        for &node in &nodes {
            if let Some(v) = &mut result.levels[node] {
                *v -= amps * COUNTS * (z(node, a) - z(node, b));
            }
        }
    }
    for b in branches {
        let [a, b_pin] = b.ends;
        let (Some(va), Some(vb)) = (result.levels[nets.root(a)], result.levels[nets.root(b_pin)])
        else {
            continue;
        };
        let cap = a.0 != 0 && matches!(scene.parts[a.0 - 1].kind, Ceramic | Electrolytic);
        if cap && step {
            charge[a.0 - 1] = va - vb;
        }
        // During non-stepping reads a directly driven capacitor is held, not integrated.
        if cap && !step && driven[nets.root(a)].is_some() && driven[nets.root(b_pin)].is_some() {
            continue;
        }
        result.branch(a, b_pin, (va - vb - b.history) * b.conductance / COUNTS);
    }
    result
}
