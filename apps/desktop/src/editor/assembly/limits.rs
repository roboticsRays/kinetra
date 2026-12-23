//! Joint coordinates are signed, in millimetres or degrees, before the axis flip.
use super::*;

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Limits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}
impl Limits {
    pub fn empty(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }
    pub fn validate(self) -> Result<()> {
        if [self.min, self.max]
            .into_iter()
            .flatten()
            .any(|x| !x.is_finite() || x.abs() > 1e6)
        {
            return Err("Пределы должны быть в диапазоне от −1 000 000 до 1 000 000.".into());
        }
        if matches!((self.min,self.max),(Some(lo),Some(hi)) if lo>hi) {
            return Err("Минимум не может быть больше максимума.".into());
        }
        Ok(())
    }
    pub fn clamp(self, value: f64) -> f64 {
        value.clamp(
            self.min.unwrap_or(f64::NEG_INFINITY),
            self.max.unwrap_or(f64::INFINITY),
        )
    }
    pub fn at_stop(self, value: f64) -> bool {
        self.min == Some(value) || self.max == Some(value)
    }
    pub fn hint(self, value: f64, unit: &str) -> String {
        if self.min == Some(value) && self.max == Some(value) {
            return "  ·  зафиксировано".into();
        }
        if self.min == Some(value) {
            return "  ·  минимум".into();
        }
        if self.max == Some(value) {
            return "  ·  максимум".into();
        }
        let text = |v: f64| v.to_string().replace('.', ",");
        match (self.min, self.max) {
            (Some(a), Some(b)) => format!("  ·  {} … {}{unit}", text(a), text(b)),
            (Some(a), None) => format!("  ·  от {}{unit}", text(a)),
            (None, Some(b)) => format!("  ·  до {}{unit}", text(b)),
            _ => String::new(),
        }
    }
}

impl Mate {
    pub(in crate::editor) fn has_limits(&self) -> bool {
        self.ranges().iter().any(|l| !l.empty())
    }
    pub(super) fn check_limits(&mut self) -> Result<()> {
        if let Some(v)=self.info.slot && (!self.is_cylindrical()
            || !v.iter().all(|x|x.is_finite()) || (length(v)-1.).abs()>1e-6
            || self.info.mount.as_ref().is_none_or(|m|dot(m.normal,v).abs()>1e-6)){
            return Err("Направление паза должно быть перпендикулярно оси пальца".into());
        }
        if self.is_planar() {
            return self.check_plane();
        }
        if self.info.plane.is_some() {
            return Err("Два независимых хода допустимы только для плоской пары.".into());
        }
        if self.is_spherical() {
            return self.check_ball();
        }
        if self.info.ball.is_some() {
            return Err("Три угла допустимы только для сферической пары.".into());
        }
        if self.is_screw() {
            if self.info.mount.is_none() || !self.value.is_finite() {
                return Err("Для винтовой пары нужна ось соединения по месту и заданный ход.".into());
            }
            let lead = self.info.screw.ok_or("Не задан шаг резьбы.")?;
            let turn = self.info.rotation.as_mut().ok_or("Не задан угол винтовой пары.")?;
            let ranges = lead.effective([self.info.limits, turn.limits])?;
            [self.value, turn.angle] = lead.position(self.value, ranges[0])?;
            return Ok(());
        }
        if self.info.screw.is_some() {
            return Err("Шаг резьбы допустим только для винтовой пары.".into());
        }
        if self.is_cylindrical() {
            if self.info.mount.is_none() || !self.value.is_finite() {
                return Err("Для цилиндрической пары нужна ось соединения по месту".into());
            }
            let turn = self
                .info
                .rotation
                .as_mut()
                .ok_or("Не задан угол цилиндрической пары")?;
            if !turn.angle.is_finite() {
                return Err("Проверьте угол цилиндрической пары".into());
            }
            turn.limits.validate()?;
            turn.angle = turn.limits.clamp(turn.angle);
        } else if self.info.rotation.is_some() {
            return Err("Вторая координата допустима для цилиндрической или винтовой пары".into());
        }
        if !self.info.limits.empty() {
            if !self.kind.is_pair() || !self.value.is_finite() {
                return Err("Проверьте тип пары и значение привода".into());
            }
            self.info.limits.validate()?;
            self.value = self.info.limits.clamp(self.value);
        }
        Ok(())
    }
}

pub(super) fn number(s: &str) -> Option<f64> {
    s.trim()
        .replace('−', "-")
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// Empty fields mean independent, unbounded ends. Keep unfinished text local
/// to the dialog so typing a minus sign never changes the model.
#[derive(Default)]
pub(super) struct LimitFields(pub(super) [String; 2]);
impl From<Limits> for LimitFields {
    fn from(limits: Limits) -> Self {
        Self([limits.min, limits.max].map(|v| {
            v.map(|x| x.to_string().replace('.', ","))
                .unwrap_or_default()
        }))
    }
}
impl LimitFields {
    pub fn parse(&self) -> Result<Limits> {
        let field = |i: usize| -> Result<Option<f64>> {
            let text = self.0[i].trim();
            if text.is_empty() {
                return Ok(None);
            }
            Ok(Some(
                number(text).ok_or("Введите число или оставьте поле пустым.")?,
            ))
        };
        let limits = Limits {
            min: field(0)?,
            max: field(1)?,
        };
        limits.validate()?;
        Ok(limits)
    }
}
