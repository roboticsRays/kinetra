//! Ideal zero-resistance probes. Joining their terminals preserves the normal
//! logic, PWM, breadboard and protection paths. Retain the graph before the
//! joins so the signed current can be recovered without a fictitious shunt.
use super::*;

pub(super) struct Probes {
    wiring: Nets,
    links: Vec<usize>,
}
impl Probes {
    pub fn connect(scene: &Scene, nets: &mut Nets) -> Option<Self> {
        let links: Vec<_> = scene
            .parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                (p.kind == Ammeter
                    && scene.connected(Pin(i + 1, 0))
                    && scene.connected(Pin(i + 1, 1)))
                .then_some(i + 1)
            })
            .collect();
        if links.is_empty() {
            return None;
        }
        let wiring = nets.clone();
        for &id in &links {
            nets.join(Pin(id, 0), Pin(id, 1));
        }
        Some(Self { wiring, links })
    }
    pub fn on_node(&self, nets: &Nets, node: usize) -> bool {
        self.links.iter().any(|&id| nets.root(Pin(id, 0)) == node)
    }
    pub fn measure(&self, drivers: &[Pin], flows: &[(Pin, f64)], out: &mut Signals) {
        for &id in &self.links {
            // Cut this probe only. All other ammeters remain conducting.
            let mut cut = self.wiring.clone();
            for &other in &self.links {
                if other != id {
                    cut.join(Pin(other, 0), Pin(other, 1));
                }
            }
            let plus = cut.root(Pin(id, 0));
            let minus = cut.root(Pin(id, 1));
            if plus == minus {
                continue;
            } // bypassed by another ideal conductor
            let driven = |node| drivers.iter().any(|&pin| cut.root(pin) == node);
            // Currents at passive terminals are positive INTO the component.
            // Sum on the side without an ideal voltage source (unknown current).
            let (node, sign) = match (driven(plus), driven(minus)) {
                (true, true) => continue,
                (_, false) => (minus, 1.),
                (false, true) => (plus, -1.),
            };
            let current: f64 = flows
                .iter()
                .filter(|(p, _)| cut.root(*p) == node)
                .map(|(_, i)| *i)
                .sum();
            out.meter[id - 1] = Some(sign * current);
        }
    }
}
