//! A screw joint has one degree of freedom. Travel is the stored drive
//! coordinate. Never infer the angle from a pose, which loses whole turns.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub(super) struct Lead {
    pub pitch: f64,
    pub left: bool,
}
impl Default for Lead {
    fn default() -> Self {
        Self {
            pitch: 2.,
            left: false,
        }
    }
}
impl Lead {
    pub fn hand(self) -> &'static str {
        if self.left {
            "Левая"
        } else {
            "Правая"
        }
    }
    pub fn per_turn(self) -> f64 {
        if self.left { -self.pitch } else { self.pitch }
    }
    pub fn travel(self, angle: f64) -> f64 {
        angle * self.per_turn() / 360.
    }
    pub fn angle(self, travel: f64) -> f64 {
        travel * 360. / self.per_turn()
    }
    pub fn validate(self) -> Result<()> {
        if !self.pitch.is_finite()
            || !(0. < self.pitch && self.pitch <= 1e6)
            || !self.angle(1e6).is_finite()
        {
            return Err("Задайте положительный шаг резьбы до 1 000 000 мм/об.".into());
        }
        Ok(())
    }
    // Project the angular stops onto the axis first. Preserve the authored
    // limits separately so changing the pitch doesn't rewrite the stops.
    pub fn effective(self, [stroke, turn]: [Limits; 2]) -> Result<[Limits; 2]> {
        self.validate()?;
        stroke.validate()?;
        turn.validate()?;
        let (lo, hi) = if self.left {
            (turn.max, turn.min)
        } else {
            (turn.min, turn.max)
        };
        let mut min = stroke
            .min
            .into_iter()
            .chain(lo.map(|x| self.travel(x)))
            .reduce(f64::max);
        let max = stroke
            .max
            .into_iter()
            .chain(hi.map(|x| self.travel(x)))
            .reduce(f64::min);
        if let (Some(a), Some(b)) = (min, max) {
            if a > b + 8. * f64::EPSILON * a.abs().max(b.abs()) {
                return Err("Ограничения хода и угла несовместимы при этом шаге резьбы.".into());
            }
            min = Some(a.min(b));
        }
        let (a, b) = if self.left { (max, min) } else { (min, max) };
        Ok([
            Limits { min, max },
            Limits {
                min: a.map(|x| self.angle(x)),
                max: b.map(|x| self.angle(x)),
            },
        ])
    }
    pub fn position(self, travel: f64, range: Limits) -> Result<[f64; 2]> {
        let travel = range.clamp(travel);
        let angle = self.angle(travel);
        if ![angle, travel]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 1e6)
        {
            return Err("Ход или угол винтовой пары вне допустимого диапазона.".into());
        }
        Ok([travel, angle])
    }
}
