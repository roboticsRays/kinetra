//! The source limit and ammeter use the same terminal currents.
use super::*;

pub(super) fn loads(
    scene: &Scene,
    nets: &Nets,
    solution: &mut passive::Solution,
    out: &mut Signals,
) {
    for (i, part) in scene.parts.iter().enumerate() {
        let pin = |k| Pin(i + 1, k);
        if part.kind == Voltmeter {
            out.meter[i] = solution
                .volts(nets, pin(0))
                .zip(solution.volts(nets, pin(1)))
                .map(|(a, b)| a - b);
            continue;
        }
        if out.unpowered[i] {
            continue;
        }
        let (positive, amps) = match part.kind {
            Sg90 => (1, 0.12),
            Mg996 => (1, 0.35),
            Ws2812b => (0, part.value as f64 * 0.02),
            _ => continue,
        };
        solution.branch(pin(positive), pin(2), amps);
    }
    // Ideal H bridge. Reflect the power delivered by the outputs back to VS.
    let mut draw = [0.; N];
    for &(pin, amps) in &solution.flows {
        draw[nets.root(pin)] += amps;
    }
    for (i, part) in scene.parts.iter().enumerate() {
        if part.kind != L298N || out.unpowered[i] {
            continue;
        }
        let pin = |k| Pin(i + 1, k);
        let volts = |k| solution.volts(nets, pin(k)).unwrap_or(0.);
        let watts: f64 = (9..=12).map(|k| volts(k) * draw[nets.root(pin(k))]).sum();
        if volts(0) > 0. {
            let amps = watts.max(0.) / volts(0);
            solution.branch(pin(0), pin(1), amps);
            draw[nets.root(pin(0))] += amps;
        }
    }
    for (i, p) in scene.parts.iter().enumerate() {
        if p.kind == Supply {
            let amps = draw[nets.root(Pin(i + 1, 0))].max(0.);
            out.load_w[i] = (amps * p.mv() as f64 / 1000.) as f32;
            out.overload[i] = out.load_w[i] > p.rating() as f32 / 1000. + 0.0001;
        }
    }
}
