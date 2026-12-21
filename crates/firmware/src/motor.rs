//! Approximate unloaded DC gearbox, stepped by the virtual millisecond clock.
//! Separate from legacy 3-pin wheel controllers: either terminal may be driven.
#[derive(Clone, Copy, Default, Debug)]
pub struct Motor {
    /// Output shaft in radians, positive clockwise when looking at the flat.
    pub angle: f32,
    pub rpm: f32,
    /// Signed average terminal voltage. None means at least one lead floats.
    pub voltage: Option<f32>,
}

impl Motor {
    pub const RATIO: u32 = 48;
    pub const RPM_AT_5V: f32 = 200.;

    pub(crate) fn step(&mut self, terminals: Option<(u16, u16)>, part: &crate::Part) {
        self.voltage = terminals.map(|(a, b)| (a as f32 - b as f32) * 5. / 1023.);
        let target = self.voltage.unwrap_or(0.) * part.rating() as f32 * 1000. / part.mv() as f32;
        // First-order, no-load response. High impedance allows coasting,
        // driving both terminals to one potential brakes the motor faster.
        let tau_ms = match terminals {
            None => 180.,
            Some((a, b)) if a == b => 35.,
            Some(_) => 85.,
        };
        self.rpm += (target - self.rpm) / tau_ms;
        if target == 0. && self.rpm.abs() < 0.5 {
            self.rpm = 0.;
        }
        let turn = std::f32::consts::TAU;
        self.angle = (self.angle + self.rpm * turn / 60_000.).rem_euclid(turn);
    }
}
