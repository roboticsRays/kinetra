//! A face is a trimmed region, not the convex hull of its display triangles.
use super::*;
use cad_values::{Loop2, Plane, Region2, Seg2};
use solidcraft_engine::{geom::prelude::*, kernel::PlanarPiece};

fn face_region(part: &Part, id: u32, frame: Frame) -> Result<Region2> {
    let body = part.pick_geometry()?;
    let plane = Plane {
        origin: frame[3].into(),
        x: frame[0].into(),
        y: frame[1].into(),
    };
    let loops = body
        .topology()
        .face_edge_loops(id as usize)
        .ok_or("Не найдены границы плоской грани")?;
    let ids: Vec<_> = loops.iter().flatten().map(|&(e, _)| e as usize).collect();
    if ids.is_empty() || ids.len() > 4096 {
        return Err("Проверьте число рёбер грани".into());
    }
    let mut pieces = body.planar_edges(&plane, &ids).into_iter();
    let mut rings = Vec::new();
    for ring in loops {
        let mut segs = Vec::new();
        for (_, forward) in ring {
            let first = segs.len();
            for piece in pieces
                .next()
                .flatten()
                .ok_or("Не удалось перенести ребро в плоскость грани")?
            {
                match piece {
                    PlanarPiece::Seg(s) => segs.push(s),
                    PlanarPiece::Spline(s) => {
                        let n = sketch::Nurbs {
                            knots: s.knots,
                            weights: s.weights,
                        };
                        segs.extend(
                            n.segs(&s.points, u8::try_from(s.degree)?)
                                .ok_or("Сплайн грани не поддерживается")?,
                        );
                    }
                }
            }
            if !forward {
                segs[first..].reverse();
                for s in &mut segs[first..] {
                    *s = s.reversed();
                }
            }
        }
        rings.push(Loop2 { segs });
    }
    let largest = rings
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.signed_area().abs().total_cmp(&b.signed_area().abs()))
        .ok_or("Нет контура грани")?
        .0;
    let outer = rings.remove(largest).ccw();
    Ok(Region2 {
        outer,
        holes: rings.into_iter().map(|h| h.ccw().reversed()).collect(),
    })
}

// Rebuild profile metadata from just the saved contours. Stable per-loop keys
// let the normal region selector resolve the same choices on a later edit.
pub(in crate::editor) fn face_profiles(regions: &[Region2]) -> Result<Vec<sketch::Profile>> {
    if regions.len() > 128 {
        return Err("Слишком много граней профиля".into());
    }
    regions
        .iter()
        .enumerate()
        .map(|(i, r)| {
            for ring in std::iter::once(&r.outer).chain(&r.holes) {
                if ring.segs.is_empty()
                    || ring.segs.len() > 16384
                    || ring
                        .segs
                        .iter()
                        .any(|s| matches!(s,Seg2::Bezier{n,..} if !(4..=9).contains(n)))
                {
                    return Err("Повреждён контур грани".into());
                }
                for (s, next) in ring.segs.iter().zip(ring.segs.iter().cycle().skip(1)) {
                    let a = s.end();
                    let b = next.start();
                    if (a.x - b.x).hypot(a.y - b.y) > 1e-5 {
                        return Err("Разрыв в контуре грани".into());
                    }
                }
            }
            let area = r.area();
            if !area.is_finite() || area <= 1e-10 {
                return Err("Недопустимая площадь грани".into());
            }
            let holes: Vec<_> = (0..r.holes.len())
                .map(|j| vec![format!("face-{i}-hole-{j}")])
                .collect();
            // Profile's acceleration caches are private and intentionally skipped by serde.
            Ok(serde_json::from_value(
                serde_json::json!({"region":r,"area":area,
          "centroid":r.centroid(),"outer_curves":[format!("face-{i}")],"hole_curves":holes}),
            )?)
        })
        .collect()
}

impl Command {
    pub(super) fn using_faces(&self) -> bool {
        self.source
            .book
            .as_ref()
            .is_some_and(|b| !b.face_regions.is_empty())
    }
    pub(super) fn select_face(&mut self, doc: &Document, i: usize, id: u32) -> Result<()> {
        if self.edit.is_some() || self.is_revolve() {
            return Err("Завершите редактирование профиля".into());
        }
        let part = doc
            .parts
            .get(i)
            .filter(|_| !doc.hidden.contains(&i))
            .ok_or("Выберите видимое тело")?;
        if let Some(k) = self.face_ids.iter().position(|&q| q == (i, id)) {
            self.toggle(k);
            return Ok(());
        }
        if part.pick_geometry()?.planar_face(id as usize).is_none() {
            return Err("Для выдавливания выберите плоскую грань. Для криволинейной поверхности используйте «Смещение грани».".into());
        }
        let support = Support::pick(&part.mesh, id)?;
        let add = self.using_faces() && !self.input.selected.is_empty();
        let frame = if add { self.frame } else { support.frame };
        if add
            && (dot(support.frame[2], frame[2]).abs() < 1. - 1e-8
                || dot(minus(support.frame[3], frame[3]), frame[2]).abs() > 1e-6)
        {
            return Err(
                "Грани должны лежать в одной плоскости. Снимите текущий выбор для смены плоскости."
                    .into(),
            );
        }
        let mut book = if add {
            self.source.book.clone().unwrap()
        } else {
            atelier::Book::default()
        };
        book.face_regions.push(face_region(part, id, frame)?);
        let profiles = book.pull_regions()?;
        let paths = Self::profile_paths(&book, &profiles);
        if !add {
            self.face_ids.clear();
            self.input.selected.clear();
            self.input.linked = false;
            self.input.params.limits = [None, None];
            self.input.to = [false, false];
            self.input.target = Some(i);
            self.input.expressions = Default::default();
            self.initial.linked = false;
        }
        self.sketch = None;
        self.face_ids.push((i, id));
        self.source = Profile {
            tool: Tool::Poly,
            mount: Some(frame),
            book: Some(book),
            ..Default::default()
        };
        self.frame = frame;
        self.bounds = scene::bounds(doc, &paths, frame);
        self.paths = paths;
        self.profiles = profiles;
        self.previous = None;
        self.preview = None;
        self.render = None;
        self.toggle(self.profiles.len() - 1);
        Ok(())
    }
}
