//! A plane is fixed to the support. U, V = N × U and the normal N form
//! a right-handed frame. Only U and N need to be persisted.
use super::*;
use placed::Rotation;

pub(super) const NAMES: [&str; 3] = ["U", "V", "N"];
pub(super) const LABELS: [&str; 3] = ["Ход U", "Ход V", "Угол поворота"];

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct PlaneMotion {
    pub u: V,
    // U travel and its stops live in Mate.value and JointInfo.limits.
    pub v: f64,
    #[serde(default, skip_serializing_if = "Limits::empty")]
    pub v_limits: Limits,
    pub turn: Rotation,
}

pub(super) fn axes(n: V) -> [V; 3] {
    let seed = if n[0].abs() > 0.999 {
        BASIS[1]
    } else {
        BASIS[0]
    };
    let v = unit(cross(n, seed));
    [unit(cross(v, n)), v, n]
}

impl PlaneMotion {
    pub fn new(parent: Pose, normal: V) -> Self {
        let u = axes(parent.dir(normal))[0];
        Self {
            u: parent.r.map(|a| dot(a, u)),
            v: 0.,
            v_limits: Limits::default(),
            turn: Rotation {
                angle: 0.,
                limits: Limits::default(),
            },
        }
    }

    pub fn with_plan(mut self, plan: Plan) -> Self {
        self.v = plan.values[1];
        self.v_limits = plan.limits[1];
        self.turn = Rotation {
            angle: plan.values[2],
            limits: plan.limits[2],
        };
        self
    }

    pub fn offset(self, normal: V, travel: f64) -> V {
        add(mul(self.u, travel), mul(cross(normal, self.u), self.v))
    }
}

impl Mate {
    pub(super) fn check_plane(&mut self) -> Result<()> {
        if self.info.ball.is_some()
            || self.info.rotation.is_some()
            || self.info.screw.is_some()
            || self.flip
            || self.info.follower
            || self.supports.is_some()
        {
            return Err("Проверьте параметры плоской пары.".into());
        }
        let mount = self
            .info
            .mount
            .as_ref()
            .ok_or("Не задана плоскость движения.")?;
        let p = self
            .info
            .plane
            .as_mut()
            .ok_or("Не заданы оси плоской пары.")?;
        if mount
            .point
            .iter()
            .chain(&mount.normal)
            .chain(&p.u)
            .any(|x| !x.is_finite())
            || (length(mount.normal) - 1.).abs() > 1e-6
            || (length(p.u) - 1.).abs() > 1e-6
            || dot(mount.normal, p.u).abs() > 1e-6
        {
            return Err("Ось U должна лежать в плоскости движения.".into());
        }
        for (name, (value, range)) in LABELS.into_iter().zip([
            (&mut self.value, self.info.limits),
            (&mut p.v, p.v_limits),
            (&mut p.turn.angle, p.turn.limits),
        ]) {
            range.validate().map_err(|e| format!("{name} · {e}"))?;
            if !value.is_finite() || value.abs() > 1e6 {
                return Err(format!("{name} вне допустимого диапазона.").into());
            }
            *value = range.clamp(*value);
        }
        Ok(())
    }
}

/// Reference planes supply the orientation through the chosen point.
/// The resulting frame subsequently moves with the support.
#[derive(Default)]
pub(super) struct Selection {
    direction: Option<(String, V)>,
    reverse: bool,
}

impl Selection {
    pub fn by_face(&self) -> bool {
        self.direction.is_none()
    }

    pub fn normal(&self, original: V) -> V {
        let n = self.direction.as_ref().map_or(original, |p| p.1);
        if self.reverse { mul(n, -1.) } else { n }
    }

    pub fn show(&mut self, ui: &mut Ui, doc: &Document, editing: bool) {
        ui.horizontal(|ui| {
            ui.add_sized([105., 25.], eframe::egui::Label::new("Плоскость"));
            let first = if editing {
                "Исходная"
            } else {
                "По грани"
            };
            ComboBox::from_id_salt("plane_orientation")
                .width(135.)
                .selected_text(self.direction.as_ref().map_or(first, |p| p.0.as_str()))
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.direction, None, first);
                    for (label, normal) in [
                        ("XY", BASIS[2]),
                        ("XZ", mul(BASIS[1], -1.)),
                        ("YZ", BASIS[0]),
                    ]
                    .into_iter()
                    .chain(doc.datum_planes().map(|(name, f)| (name, f[2])))
                    {
                        ui.selectable_value(
                            &mut self.direction,
                            Some((label.into(), normal)),
                            label,
                        );
                    }
                });
            ui.checkbox(&mut self.reverse, "Обратить N")
                .on_hover_text("Обратить нормаль, ось V и положительное направление поворота");
        });
    }
}
