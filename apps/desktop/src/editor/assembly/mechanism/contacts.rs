//! Broad phase for the assembly contact solver. Bounds are taken from the
//! exact local solid; display triangles can miss extrema on curved surfaces.
use super::*;

struct Candidate<'a> {
    row: usize,
    part: &'a Part,
    old: &'a Part,
    bounds: Option<BodyBox>,
    moved: bool,
}

impl Part {
    // A transformed local AABB encloses the placed solid even after rotation.
    // Avoid copying and transforming a B-rep just to reject a distant pair.
    fn contact_box(&self) -> Option<BodyBox> {
        let (lo, hi) = self.local_box?;
        let pose = self.spec.component.pose;
        let (mut low, mut high) = (pose.t, pose.t);
        for axis in 0..3 {
            for j in 0..3 {
                let a = pose.r[axis][j] * lo[axis];
                let b = pose.r[axis][j] * hi[axis];
                low[j] += a.min(b);
                high[j] += a.max(b);
            }
        }
        Some((low, high))
    }
}

fn volume(a: &Part, b: &Part) -> Result<f64> {
    for j in 0..3 {
        let [lo, hi] = a.bounds(j);
        let [u, v] = b.bounds(j);
        if hi <= u + 1e-7 || v <= lo + 1e-7 {
            return Ok(0.);
        }
    }
    Ok(solidarcad_step::overlap(a.body()?, b.body()?)?)
}

impl Candidate<'_> {
    fn clear(&self, b: &Self) -> bool {
        if let (Some((lo, hi)), Some((u, v))) = (self.bounds, b.bounds)
            && (0..3).any(|j| hi[j] < u[j] - 1e-7 || v[j] < lo[j] - 1e-7)
        {
            return true;
        }
        // A common rigid displacement cannot increase the existing overlap.
        // Never infer this from group membership if either solid has changed.
        if !Rc::ptr_eq(&self.part.local_body, &self.old.local_body)
            || !Rc::ptr_eq(&b.part.local_body, &b.old.local_body)
        {
            return false;
        }
        let a1 = self.part.spec.component.pose;
        let a0 = self.old.spec.component.pose;
        let b1 = b.part.spec.component.pose;
        let b0 = b.old.spec.component.pose;
        let now = a1.relative(b1);
        let old = a0.relative(b0);
        now == old
            || self.part.same_axial_placement(now, old)
            || b.part
                .same_axial_placement(b1.relative(a1), b0.relative(a0))
    }
}

impl Document {
    pub(in crate::editor) fn check_contacts(&self, before: &Document) -> Result<()> {
        let cfg = &self.views.mechanism;
        if !cfg.all && (!cfg.enabled || cfg.sets.is_empty()) {
            return Ok(());
        }
        let items: Vec<_> = self
            .finished_parts()
            .filter_map(|(row, part)| {
                let id = part.spec.model_id;
                if !cfg.all && !cfg.sets.iter().any(|set| set.contains(&id)) {
                    return None;
                }
                // Motion preserves row order. For an edit, resolve any reordered
                // bodies once by stable ID, outside the pair loop.
                let old = before
                    .parts
                    .get(row)
                    .filter(|p| p.spec.model_id == id)
                    .or_else(|| before.parts.iter().find(|p| p.spec.model_id == id))?;
                Some(Candidate {
                    row,
                    part,
                    old,
                    bounds: part.contact_box(),
                    moved: old.spec.component.pose != part.spec.component.pose,
                })
            })
            .collect();
        let movers: Vec<_> = items.iter().filter(|p| p.moved).collect();
        // Keep model order for both the Boolean operation and collision report.
        // Stationary bodies only need to be paired with later movers.
        let mut next = 0;
        for (i, a) in items.iter().enumerate() {
            if next == movers.len() {
                break;
            }
            let check = |b: &Candidate<'_>| -> Result<()> {
                if a.clear(b)
                    || (!cfg.all
                        && !cfg.sets.iter().any(|s| {
                            s.contains(&a.part.spec.model_id) && s.contains(&b.part.spec.model_id)
                        }))
                {
                    return Ok(());
                }
                let penetration = volume(a.part, b.part)?;
                if penetration > 1e-6 && penetration > volume(a.old, b.old)? + 1e-6 {
                    return Err(format!(
                        "Контакт · {} и {}. Движение остановлено.",
                        self.name(a.row),
                        self.name(b.row)
                    )
                    .into());
                }
                Ok(())
            };
            if a.moved {
                next += 1;
                for b in &items[i + 1..] {
                    check(b)?;
                }
            } else {
                for b in &movers[next..] {
                    check(b)?;
                }
            }
        }
        Ok(())
    }
}
