//! Logical step/direction model. The same driver nets are used on a
//! StepStick wired by hand and in a socket of the CNC Shield.
use super::*;

pub(super) fn connect(scene: &Scene, mut join: impl FnMut(Pin, Pin)) {
    for (i, p) in scene.parts.iter().enumerate() {
        let pin = |k| Pin(i + 1, k);
        match p.kind {
            CncShield => {
                if scene.shield_on_uno(p) {
                    join(pin(2), Pin(0, VCC));
                    join(pin(3), Pin(0, GND));
                    for (n, &k) in cnc::CONTROL.iter().enumerate() {
                        join(pin(4 + n as u8), Pin(0, k));
                    }
                    for k in 29..=37 {
                        join(pin(k), Pin(0, k - 20));
                    }
                }
            }
            A4988 => {
                if let Some((b, a)) = scene.driver_socket(p) {
                    let shield = |k| Pin(b + 1, k);
                    let ctrl = cnc::control_axis(a, scene.parts[b].value);
                    for (k, h) in [
                        (0, 4),
                        (6, 5 + ctrl * 2),
                        (7, 6 + ctrl * 2),
                        (8, 0),
                        (9, 1),
                        (14, 2),
                        (15, 3),
                    ] {
                        join(pin(k), shield(h));
                    }
                    join(pin(4), pin(5));
                    for n in 0..4 {
                        join(pin(10 + n), shield(13 + a * 4 + n));
                    }
                }
            }
            _ => {}
        }
    }
}

// Both phases must be intact. Swapping the two windings or reversing just
// one pair changes the direction. Reject duplicate/shorted outputs.
fn winding(driver: [usize; 4], motor: [usize; 4]) -> Option<i8> {
    if driver
        .iter()
        .enumerate()
        .any(|(i, d)| driver[..i].contains(d))
    {
        return None;
    }
    let pair = |a: &[usize], b: &[usize]| {
        if a == b {
            Some(1)
        } else if a[0] == b[1] && a[1] == b[0] {
            Some(-1)
        } else {
            None
        }
    };
    for (a, b, sign) in [(0, 2, 1), (2, 0, -1)] {
        if let (Some(x), Some(y)) = (
            pair(&driver[0..2], &motor[a..a + 2]),
            pair(&driver[2..4], &motor[b..b + 2]),
        ) {
            return Some(sign * x * y);
        }
    }
    None
}

pub(super) fn resolve(
    scene: &Scene,
    nets: &Nets,
    solution: &mut passive::Solution,
    out: &mut Signals,
) {
    let coils = |i: usize, base: u8| std::array::from_fn(|k| nets.root(Pin(i + 1, base + k as u8)));
    for (i, p) in scene.parts.iter().enumerate() {
        if p.kind == Nema17 {
            out.unpowered[i] = true;
        }
    }
    for (i, p) in scene.parts.iter().enumerate() {
        if !matches!(p.kind, A4988 | CncShield) {
            continue;
        }
        let pin = |k| Pin(i + 1, k);
        let node = |k| nets.root(pin(k));
        let volts = |k| solution.volts(nets, pin(k));
        let (vmot, ground, vdd) = if p.kind == A4988 {
            (8, 9, 14)
        } else {
            (0, 1, 2)
        };
        let supply = scene.parts.iter().enumerate().any(|(s, ps)| {
            ps.kind == Supply
                && nets.root(Pin(s + 1, 0)) == node(vmot)
                && nets.root(Pin(s + 1, 1)) == node(ground)
        });
        let powered = scene.has_board
            && node(ground) == nets.root(Pin(0, GND))
            && supply
            && volts(vmot).is_some_and(|v| (7.997..=35.003).contains(&v))
            && volts(vdd).is_some_and(|v| (2.997..=5.503).contains(&v));
        out.unpowered[i] = !powered;
        if p.kind == CncShield {
            continue;
        }
        let high = |k, default| volts(k).map_or(default, |v| v > 2.5);
        let awake = high(5, true) && high(4, node(4) == node(5));
        let bits = [0, 1, 2, 3, 7][p.value as usize];
        let mode = (1..=3).fold(0, |mask, k| {
            let bit = 1 << (k - 1);
            if high(k, bits & bit != 0) {
                mask | bit
            } else {
                mask
            }
        });
        let micro = match mode {
            0 => 1,
            1 => 2,
            2 => 4,
            3 => 8,
            7 => 16,
            _ => 0,
        };
        let enabled = powered && awake && !high(0, false) && micro > 0 && volts(7).is_some();
        let outputs = coils(i, 10);
        let mut drive = cnc::Drive {
            driver: i,
            motor: None,
            enabled,
            step: high(6, false),
            micro,
            direction: if high(7, false) { 1 } else { -1 },
        };
        for (m, motor) in scene.parts.iter().enumerate() {
            if motor.kind != Nema17 {
                continue;
            }
            if let Some(sign) = winding(outputs, coils(m, 0)) {
                out.unpowered[m] = !powered;
                drive.motor = Some(m);
                drive.direction *= sign;
                if enabled {
                    // Approximate constant 4 W holding load, not a phase-current solver.
                    solution.branch(pin(8), pin(9), 4. / volts(8).unwrap());
                }
                break;
            }
        }
        out.steppers.push(drive);
    }
}
