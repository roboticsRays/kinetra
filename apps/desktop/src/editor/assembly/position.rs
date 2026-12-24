//! A capture accepts the current assembly pose. Until the next capture, keep
//! only the old independent coordinates, never a copy of the model or meshes.
use super::*;
use std::collections::BTreeMap;

pub(super) type Saved = Rc<BTreeMap<u64, Position>>;
pub(super) fn empty(saved: &Saved) -> bool {
    saved.is_empty()
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) enum Position {
    Free(Pose),
    Joint(JointState),
    Several(Vec<JointState>),
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct JointState {
    target: u64,
    kind: Joint,
    values: V,
    spin: Option<f64>,
}

impl Position {
    fn joints(&self) -> &[JointState] {
        match self {
            Self::Free(_) => &[],
            Self::Joint(one) => std::slice::from_ref(one),
            Self::Several(many) => many,
        }
    }

    fn compatible(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Free(_), Self::Free(_)) => true,
            (Self::Free(_), _) | (_, Self::Free(_)) => false,
            _ => {
                self.joints().len() == other.joints().len()
                    && self
                        .joints()
                        .iter()
                        .zip(other.joints())
                        .all(|(a, b)| a.kind == b.kind && a.target == b.target)
            }
        }
    }
}

impl Document {
    // Rigid followers and nested occurrences follow their parent through the
    // solver. Saving their world transforms would overconstrain a return.
    fn independent_position(&self, i: usize) -> Option<Position> {
        let spec = &self.parts[i].spec;
        if self.views.modules.drive_pose(spec.model_id).is_some() {
            return None;
        }
        let c = &spec.component;
        let mut joints = vec![];
        for m in c.mates.iter().filter(|m| m.has_angle() || m.draggable()) {
            joints.push(JointState {
                target: self.parts.get(m.target)?.spec.model_id,
                kind: m.kind,
                values: m.coordinates(),
                spin: m.info.spin,
            });
        }
        match joints.len() {
            0 if c.mates.iter().any(Mate::kinematic_edge) => None,
            0 => Some(Position::Free(c.pose)),
            1 => Some(Position::Joint(joints[0])),
            _ => Some(Position::Several(joints)),
        }
    }

    // Called once at commit, never on a drag frame or a preview. The map is
    // shared by history and preview documents until a coordinate changes.
    pub(in crate::editor) fn remember_position(&mut self, old: &Self) {
        let previous = &old.views.mechanism.position;
        if !Rc::ptr_eq(previous, &self.views.mechanism.position) {
            // Explicit capture/revert, or a different document configuration.
            return;
        }
        let mut saved = previous.clone();
        if self.parts.len() < old.parts.len() && !saved.is_empty() {
            Rc::make_mut(&mut saved).retain(|id, _| self.row_id(*id).is_some());
        }
        for (i, p) in self.parts.iter().enumerate() {
            let Some(before) = old.parts.get(i) else {
                continue;
            };
            let id = p.spec.model_id;
            if id == 0 || before.spec.model_id != id || Rc::ptr_eq(p, before) {
                continue;
            }
            let was = old.independent_position(i);
            let now = self.independent_position(i);
            if was == now {
                continue;
            }
            match (was, now) {
                (Some(from), Some(to)) if from.compatible(&to) => {
                    if saved.get(&id) == Some(&to) {
                        Rc::make_mut(&mut saved).remove(&id);
                    } else if !saved.contains_key(&id) && !self.grounded(i) {
                        Rc::make_mut(&mut saved).insert(id, from);
                    }
                }
                _ if saved.contains_key(&id) => {
                    // A newly created, removed or retyped joint has its own zero.
                    Rc::make_mut(&mut saved).remove(&id);
                }
                _ => {}
            }
        }
        self.views.mechanism.position = saved;
    }

    fn return_position(&self) -> Result<Self> {
        let mut d = self.clone();
        for (&id, saved) in self.views.mechanism.position.iter() {
            let Some(i) = self.row_id(id) else { continue };
            let Some(now) = self.independent_position(i) else {
                continue;
            };
            if !saved.compatible(&now) || saved == &now {
                continue;
            }
            if self.grounded(i) {
                return Err(
                    format!("«{}» закреплён. Сначала снимите фиксацию.", self.name(i)).into(),
                );
            }
            if let Position::Free(pose) = saved {
                let mut s = self.parts[i].spec.clone();
                s.component.pose = *pose;
                d.parts[i] = Rc::new(self.parts[i].with_local_geometry(s)?);
            }
            let mates = self.parts[i]
                .spec
                .component
                .mates
                .iter()
                .enumerate()
                .filter(|(_, m)| m.has_angle() || m.draggable());
            for (
                (k, m),
                &JointState {
                    values, kind, spin, ..
                },
            ) in mates.zip(saved.joints())
            {
                if m.info.spin != spin {
                    let mut s = d.parts[i].spec.clone();
                    s.component.mates[k].set_spin(spin.unwrap_or_default())?;
                    d.parts[i] = Rc::new(d.parts[i].with_joint_spec(s)?);
                }
                let axes = match kind {
                    Rigid => 0,
                    Screw => 1,
                    _ => kind.coordinate_count(),
                };
                for (j, &v) in values.iter().take(axes).enumerate() {
                    if m.coordinates()[j] != v {
                        d.set_axis((i, k, j), v)?;
                    }
                }
            }
        }
        d.solve_return(self)?;
        Ok(d)
    }
}

impl Editor {
    pub(in crate::editor) fn position_action(&mut self, revert: bool) {
        self.assembly.clear();
        self.assembly.open = false;
        self.texture = None;
        if self.doc.views.mechanism.position.is_empty() {
            self.message = if revert {
                "Положение сборки не менялось"
            } else {
                "Текущее положение уже закреплено"
            }
            .into();
            return;
        }
        let mut d = if revert {
            match self.doc.return_position() {
                Ok(d) => d,
                Err(e) => {
                    self.message = format!("Не удалось вернуть положение · {e}");
                    return;
                }
            }
        } else {
            self.doc.clone()
        };
        d.views.mechanism.position = Default::default();
        let before = self.doc.revision;
        self.change(d);
        if self.doc.revision != before {
            self.message = if revert {
                "Восстановлено изначальное положение сборки"
            } else {
                "Текущее положение сборки закреплено"
            }
            .into();
        }
    }
}
