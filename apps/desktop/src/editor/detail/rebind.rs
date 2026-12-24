use super::*;
use topology::{EPS, overlap, same};

impl EdgeKey {
    // Migrate old projects while the pre-finish body is still available.
    pub(in crate::editor) fn remember_stock(keys: &mut [Self], mesh: &Mesh) {
        if keys.iter().any(|key| key.stock.is_none()) {
            let bounds = topology::bounds(mesh);
            for k in keys {
                k.stock.get_or_insert(bounds);
            }
        }
    }

    fn remapped(&self, bounds: topology::Bounds) -> Self {
        let Some(old) = self.stock else {
            return self.clone();
        };
        let map = |q| topology::remap(q, old, bounds);
        Self {
            ends: self.ends.map(map),
            mid: map(self.mid),
            stock: Some(bounds),
        }
    }
    fn straight(&self) -> bool {
        same(
            self.mid,
            std::array::from_fn(|j| (self.ends[0][j] + self.ends[1][j]) * 0.5),
        )
    }
    fn matches(&self, other: &Self) -> Option<bool> {
        let [a, b] = self.ends;
        let [x, y] = other.ends;
        if !same(self.mid, other.mid) {
            return None;
        }
        if same(a, x) && same(b, y) {
            Some(false)
        } else if same(a, y) && same(b, x) {
            Some(true)
        } else {
            None
        }
    }

    fn locate(
        &self,
        candidates: &[(usize, Self)],
        bounds: topology::Bounds,
        multiple: bool,
    ) -> Result<Vec<(usize, Self)>> {
        let predicted = self.remapped(bounds);
        let ambiguous = "Ребро неоднозначно. Выберите его заново";
        for key in [self, &predicted] {
            let mut exact = candidates.iter().filter_map(|(i, e)| {
                let mut next = e.clone();
                if key.matches(e)? {
                    next.ends.reverse();
                }
                Some((*i, next))
            });
            if let Some(hit) = exact.next() {
                if exact.next().is_some() {
                    return Err(ambiguous.into());
                }
                return Ok(vec![hit]);
            }
        }
        // A pocket may split the selected edge into several disjoint runs.
        // Constant finishes follow every surviving fragment. Variable laws
        // require one continuous edge and a well-defined start vertex.
        if self.straight() {
            for key in [self, &predicted] {
                let mut pieces = Vec::new();
                for (i, e) in candidates {
                    if !e.straight() {
                        continue;
                    }
                    if let Some([a, b]) = overlap(key.ends, e.ends) {
                        let mut next = e.clone();
                        if a > b {
                            next.ends.reverse();
                        }
                        pieces.push((a.min(b), a.max(b), *i, next));
                    }
                }
                if pieces.is_empty() {
                    continue;
                }
                pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
                if pieces.len() > 1
                    && (!multiple || pieces.windows(2).any(|p| p[0].1 > p[1].0 + EPS))
                {
                    return Err(ambiguous.into());
                }
                if pieces.len() == 1
                    && !topology::carries_middle([pieces[0].0, pieces[0].1])
                    && pieces[0].0.abs() > EPS
                    && (pieces[0].1 - 1.).abs() > EPS
                {
                    continue;
                }
                return Ok(pieces.into_iter().map(|(_, _, i, e)| (i, e)).collect());
            }
        }
        Err("Геометрия ребра изменилась. Укажите ребро заново".into())
    }
}

pub(super) fn resolve(
    keys: &[EdgeKey],
    mesh: &Mesh,
    settings: &FinishSettings,
) -> Result<(Vec<usize>, EdgeKey)> {
    let candidates: Vec<_> = (0..mesh.edges.len())
        .filter_map(|i| EdgeKey::from(mesh, i).ok().map(|e| (i, e)))
        .collect();
    let bounds = topology::bounds(mesh);
    let multiple =
        matches!(settings.mode, SizeMode::Single) && !settings.full && settings.radii.is_none();
    let mut ids = Vec::new();
    let mut first = None;
    for (slot, key) in keys.iter().enumerate() {
        let missing = |err| binding::mark(binding::Slot::Edge(slot), err);
        for (i, e) in key.locate(&candidates, bounds, multiple).map_err(missing)? {
            if ids.contains(&i) {
                return Err(missing("Два выбранных ребра слились. Уточните выбор".into()));
            }
            first.get_or_insert(e);
            ids.push(i);
        }
    }
    Ok((ids, first.ok_or("Выберите ребро")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn topology_real_chamfer_tracks_new_stock_dimensions() -> Result<()> {
        let mut p = Profile {
            tool: Tool::Rect,
            points: vec![[0., 0.], [40., 20.]],
            depth: 10.,
            ..Default::default()
        };
        let base = p.make()?;
        let m = base.local();
        let mut edge = (0..m.edges.len())
            .filter_map(|i| EdgeKey::from(m, i).ok())
            .find(|e| same(e.mid, [20., 20., 10.]))
            .unwrap();
        edge.stock = Some(topology::bounds(m));
        p.details.push(Detail {
            id: 1,
            after: 0,
            disabled: false,
            expressions: Default::default(),
            kind: Kind::Finish {
                round: false,
                edges: vec![edge],
                size: 2.,
                options: Default::default(),
            },
        });
        for (x, y) in [(40., 20.), (55., 30.), (25., 15.)] {
            p.points[1] = [x, y];
            let part = p.clone().make()?;
            assert!((part.volume - x * (y * 10. - 2.)).abs() < 0.001);
        }
        Ok(())
    }
    fn line(a: f64, b: f64, y: f64) -> EdgeKey {
        EdgeKey {
            ends: [[a, y, 0.], [b, y, 0.]],
            mid: [(a + b) / 2., y, 0.],
            stock: None,
        }
    }
    #[test]
    fn topology_finish_keeps_orientation_and_rejects_an_ambiguous_split() -> Result<()> {
        let mut edge = line(0., 10., 10.);
        edge.stock = Some([[0.; 3], [10.; 3]]);
        let bounds = [[0.; 3], [18.; 3]];
        let candidates = [(3, line(18., 0., 18.)), (7, line(0., 18., 0.))];
        let result = edge.locate(&candidates, bounds, false)?;
        assert_eq!(result[0].0, 3);
        assert_eq!(result[0].1.ends[0], [0., 18., 0.]);
        let split = [(9, line(18., 12., 18.)), (2, line(0., 8., 18.))];
        assert!(edge.locate(&split, bounds, false).is_err());
        assert_eq!(
            edge.locate(&split, bounds, true)?
                .iter()
                .map(|(i, _)| *i)
                .collect::<Vec<_>>(),
            [2, 9]
        );
        assert!(edge.locate(&[(0, line(1., 8., 2.))], bounds, true).is_err());
        Ok(())
    }
}
