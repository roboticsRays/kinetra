//! A ball joint fixes one point. Its three reference axes are the assembly
//! XYZ directions at placement, stored in the support's local frame.
use super::*;
use placed::Rotation;

pub(super) const NAMES: [&str; 3] = ["X", "Y", "Z"];

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Ball {
    pub axes: [V; 3],
    // X is the primary drive coordinate (Mate.value and JointInfo.limits).
    pub y: Rotation,
    pub z: Rotation,
}

impl Ball {
    pub fn new(parent: Pose) -> Self {
        let turn = Rotation {
            angle: 0.,
            limits: Limits::default(),
        };
        Self {
            axes: BASIS.map(|a| parent.r.map(|u| dot(u, a))),
            y: turn,
            z: turn,
        }
    }

    pub fn with_plan(mut self, plan: Plan) -> Self {
        self.y = Rotation {
            angle: plan.values[1],
            limits: plan.limits[1],
        };
        self.z = Rotation {
            angle: plan.values[2],
            limits: plan.limits[2],
        };
        self
    }

    pub fn apply(self, m: &Mate, center: V) -> Pose {
        // Always start at the stored pose, not the result of the last drag.
        let mut pose = m.relative;
        for (axis, degrees) in self.axes.into_iter().zip(m.coordinates()) {
            pose.rotate(axis, degrees.to_radians(), center);
        }
        pose
    }
}
impl Mate {
    pub(super) fn check_ball(&mut self) -> Result<()> {
        if self.info.mount.is_none()
            || self.info.rotation.is_some()
            || self.info.screw.is_some()
            || self.flip
        {
            return Err("Проверьте центр и тип сферической пары.".into());
        }
        let ball = self
            .info
            .ball
            .as_mut()
            .ok_or("Не заданы оси сферической пары.")?;
        let [x, y, z] = ball.axes;
        if ball
            .axes
            .iter()
            .any(|a| !length(*a).is_finite() || (length(*a) - 1.).abs() > 1e-6)
            || dot(x, y).abs() > 1e-6
            || length(sub(cross(x, y), z)) > 1e-6
        {
            return Err("Оси сферической пары должны быть взаимно перпендикулярны.".into());
        }
        for (j, (value, range)) in [
            (&mut self.value, self.info.limits),
            (&mut ball.y.angle, ball.y.limits),
            (&mut ball.z.angle, ball.z.limits),
        ]
        .into_iter()
        .enumerate()
        {
            range
                .validate()
                .map_err(|e| format!("Ось {} · {e}", NAMES[j]))?;
            if !value.is_finite() || value.abs() > 1e6 {
                return Err(format!("Проверьте угол вокруг оси {}.", NAMES[j]).into());
            }
            *value = range.clamp(*value);
        }
        Ok(())
    }
}
