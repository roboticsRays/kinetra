//! A shaft mate fixes a CAD body's zero pose in the motor's local frame.
//! The CAD solver commits the zero pose. Playback only moves display meshes.
use super::*;
use assembly::Pose;
use modules::{Geometry, Mount};
use solidarcad_firmware::{Kind, Simulation};
use std::collections::BTreeSet;

type V = [f64; 3];
fn basis(i: usize) -> V {
    let mut v = [0.; 3];
    v[i] = 1.;
    v
}
fn dot(a: V, b: V) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn cross([a, b, c]: V, [x, y, z]: V) -> V {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn unit(v: V) -> V {
    let norm = dot(v, v).sqrt().max(1e-12);
    v.map(|x| x / norm)
}

pub(super) fn angle(kind: Kind, index: usize, sim: &Simulation) -> f64 {
    if kind.dc() {
        sim.motors[index].angle as f64
    } else {
        (sim.angles[index] as f64).to_radians()
    }
}

#[derive(Clone, Copy)]
pub(super) struct Spindle {
    pub center: V,
    pub axis: usize,
    ends: [f64; 2],
}
impl Spindle {
    pub(super) fn rotation(self, radians: f64) -> Pose {
        let mut spin = Pose::default();
        spin.rotate(basis(self.axis), radians, self.center);
        spin
    }
    fn end(&self, negative: bool) -> V {
        let mut p = self.center;
        p[self.axis] = self.ends[usize::from(!negative)];
        p
    }
}
impl Mount {
    pub(super) fn motor(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "tt" | "n20" | "motor" | "nema17" | "sg90" | "mg996"
        )
    }
    pub(super) fn spindle(&self, g: &Geometry, body: usize, axis: usize) -> Option<Spindle> {
        if axis >= 3 {
            return None;
        }
        let piece = g.pieces.get(body.checked_sub(1)?)?;
        // This particular TT STEP combines housing and shaft in one body.
        let tt = self.model == modules::TT;
        let center = if tt { [0., 0., 16.5] } else { piece.center };
        let mut ends = [f64::INFINITY, f64::NEG_INFINITY];
        for v in &piece.mesh.positions {
            if tt && (v.x.abs() < 10.49 || v.y.hypot(v.z - 16.5) > 2.701) {
                continue;
            }
            let x = [v.x, v.y, v.z][axis];
            ends[0] = ends[0].min(x);
            ends[1] = ends[1].max(x);
        }
        (ends[0] <= ends[1]).then_some(Spindle { center, axis, ends })
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Fit {
    pub axis: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<u32>,
    pub negative: bool,
    pub flip: bool,
    pub offset: f64,
    pub phase: f64,
}
impl Fit {
    fn initial(part: &Part, m: &Mount) -> Self {
        let (lo, hi) = part.local_box.unwrap_or(([0.; 3], [0.; 3]));
        let d = sub(hi, lo);
        let axis = (0..3).min_by(|&i, &j| d[i].total_cmp(&d[j])).unwrap();
        Self {
            axis,
            face: None,
            negative: false,
            flip: false,
            offset: if matches!(m.kind.as_str(), "sg90" | "mg996") {
                0.
            } else {
                -(0.5 * d[axis]).min(5.)
            },
            phase: 0.,
        }
    }
    // Place the near face at the shaft tip plus the signed insertion offset.
    // The part axis can be the centre of its bounds or an actual bore.
    fn aligned(&self, part: &Part, shaft: Spindle) -> Result<Pose> {
        let (lo, hi) = part.local_box.ok_or("Нет габаритов детали")?;
        let (p, mut n) = if let Some(face) = self.face {
            part.shaft_face(face)?
        } else {
            (
                std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5),
                basis(self.axis),
            )
        };
        if self.flip {
            n = n.map(|x| -x);
        }
        let mut out = basis(shaft.axis);
        if self.negative {
            out = out.map(|x| -x);
        }
        let mut pose = Pose::default();
        let normal = cross(n, out);
        let cos = dot(n, out).clamp(-1., 1.);
        if dot(normal, normal) > 1e-16 {
            pose.rotate(unit(normal), cos.acos(), [0.; 3]);
        } else if cos < 0. {
            let ref_dir = if n[0].abs() < 0.8 { basis(0) } else { basis(1) };
            pose.rotate(unit(cross(n, ref_dir)), std::f64::consts::PI, [0.; 3]);
        }
        pose.rotate(out, self.phase.to_radians(), [0.; 3]);
        let min = part
            .local()
            .positions
            .iter()
            .map(|q| dot(sub([q.x, q.y, q.z], p), n))
            .fold(f64::INFINITY, f64::min);
        let end = shaft.end(self.negative);
        let pivot = pose.dir(p);
        pose.t = std::array::from_fn(|i| end[i] + out[i] * (self.offset - min) - pivot[i]);
        pose.validate()?;
        Ok(pose)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Drive {
    pub part: u64,
    pub circuit: u64,
    pub device: u64,
    pub relative: Pose,
    pub fit: Option<Fit>,
}
impl Drive {
    pub(super) fn matches(&self, m: &Mount) -> bool {
        self.circuit == m.circuit && self.device == m.device && m.motor()
    }
}
impl Rack {
    pub(in crate::editor) fn has_drives(&self) -> bool {
        !self.drives.is_empty()
    }
    pub(super) fn validate_drives(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        for d in &self.drives {
            if d.part == 0
                || !ids.insert(d.part)
                || !self.mounts.iter().any(|m| d.matches(m))
                || d.fit
                    .is_some_and(|s| s.axis >= 3 || !s.offset.is_finite() || !s.phase.is_finite())
            {
                return Err("Проверьте сопряжения с валами".into());
            }
            d.relative.validate()?;
        }
        Ok(())
    }
    pub(in crate::editor) fn drive_pose(&self, id: u64) -> Option<Pose> {
        let d = self.drives.iter().find(|d| d.part == id)?;
        Some(
            self.mounts
                .iter()
                .find(|m| d.matches(m))?
                .pose()
                .compose(d.relative),
        )
    }
    pub(super) fn spindle_for(&self, m: &Mount, scene: Option<&Scene>) -> Result<Spindle> {
        let source = scene
            .filter(|s| s.assembly.as_ref().is_some_and(|a| a.id == m.circuit))
            .and_then(|s| {
                s.parts
                    .iter()
                    .find(|p| p.device == Some(m.device) && bridge::key(p.kind) == m.kind)
            });
        let shaft = match source {
            Some(part) if !modules::standard(&m.model) => part.shaft,
            _ => modules::shaft(&m.kind, &m.model),
        };
        let (body, axis) = shaft.ok_or("Выберите тело вала и ось в «Симуляции» для этого STEP.")?;
        let g = self.models[&m.model].geometry()?;
        m.spindle(g, body, axis)
            .ok_or_else(|| "Вал не найден. Проверьте тело и ось STEP.".into())
    }
    pub(super) fn set_drive(&mut self, d: Drive) {
        self.drives.retain(|old| old.part != d.part);
        self.drives.push(d);
    }
}
impl Document {
    pub(in crate::editor) fn prune_drives(&mut self) {
        let rack = &mut self.views.modules;
        rack.drives.retain(|d| {
            rack.mounts.iter().any(|m| d.matches(m))
                && (self.parts.iter().any(|p| p.spec.model_id == d.part)
                    || self.deferred.iter().any(|(p, _)| p.spec.model_id == d.part))
        });
    }
    pub(in crate::editor) fn sync_drives(&mut self, old: &Document) -> Result<()> {
        if !self.views.modules.has_drives() {
            return Ok(());
        }
        self.prune_drives();
        self.views.modules.validate_drives()?;
        if self.views.modules != old.views.modules
            || self.parts.iter().enumerate().any(|(i, p)| {
                self.views
                    .modules
                    .drive_pose(p.spec.model_id)
                    .is_some_and(|pose| {
                        let c = &p.spec.component;
                        pose != c.pose || self.grounded(i) || c.mates.iter().any(|mate| !mate.disabled)
                    })
            })
        {
            self.solve()?;
        }
        Ok(())
    }

    // Apply each spindle's *absolute* angle once, including rigid descendants.
    // Other sketches, unrelated bodies and saved CAD geometry remain untouched.
    pub(super) fn driven_meshes(&self, live: Option<(&Scene, &Simulation)>) -> Vec<Option<Mesh>> {
        let rack = &self.views.modules;
        let mut delta = vec![None; self.parts.len()];
        if rack.has_drives() {
            for link in &rack.drives {
                let Some(i) = self.parts.iter().position(|p| p.spec.model_id == link.part) else {
                    continue;
                };
                let Some(m) = rack.mounts.iter().find(|m| link.matches(m)) else {
                    continue;
                };
                let mut pose = m.pose();
                if let Some((scene, sim)) = live
                    && scene.assembly.as_ref().is_some_and(|a| a.id == m.circuit)
                    && let Some(j) = scene
                        .parts
                        .iter()
                        .position(|p| p.device == Some(m.device) && bridge::key(p.kind) == m.kind)
                    && let Ok(spindle) = rack.spindle_for(m, Some(scene))
                {
                    pose = pose.compose(spindle.rotation(angle(scene.parts[j].kind, j, sim)));
                }
                let target = pose.compose(link.relative);
                let old = self.parts[i].spec.component.pose;
                if target != old {
                    delta[i] = Some(target.compose(Pose::default().relative(old)));
                }
            }
            for _ in 0..self.parts.len() {
                let mut changed = false;
                for (i, p) in self.parts.iter().enumerate() {
                    if delta[i].is_none()
                        && let Some(parent) =
                            p.spec.component.mates.iter().find_map(|m| m.rigid_target())
                        && let Some(&Some(transform)) = delta.get(parent)
                    {
                        delta[i] = Some(transform);
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
        }
        delta
            .into_iter()
            .zip(&self.parts)
            .map(|(transform, p)| {
                transform.map(|pose| {
                    let mut mesh = p.mesh.clone();
                    modules::transform(&mut mesh, pose);
                    mesh
                })
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
pub(super) struct Form {
    pub part: u64,
    pub fit: Fit,
    pub keep: bool,
}
impl Form {
    pub(super) fn for_part(doc: &Document, i: usize, m: &Mount) -> Self {
        let p = &doc.parts[i];
        let part = p.spec.model_id;
        let existing = doc
            .views
            .modules
            .drives
            .iter()
            .find(|d| d.part == part && d.matches(m));
        Self {
            part,
            fit: existing
                .and_then(|d| d.fit)
                .unwrap_or_else(|| Fit::initial(p, m)),
            keep: existing.is_some_and(|d| d.fit.is_none()),
        }
    }
    pub(super) fn build(&self, doc: &Document, m: &Mount, scene: Option<&Scene>) -> Result<Drive> {
        let i = doc.row_id(self.part).ok_or("Выберите деталь сборки")?;
        let p = &doc.parts[i];
        let c = &p.spec.component;
        if doc.grounded(i) {
            return Err("Снимите фиксацию детали перед установкой на вал.".into());
        }
        if c.mates.iter().any(|m| !m.disabled) {
            return Err("У детали уже есть активные сопряжения. Выберите свободное тело или снимите сопряжения.".into());
        }
        if doc
            .views
            .modules
            .drives
            .iter()
            .any(|d| d.part == self.part && !d.matches(m))
        {
            return Err("Сначала снимите деталь с другого вала.".into());
        }
        let spindle = doc.views.modules.spindle_for(m, scene)?;
        let relative = if self.keep {
            c.pose.relative(m.pose())
        } else {
            self.fit.aligned(p, spindle)?
        };
        Ok(Drive {
            part: self.part,
            circuit: m.circuit,
            device: m.device,
            relative,
            fit: (!self.keep).then_some(self.fit),
        })
    }
}
