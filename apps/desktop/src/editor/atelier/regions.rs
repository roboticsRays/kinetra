use super::*;

/// A numeric index is only an import hint for documents without a persistent choice.
#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
pub(super) struct RegionRef {
    pub(super) outer: Vec<String>,
    holes: Vec<Vec<String>>,
    pub(super) witness: Option<Pt>,
}
fn inner(p: &sketch::Profile) -> Vec<Vec<String>> {
    let mut keys = p.hole_curves.clone();
    for key in &mut keys {
        key.sort();
    }
    keys.sort();
    keys
}
fn interior(p: &sketch::Profile) -> Option<Pt> {
    use solidcraft_engine::geom::prelude::*;
    let center = p.centroid;
    if p.contains(center) {
        return Some([center.x, center.y]);
    }
    // An annulus or a concave loop need not contain its centroid. Search
    // inward from a regular edge, halving until a point belongs to material.
    let scale = p.area.abs().sqrt();
    for edge in p.region.outer.segs.iter().take(64) {
        let q = edge.mid();
        let tangent = edge.derivative(0.5);
        let len = tangent.x.hypot(tangent.y);
        if len <= 1e-12 {
            continue;
        }
        let normal = cad_values::Vec2::new(-tangent.y / len, tangent.x / len);
        let mut step = scale / 4.;
        for _ in 0..28 {
            for test in [q + normal * step, q - normal * step] {
                if p.contains(test) {
                    return Some([test.x, test.y]);
                }
            }
            step *= 0.5;
        }
    }
    None
}
impl RegionRef {
    pub(super) fn new(p: &sketch::Profile) -> Self {
        Self {
            outer: boundary(p),
            holes: inner(p),
            witness: interior(p),
        }
    }
    fn resolve(&self, ps: &[sketch::Profile]) -> Option<usize> {
        let mut matches = ps
            .iter()
            .enumerate()
            .filter(|(_, p)| boundary(p) == self.outer && inner(p) == self.holes);
        let first = matches.next()?.0;
        if matches.next().is_none() {
            return Some(first);
        }
        let [x, y] = self.witness?;
        let mut q = ps[first].centroid;
        q.x = x;
        q.y = y;
        let mut hits = ps
            .iter()
            .enumerate()
            .filter(|(_, p)| boundary(p) == self.outer && inner(p) == self.holes && p.contains(q));
        let i = hits.next()?.0;
        hits.next().is_none().then_some(i)
    }
}
impl Book {
    /// A corner edit inserts an arc or a segment between surviving edges.
    /// Match each original ring after removing only the newly created edges.
    /// Never guess across splits, ambiguous matches or missing holes.
    pub(super) fn corner_selection(&self, before: &Scene, after: &Scene) -> Option<Vec<usize>> {
        if before.profiles.len() != after.profiles.len() {
            return None;
        }
        let picked = self.resolve(&before.profiles).ok()?;
        let old: std::collections::BTreeSet<_> =
            before.lines.iter().map(|l| l.id.as_str()).collect();
        let retained = |p: &sketch::Profile| {
            let mut outer = boundary(p);
            outer.retain(|id| old.contains(id.as_str()));
            let mut holes = inner(p);
            for h in &mut holes {
                h.retain(|id| old.contains(id.as_str()));
            }
            holes.sort();
            (outer, holes)
        };
        let keys: Vec<_> = after.profiles.iter().map(retained).collect();
        let mut ids = Vec::new();
        for id in picked {
            let p = before.profiles.get(id)?;
            let key = (boundary(p), inner(p));
            let mut candidates = keys.iter().enumerate().filter(|(_, other)| **other == key);
            let next = candidates.next()?.0;
            if candidates.next().is_some() || ids.contains(&next) {
                return None;
            }
            ids.push(next);
        }
        Some(ids)
    }

    pub(super) fn selection_warning(&self, ps: &[sketch::Profile]) -> Option<String> {
        for key in &self.choices {
            if key.resolve(ps).is_some() {
                continue;
            }
            let mut candidates = ps.iter().filter(|p| boundary(p) == key.outer);
            if let Some(other) = candidates.next()
                && candidates.next().is_none()
            {
                return Some(format!(
                    "Изменились отверстия · было {}, стало {}. Подтвердите повторным выбором области.",
                    key.holes.len(),
                    other.hole_curves.len()
                ));
            }
            return Some("Прежний контур потерян или разделён. Выберите область заново.".into());
        }
        None
    }
    pub(super) fn select_region(&mut self, scene: &Scene, i: usize) {
        if let Some(p) = scene.profiles.get(i) {
            self.region = i;
            self.boundary = boundary(p);
            self.choices = vec![RegionRef::new(p)];
        }
    }
    pub(super) fn toggle_region(&mut self, scene: &Scene, i: usize) {
        if self.choices.is_empty() || self.resolve(&scene.profiles).is_err() {
            self.select_region(scene, i);
            return;
        }
        if let Some(j) = self
            .choices
            .iter()
            .position(|k| k.resolve(&scene.profiles) == Some(i))
        {
            if self.choices.len() == 1 {
                return;
            }
            self.choices.remove(j);
        } else if let Some(p) = scene.profiles.get(i) {
            self.choices.push(RegionRef::new(p));
        }
        self.boundary = self.choices[0].outer.clone();
        self.region = self.choices[0]
            .resolve(&scene.profiles)
            .unwrap_or(usize::MAX);
    }
    pub(super) fn resolve(&self, ps: &[sketch::Profile]) -> Result<Vec<usize>> {
        let err = "Изменились границы или отверстия. Выберите область заново или отмените правку";
        if self.choices.is_empty() {
            if self.boundary.is_empty() {
                if self.region >= ps.len() {
                    return Err("Выберите замкнутую область".into());
                }
                return Ok(vec![self.region]);
            }
            let mut candidates = ps
                .iter()
                .enumerate()
                .filter(|(_, p)| boundary(p) == self.boundary);
            let i = candidates.next().ok_or(err)?.0;
            if candidates.next().is_some() {
                return Err(err.into());
            }
            return Ok(vec![i]);
        }
        let mut indices = vec![];
        for key in &self.choices {
            let i = key.resolve(ps).ok_or(err)?;
            if indices.contains(&i) {
                return Err("Выбранные области объединились. Повторите выбор".into());
            }
            indices.push(i)
        }
        Ok(indices)
    }
    pub(super) fn selected(&self, scene: &Scene) -> Option<usize> {
        self.resolve(&scene.profiles).ok()?.first().copied()
    }
    pub(super) fn update_selection(&mut self, old: &Scene, new: &Scene, drawing: bool) {
        if self.choices.is_empty()
            && let Some(i) = self.selected(old)
        {
            self.select_region(old, i);
        }
        if self.boundary.is_empty() {
            if new.profiles.len() == 1 {
                self.select_region(new, 0)
            } else if new.profiles.len() > 1 {
                self.region = usize::MAX;
            }
        } else if let Some(i) = self.selected(new) {
            self.region = i
        } else if drawing && self.choices.len() == 1 {
            // Adding a hole while drawing is intentional. Never accept a missing inner loop.
            let old = &self.choices[0];
            let mut matches = new.profiles.iter().enumerate().filter(|(_, p)| {
                let holes = inner(p);
                boundary(p) == old.outer
                    && holes.len() > old.holes.len()
                    && old.holes.iter().all(|h| holes.contains(h))
            });
            if let Some((i, _)) = matches.next()
                && matches.next().is_none()
            {
                self.select_region(new, i);
            }
        }
    }
}
pub(super) fn solve_error(r: &sketch::SolveReport) -> Option<String> {
    if let Some(n) = r.oversized {
        return Some(format!(
            "Слишком большая группа · {n} переменных. Разделите эскиз"
        ));
    }
    if !r.folded.is_empty() {
        return Some(format!("Изменилась ориентация · {}", r.folded.join(", ")));
    }
    if let Some(w) = &r.wires {
        if w.out_of_time {
            return Some("Исчерпан лимит расчёта 3D".into());
        }
        if let Some(size) = w.oversized {
            return Some(format!("Слишком большая группа 3D · {size} переменных"));
        }
        if !r.wires_ok() {
            return Some(format!("Конфликт 3D · {}", w.failing.join(", ")));
        }
    }
    if !r.ok() || !r.failing.is_empty() {
        return Some(format!(
            "Конфликт ограничений · {} · невязка {:.4}",
            r.failing.join(", "),
            r.max_residual
        ));
    }
    None
}
