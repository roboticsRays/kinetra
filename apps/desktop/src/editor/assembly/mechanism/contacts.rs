//! Broad phase for the assembly contact solver. Bounds are taken from the
//! exact local solid; display triangles can miss extrema on curved surfaces.
use super::*;

// The volume of intersection of two enclosing boxes is an upper bound
// on solid overlap. In particular, coplanar sliding faces have zero
// thickness. Keep the same threshold as the final interference test.
const VOLUME_EPS: f64 = 1e-6;

fn negligible(a: Option<BodyBox>, b: Option<BodyBox>) -> bool {
    #[cfg(test)]
    if BANK_VARIANT.get() == "original" {
        return Part::definitely_apart(a, b);
    }
    let (Some((lo, hi)), Some((u, v))) = (a, b) else {
        return false;
    };
    let mut upper = 1.;
    for j in 0..3 {
        let extent = hi[j].min(v[j]) - lo[j].max(u[j]);
        if extent <= 0. {
            return true;
        }
        upper *= extent;
    }
    upper <= VOLUME_EPS
}

#[test]
fn contact_bound_keeps_thin_penetrations_and_unknown_shapes() {
    let a = Some(([0.; 3], [100., 100., 1.]));
    let b = |gap| Some(([0., 0., 1. + gap], [100., 100., 2.]));
    assert!(negligible(a, b(0.)));
    assert!(negligible(a, b(-1e-12)));
    assert!(!negligible(a, b(-1e-9)));
    assert!(!negligible(a, None));
    assert!(!negligible(None, b(0.)));
}

struct Candidate<'a> {
    row: usize,
    part: &'a Part,
    old: &'a Part,
    bounds: Option<BodyBox>,
    moved: bool,
}

impl Part {
    pub(in crate::editor::assembly) fn definitely_apart(
        a: Option<BodyBox>,
        b: Option<BodyBox>,
    ) -> bool {
        matches!((a,b), (Some((lo,hi)), Some((u,v))) if
            (0..3).any(|j| hi[j] < u[j] - 1e-7 || v[j] < lo[j] - 1e-7))
    }
    // A transformed local AABB encloses the placed solid even after rotation.
    // Avoid copying and transforming a B-rep just to reject a distant pair.
    pub(in crate::editor::assembly) fn contact_box(&self) -> Option<BodyBox> {
        let (lo, hi) = self.local_box?;
        let pose = self.spec.component.pose;
        let tight = pose.r != BASIS;
        #[cfg(test)]
        let tight = tight && BANK_VARIANT.get() == "current";
        if tight && let Some(bounds) = self.axial_bounds((lo, hi)) {
            return Some(bounds);
        }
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
    // A display mesh can understate a curved face's extent. Missing
    // kernel bounds must always fall through to the exact operation.
    if Part::definitely_apart(a.world_box(), b.world_box()) {
        return Ok(0.);
    }
    Ok(solidarcad_step::overlap(a.body()?, b.body()?)?)
}

impl Candidate<'_> {
    fn clear(&self, b: &Self) -> bool {
        if negligible(self.bounds, b.bounds) {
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
                if penetration > VOLUME_EPS && penetration > volume(a.old, b.old)? + VOLUME_EPS {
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
