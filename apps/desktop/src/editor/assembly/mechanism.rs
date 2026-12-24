//! Persistent relationships. A coordinate names a body and a stable mate tag,
//! so deleting or reordering a different mate cannot redirect the link.
use super::*;
mod contacts;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::editor) struct Mechanism {
    pub(in crate::editor) all: bool,
    pub(in crate::editor) enabled: bool,
    pub(super) sets: Vec<Vec<u64>>,
    pub(super) links: Vec<Link>,
    pub(super) studies: Vec<Study>,
    #[serde(skip_serializing_if = "position::empty")]
    pub(super) position: position::Saved,
    next: u64,
}
impl Mechanism {
    pub(in crate::editor) fn empty(&self) -> bool {
        self == &Self::default()
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub(super) struct Channel {
    body: u64,
    tag: u64,
    axis: usize,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Link {
    pub ends: [Channel; 2],
    pub ratio: f64,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Study {
    pub name: String,
    pub tracks: Vec<(Channel, Vec<(u32, f64)>)>,
}
pub(super) type AxisId = (usize, usize, usize);
impl Channel {
    pub fn resolve(self, d: &Document) -> Option<AxisId> {
        let i = d.row_id(self.body)?;
        let k = d.parts[i]
            .spec
            .component
            .mates
            .iter()
            .position(|m| m.info.channel == Some(self.tag))?;
        let m = &d.parts[i].spec.component.mates[k];
        (m.kind.is_pair() && !m.disabled && self.axis < m.kind.coordinate_count())
            .then_some((i, k, self.axis))
    }
}
impl Document {
    pub(super) fn channels(&self) -> Vec<AxisId> {
        let mut list = vec![];
        for (i, p) in self.parts.iter().enumerate() {
            for (k, m) in p.spec.component.mates.iter().enumerate() {
                if m.kind.is_pair() && !m.disabled {
                    // Travel and rotation on a screw are one degree of freedom.
                    for j in 0..if m.is_screw() {
                        1
                    } else {
                        m.kind.coordinate_count()
                    } {
                        list.push((i, k, j));
                    }
                }
            }
        }
        list
    }
    pub(super) fn axis_name(&self, (i, k, j): AxisId) -> String {
        let m = &self.parts[i].spec.component.mates[k];
        let axis = match m.kind {
            Spherical => ["X", "Y", "Z"][j],
            Planar => ["U", "V", "Поворот"][j],
            Cylindrical if m.info.slot.is_some() => ["Паз", "Поворот"][j],
            _ if m.kind.angular(j) => "Угол",
            _ => "Ход",
        };
        format!("{} · {} · {}", self.name(i), m.tree_name(k), axis)
    }
    pub(super) fn coordinate(&self, (i, k, j): AxisId) -> f64 {
        self.parts[i].spec.component.mates[k].coordinates()[j]
    }
    pub(super) fn bind_channel(&mut self, axis: AxisId) -> Result<Channel> {
        if !self.channels().contains(&axis) {
            return Err("Выберите действующую пару".into());
        }
        let (i, k, j) = axis;
        let mut spec = self.parts[i].spec.clone();
        let body = spec.model_id;
        let tag = if let Some(tag) = spec.component.mates[k].info.channel {
            tag
        } else {
            let last = spec
                .component
                .mates
                .iter()
                .filter_map(|m| m.info.channel)
                .max()
                .unwrap_or(0);
            let tag = self
                .views
                .mechanism
                .next
                .max(last)
                .checked_add(1)
                .ok_or("Недопустимый номер связи")?;
            self.views.mechanism.next = tag;
            spec.component.mates[k].info.channel = Some(tag);
            self.parts[i] = Rc::new(self.parts[i].with_joint_spec(spec)?);
            tag
        };
        Ok(Channel { body, tag, axis: j })
    }
    pub(super) fn add_motion_link(&mut self, a: AxisId, b: AxisId, ratio: f64) -> Result<()> {
        if a == b || !ratio.is_finite() || ratio.abs() < 1e-10 || ratio.abs() > 1e10 {
            return Err("Выберите разные координаты и ненулевое отношение".into());
        }
        let ends = [self.bind_channel(a)?, self.bind_channel(b)?];
        let mut reach = vec![ends[0]];
        let mut at = 0;
        while at < reach.len() {
            let here = reach[at];
            at += 1;
            for link in &self.views.mechanism.links {
                if link.ends.contains(&here) {
                    for id in link.ends {
                        if !reach.contains(&id) {
                            reach.push(id);
                        }
                    }
                }
            }
        }
        if reach.contains(&ends[1]) {
            return Err(
                "Координаты уже связаны. Удалите прежнюю связь, чтобы избежать цикла.".into(),
            );
        }
        self.views.mechanism.links.push(Link { ends, ratio });
        Ok(())
    }
    pub(super) fn set_axis(&mut self, (i, k, j): AxisId, v: f64) -> Result<()> {
        if !v.is_finite() || v.abs() > 1e6 {
            return Err("Недопустимая координата движения".into());
        }
        let mut s = self.parts[i].spec.clone();
        let m = &mut s.component.mates[k];
        let mut values = m.coordinates();
        values[j] = v;
        m.assign(values);
        m.check_limits()?;
        if (m.coordinates()[j] - v).abs() > 1e-7 {
            return Err(format!("{} · превышен предел движения", self.name(i)).into());
        }
        self.parts[i] = Rc::new(self.parts[i].with_joint_spec(s)?);
        Ok(())
    }
    pub(super) fn sample_axes(&self, axes: &[(AxisId, f64)]) -> Result<Self> {
        self.sample_segment(self, axes)
    }

    // Compute absolute coordinates and linked increments from the original
    // snapshot. Only the contact path starts at the last accepted pose.
    pub(super) fn sample_segment(&self, previous: &Self, axes: &[(AxisId, f64)]) -> Result<Self> {
        let mut d = self.clone();
        for &(id, v) in axes {
            d.set_axis(id, v)?;
        }
        d.solve_segment(self, previous, axes, false)?;
        Ok(d)
    }
    // Propagate increments in either direction, preserving the initial phase.
    pub(super) fn propagate(&mut self, start: &Document) -> Result<()> {
        let mut queue = vec![];
        for link in &self.views.mechanism.links {
            for ch in link.ends {
                if let (Some(a), Some(b)) = (ch.resolve(start), ch.resolve(self)) {
                    let delta = self.coordinate(b) - start.coordinate(a);
                    if delta.abs() > 1e-10 && !queue.iter().any(|&(c, _)| c == ch) {
                        queue.push((ch, delta));
                    }
                }
            }
        }
        let mut at = 0;
        while at < queue.len() {
            let (src, delta) = queue[at];
            at += 1;
            for k in 0..self.views.mechanism.links.len() {
                let Link {
                    ends: [a, b],
                    ratio,
                } = self.views.mechanism.links[k];
                let (dst, step) = if a == src {
                    (b, delta * ratio)
                } else if b == src {
                    (a, delta / ratio)
                } else {
                    continue;
                };
                let (Some(before), Some(now)) = (dst.resolve(start), dst.resolve(self)) else {
                    continue;
                };
                if let Some((_, prev)) = queue.iter().find(|(id, _)| *id == dst) {
                    if (prev - step).abs() > 1e-7 {
                        return Err("Противоречивое движение связанных координат".into());
                    }
                    continue;
                }
                self.set_axis(now, start.coordinate(before) + step)?;
                queue.push((dst, step));
            }
        }
        Ok(())
    }
    pub(super) fn solve_movement(&mut self, start: &Document) -> Result<()> {
        self.solve_segment(start, start, &[], false)
    }
    pub(super) fn solve_return(&mut self, start:&Document) -> Result<()> {
        self.solve_segment(start, start, &[], true)
    }
    fn solve_segment(&mut self, original: &Document, start: &Document, axes: &[(AxisId, f64)], restoring:bool) -> Result<()> {
        let contacts = self.views.mechanism.all || self.views.mechanism.enabled;
        // Parameter edits and the drive dialog provide a changed document,
        // while handle drags provide explicit axes. Record both before solving.
        let inferred;
        let axes = if contacts && axes.is_empty() {
            inferred = original.channels().into_iter().filter_map(|id @ (i,k,j)| {
                let q = self.parts.get(i)?.spec.component.mates.get(k)?.coordinates()[j];
                ((q - original.coordinate(id)).abs() > 1e-10).then_some((id,q))
            }).collect::<Vec<_>>();
            inferred.as_slice()
        } else { axes };
        if !self.views.mechanism.links.is_empty() {
            self.propagate(original)?;
        }
        self.solve_trial(None, Some((original, start, if restoring {&[]} else {axes})))?;
        if !contacts {
            return Ok(());
        }
        // Check the path, not only the final pose (including a complete revolution).
        let mut changes = vec![];
        let mut steps = 1;
        for id @ (i, k, j) in start.channels() {
            // Only interpolate the drives. Passive coordinates on a closed
            // mechanism follow a curved path and must be solved at each step.
            let Some(m) = self
                .parts
                .get(i)
                .and_then(|p| p.spec.component.mates.get(k))
            else {
                continue;
            };
            let from = start.coordinate(id);
            let delta = m.coordinates()[j] - from;
            if delta.abs() > 1e-9 {
                steps = steps
                    .max((delta.abs() / if m.kind.angular(j) { 4. } else { 1. }).ceil() as usize);
                if axes.iter().any(|&(axis,_)|axis==id) {
                    changes.push((id, from, delta));
                }
            }
        }
        let steps = steps.min(120);
        if steps == 1 {
            return self.check_contacts(start);
        }
        let mut previous = start.clone();
        for n in 1..steps {
            let mut d = start.clone();
            for &(id, from, delta) in &changes {
                d.set_axis(id, from + delta * n as f64 / steps as f64)?;
            }
            if !d.views.mechanism.links.is_empty() {
                d.propagate(start)?;
            }
            if restoring {
                // A captured pose specifies all coordinates, including the
                // passive ones. Project each intermediate guess onto the loop.
                let guess=d.clone();
                d.solve_pose(&guess)?;
            } else {
                d.solve_trial(None, Some((start, &previous, axes)))?;
            }
            d.check_contacts(&previous)?;
            previous = d;
        }
        self.check_contacts(&previous)
    }
}
pub(super) fn interpolate(points: &[(u32, f64)], step: f64) -> Result<f64> {
    let Some(&(mut n, mut v)) = points.first() else {
        return Err("Добавьте точку движения".into());
    };
    if step <= n as f64 {
        return Ok(v);
    }
    for &(k, w) in &points[1..] {
        if k <= n {
            return Err("Шаги должны идти по возрастанию".into());
        }
        if step <= k as f64 {
            return Ok(v + (w - v) * (step - n as f64) / (k - n) as f64);
        }
        (n, v) = (k, w);
    }
    Ok(v)
}
