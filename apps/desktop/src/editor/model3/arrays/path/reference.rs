//! Persistent references for directions, rotation axes and paths.
use super::*;
use solidcraft_engine::kernel::api::body_values::EdgeCurveKind;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Binding {
    source: Source,
    reversed: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Source {
    Datum {
        id: u64,
    },
    Frame {
        index: usize,
    },
    Face {
        body: u64,
        face: usize,
        shape: u8,
        point: P,
        direction: P,
    },
    Sketch {
        id: u64,
        curve: String,
        segment: Option<usize>,
    },
    Edge {
        body: u64,
        edge: usize,
        faces: Vec<u32>,
        kind: u8,
        witness: [P; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        local: Option<[P; 3]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        circle: Option<(P, P, f64)>,
    },
}
fn family(kind: EdgeCurveKind) -> u8 {
    match kind {
        EdgeCurveKind::Line => 0,
        EdgeCurveKind::Circle { .. } => 1,
        EdgeCurveKind::Polyline => 2,
        EdgeCurveKind::Ellipse => 3,
        EdgeCurveKind::Spline => 4,
        _ => 5,
    }
}
// The same box edge or cylinder rim keeps its relative location as the
// dimensions change. Store the witness in part coordinates, not screen space.
fn witness(part: &Part, line: &[P]) -> [P; 3] {
    let inv = Pose::default().relative(part.spec.component.pose);
    let point = |q| {
        let local = inv.point(q);
        let Some((lo, hi)) = part.local_box else {
            return local;
        };
        std::array::from_fn(|i| (local[i] - lo[i]) / (hi[i] - lo[i]).max(1e-8))
    };
    let n = line.len();
    let mid = add(point(line[(n - 1) / 2]), point(line[n / 2]), 1.).map(|x| x * 0.5);
    [point(line[0]), mid, point(line[n - 1])]
}
fn discrepancy(a: &[P; 3], b: &[P; 3]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| length(add(x, y, -1.)))
        .fold(0., f64::max)
}
impl Binding {
    pub fn frame(index: usize) -> Self {
        Self {
            source: Source::Frame { index },
            reversed: false,
        }
    }
    pub fn datum() -> Self {
        Self {
            source: Source::Datum { id: 0 },
            reversed: false,
        }
    }
    pub(in crate::editor) fn axis_id(&self) -> Option<u64> {
        if let Source::Datum { id } = self.source {
            Some(id)
        } else {
            None
        }
    }
    pub(in crate::editor) fn is_frame(&self) -> bool {
        matches!(self.source, Source::Frame { .. })
    }
    pub fn curve(id: u64, curve: String, segment: Option<usize>) -> Self {
        Self {
            source: Source::Sketch { id, curve, segment },
            reversed: false,
        }
    }
    pub fn edge(part: &Part, edge: usize, faces: &[u32], kind: EdgeCurveKind, line: &[P]) -> Self {
        let mut faces = faces.to_vec();
        faces.sort_unstable();
        let inv = Pose::default().relative(part.spec.component.pose);
        let n = line.len();
        let mid = add(line[(n - 1) / 2], line[n / 2], 1.).map(|x| x * 0.5);
        let circle = match kind {
            EdgeCurveKind::Circle {
                center, axis, span, ..
            } => Some((
                inv.point([center.x, center.y, center.z]),
                inv.dir([axis.x, axis.y, axis.z]),
                span,
            )),
            _ => None,
        };
        Self {
            source: Source::Edge {
                body: part.spec.model_id,
                edge,
                faces,
                kind: family(kind),
                witness: witness(part, line),
                local: Some([line[0], mid, line[n - 1]].map(|p| inv.point(p))),
                circle,
            },
            reversed: false,
        }
    }
    pub fn reverse(&mut self) {
        self.reversed = !self.reversed;
    }
    pub fn body(&self) -> Option<u64> {
        if let Source::Edge { body, .. } | Source::Face { body, .. } = self.source {
            Some(body)
        } else {
            None
        }
    }
    pub fn sketch(&self) -> Option<u64> {
        if let Source::Sketch { id, .. } = self.source {
            Some(id)
        } else {
            None
        }
    }
    pub(super) fn resolve(&self, d: &Document, path_mode: bool) -> Result<Guide> {
        let mut guide = match &self.source {
            Source::Datum { id } => {
                let (name, origin, dir) = d.views.pattern_axis(*id).ok_or(
                    "Массив использует вспомогательную ось. Сначала смените опору массива.",
                )?;
                Guide {
                    binding: Some(self.clone()),
                    title: name.into(),
                    origin,
                    dir,
                    line: vec![add(origin, dir, -30.), add(origin, dir, 30.)],
                    circle: None,
                }
            }
            Source::Frame { index } => {
                let (origin, dirs) = d.local_frame();
                let dir = *dirs.get(*index).ok_or("Не найдена ось системы координат")?;
                Guide {
                    binding: Some(self.clone()),
                    title: ["X", "Y", "Z"][*index].into(),
                    origin,
                    dir,
                    line: vec![],
                    circle: None,
                }
            }
            Source::Face {
                body,
                face,
                shape,
                point,
                direction,
            } => {
                let i = d.row_id(*body).ok_or("Не найдено тело с осью массива")?;
                let part = &d.parts[i];
                let pose = part.spec.component.pose;
                let mark = pose.point(*point);
                let mut candidates = Vec::new();
                for j in 0..part.pick_geometry()?.face_count() {
                    let Some(mut g) = Guide::surface_axis(d, i, j, mark) else {
                        continue;
                    };
                    let Some(Binding {
                        source: Source::Face { shape: k, .. },
                        ..
                    }) = g.binding.as_ref()
                    else {
                        continue;
                    };
                    if k != shape {
                        continue;
                    }
                    // A split into several coaxial faces still defines
                    // exactly one axis. Preserve its handedness.
                    if dot(g.dir, pose.dir(*direction)) < 0. {
                        g.dir = g.dir.map(|x| -x);
                        if let Some(Binding {
                            source:
                                Source::Face {
                                    direction: axis, ..
                                },
                            ..
                        }) = &mut g.binding
                        {
                            *axis = axis.map(|x| -x);
                        }
                    }
                    let err = length(add(g.origin, mark, -1.))
                        + length(add(g.dir, pose.dir(*direction), -1.));
                    if err < 1e-6 {
                        candidates.push((if j == *face { 0.0_f64 } else { 1. }, g));
                    }
                }
                candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
                candidates
                    .into_iter()
                    .next()
                    .ok_or("Грань с осью массива больше не существует")?
                    .1
            }
            Source::Sketch { id, curve, segment } => {
                let sketch = d
                    .sketches
                    .iter()
                    .find(|p| p.model_id == *id)
                    .ok_or("Не найден направляющий эскиз массива")?;
                let (_,points)=sketch.pattern_curves()?.into_iter().find(|(key,_)|key==curve)
                    .ok_or("Направляющая кривая массива удалена. Измените опору массива перед удалением.")?;
                let path = if let Some(i) = segment {
                    points
                        .windows(2)
                        .nth(*i)
                        .ok_or("Отрезок траектории массива удалён")?
                } else {
                    points.as_slice()
                };
                sketch_guide(self.clone(), path)?
            }
            Source::Edge {
                body,
                edge,
                faces,
                kind,
                witness: old,
                local: old_local,
                circle: old_circle,
            } => {
                let row = d
                    .row_id(*body)
                    .ok_or("Не найдено тело с направляющей массива")?;
                let mut candidates = Vec::new();
                for guide in edge_guides(d, row)? {
                    let Some(Binding {
                        source:
                            Source::Edge {
                                edge: j,
                                faces: f,
                                kind: k,
                                witness: new,
                                local: new_local,
                                circle: new_circle,
                                ..
                            },
                        ..
                    }) = &guide.binding
                    else {
                        continue;
                    };
                    if k != kind {
                        continue;
                    }
                    use crate::editor::topology::{EPS, carries_middle, overlap, same};
                    let mut forward = discrepancy(old, new);
                    let mut reverse = discrepancy(old, &[new[2], new[1], new[0]]);
                    let mut middle = None;
                    if *kind == 0 {
                        middle = overlap([old[0], old[2]], [new[0], new[2]])
                            .filter(|&t| carries_middle(t));
                    }
                    if let (Some(a), Some(b)) = (old_local, new_local) {
                        forward = forward.min(discrepancy(a, b));
                        reverse = reverse.min(discrepancy(a, &[b[2], b[1], b[0]]));
                        if *kind == 0 {
                            middle = overlap([a[0], a[2]], [b[0], b[2]])
                                .filter(|&t| carries_middle(t))
                                .or(middle);
                        }
                    }
                    let error = forward.min(reverse);
                    let mut flip = reverse + 1e-8 < forward;
                    let score = if error <= EPS {
                        0.
                    } else if let Some([a, b]) = middle {
                        flip = b < a;
                        1.
                    } else if let (Some((a, u, s)), Some((b, v, t))) = (old_circle, new_circle)
                        && same(*a, *b)
                        && dot(*u, *v).abs() > 1. - EPS
                        && (s.abs() - t.abs()).abs() < EPS
                    {
                        flip = dot(*u, *v) * s * t < 0.;
                        1.
                    } else if old_local.is_none() && f == faces && j == edge && error < 0.15 {
                        2.
                    } else {
                        continue;
                    };
                    candidates.push((score as f64, flip, guide));
                }
                candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
                if candidates.len() > 1 && (candidates[1].0 - candidates[0].0).abs() < 1e-9 {
                    return Err(
                        "Направляющее ребро массива неоднозначно. Уточните опору массива.".into(),
                    );
                }
                let (_, flip, mut found) = candidates.into_iter().next().ok_or(
                    "Потеряно направляющее ребро. Измените опору массива перед удалением ребра.",
                )?;
                if let Some(b) = &mut found.binding {
                    b.reversed = self.reversed ^ flip;
                }
                found
            }
        };
        if guide.binding.as_ref().is_some_and(|b| b.reversed) {
            guide.line.reverse();
        }
        if !path_mode {
            if guide.circle.is_some() {
                guide.title = guide.title.replacen("Ребро · ", "Ось дуги · ", 1);
            } else if !guide.line.is_empty() && self.axis_id().is_none() {
                let [a, b] = guide.line.as_slice() else {
                    return Err("Направление массива должно быть прямым".into());
                };
                guide.origin = *a;
                guide.dir =
                    unit(add(*b, *a, -1.)).ok_or("Направляющая массива имеет нулевую длину")?;
            }
        }
        Ok(guide)
    }
}
impl Guide {
    pub(in crate::editor) fn surface_axis(
        doc: &Document,
        i: usize,
        face: usize,
        mark: P,
    ) -> Option<Self> {
        use solidcraft_engine::kernel::{self, FaceSurface};
        let part = &doc.parts[i];
        let (a, v, shape) = match kernel::face_surface(part.pick_geometry().ok()?, face)? {
            FaceSurface::Cylinder { origin, axis, .. } => (origin, axis, 0),
            FaceSurface::Cone { apex, axis, .. } => (apex, axis, 1),
            FaceSurface::Torus { center, axis, .. } => (center, axis, 2),
            _ => return None,
        };
        let dir = unit([v.x, v.y, v.z])?;
        let o = [a.x, a.y, a.z];
        let origin = add(o, dir, dot(dir, add(mark, o, -1.)));
        let inv = Pose::default().relative(part.spec.component.pose);
        let source = Source::Face {
            body: part.spec.model_id,
            face,
            shape,
            point: inv.point(origin),
            direction: inv.dir(dir),
        };
        Some(Self {
            binding: Some(Binding {
                source,
                reversed: false,
            }),
            title: format!("Ось грани · {}", doc.name(i)),
            origin,
            dir,
            line: vec![],
            circle: None,
        })
    }
}
impl Definition {
    pub(in crate::editor) fn pin_axes(&mut self, doc: &mut Document) -> Result<()> {
        for g in self.guides.iter_mut().flatten() {
            if let Some(Binding {
                source: Source::Datum { id },
                ..
            }) = &mut g.binding
                && *id == 0
            {
                *id = doc.views.pin_pattern_axis(&g.title)?;
            }
        }
        Ok(())
    }
}
fn sketch_guide(binding: Binding, points: &[[f32; 3]]) -> Result<Guide> {
    let line: Vec<P> = points.iter().map(|q| q.map(f64::from)).collect();
    let origin = *line.first().ok_or("Нет точек траектории")?;
    let dir = line
        .iter()
        .find_map(|&p| unit(add(p, origin, -1.)))
        .ok_or("Нулевая длина траектории")?;
    Ok(Guide {
        binding: Some(binding),
        title: "Линия эскиза".into(),
        origin,
        dir,
        line,
        circle: None,
    })
}
fn edge_guides(d: &Document, row: usize) -> Result<Vec<Guide>> {
    let part = &d.parts[row];
    let b = part.pick_geometry()?;
    let name = d.name(row);
    let mut out = Vec::new();
    for (j, (faces, pts)) in b.edge_faces_and_points().into_iter().enumerate() {
        if pts.len() < 2 || part.mesh.seams.get(j) == Some(&true) {
            continue;
        }
        let line: Vec<_> = pts.iter().map(|q| [q.x, q.y, q.z]).collect();
        let kind = b.edge_curve_kind(j);
        let (origin, dir, circle) = match kind {
            EdgeCurveKind::Circle {
                center,
                axis,
                radius,
                span,
            } => (
                [center.x, center.y, center.z],
                [axis.x, axis.y, axis.z],
                Some((radius, span)),
            ),
            _ => {
                let Some(dir) = unit(add(line[1], line[0], -1.)) else {
                    continue;
                };
                (line[0], dir, None)
            }
        };
        out.push(Guide {
            binding: Some(Binding::edge(part, j, &faces, kind, &line)),
            title: format!("Ребро · {name}"),
            origin,
            dir,
            line,
            circle,
        });
    }
    Ok(out)
}

// Older interactive patterns saved only the picked polyline. Migrate
// exclusively when its complete geometry identifies exactly one source.
impl Document {
    fn match_old_guide(&self, owner: u64, old: &Guide) -> Option<Binding> {
        let mut matches = Vec::new();
        let mut consider = |mut binding: Binding, points: &[P]| {
            if points.len() != old.line.len() || points.len() < 2 {
                return;
            }
            let close = |(a, b): (&P, &P)| length(add(*a, *b, -1.)) <= 1e-6;
            if !old.line.iter().zip(points).all(close) {
                if !old.line.iter().zip(points.iter().rev()).all(close) {
                    return;
                }
                binding.reverse();
            }
            matches.push(binding);
        };
        if old.title == "Линия эскиза" {
            for s in &self.sketches {
                for (id, samples) in s.pattern_curves().ok()? {
                    let points: Vec<_> = samples.iter().map(|q| q.map(f64::from)).collect();
                    if s.book.is_none() {
                        for (i, pair) in points.windows(2).enumerate() {
                            consider(Binding::curve(s.model_id, id.clone(), Some(i)), pair);
                        }
                    } else {
                        consider(Binding::curve(s.model_id, id, None), &points);
                    }
                }
            }
        } else if old.title.starts_with("Ребро · ") || old.title.starts_with("Ось дуги · ")
        {
            for (i, p) in self.parts.iter().enumerate() {
                if p.spec.pattern_owner() == Some(owner) {
                    continue;
                }
                for g in edge_guides(self, i).ok()? {
                    if g.circle.is_some() == old.circle.is_some() {
                        consider(g.binding?, &g.line);
                    }
                }
            }
        } else if old.title.starts_with("Ось грани · ") {
            for (i, p) in self.parts.iter().enumerate() {
                if p.spec.pattern_owner() == Some(owner) {
                    continue;
                }
                for j in 0..p.pick_geometry().ok()?.face_count() {
                    if let Some(g) = Guide::surface_axis(self, i, j, old.origin)
                        && length(add(g.origin, old.origin, -1.)) <= 1e-6
                        && dot(g.dir, old.dir) > 1. - 1e-8
                    {
                        matches.push(g.binding?);
                    }
                }
            }
        } else if old.line.len() == 2
            && self.datum_axes().any(|(name, o, dir)| {
                name == old.title
                    && length(add(o, old.origin, -1.)) <= 1e-6
                    && dot(dir, old.dir) > 1. - 1e-8
            })
        {
            matches.push(Binding::datum());
        }
        if matches.len() == 1 {
            matches.pop()
        } else {
            None
        }
    }

    pub(in crate::editor) fn recover_pattern_guides(&mut self) {
        for i in 0..self.parts.len() {
            let Some(link) = self.parts[i].spec.array_link() else {
                continue;
            };
            let Some(def) = &link.definition else {
                continue;
            };
            let mut next = None;
            for (slot, g) in def.guides.iter().enumerate() {
                if let Some(old) = g
                    && old.binding.is_none()
                    && let Some(binding) = self.match_old_guide(link.owner, old)
                {
                    let updated = next.get_or_insert_with(|| def.clone());
                    updated.guides[slot].as_mut().unwrap().binding = Some(binding);
                }
            }
            let Some(mut next) = next else {
                continue;
            };
            // Do not introduce a cycle in a working old project.
            let mut trial = self.clone();
            if next.pin_axes(&mut trial).is_err() {
                continue;
            }
            let mut spec = self.parts[i].spec.clone();
            let link = Rc::make_mut(spec.base.as_mut().unwrap().array.as_mut().unwrap());
            link.definition = Some(next);
            if let Ok(part) = trial.make_instance_or_part(spec) {
                trial.parts[i] = Rc::new(part);
                if trial.solve().is_ok() {
                    *self = trial;
                }
            }
        }
    }
}

impl Document {
    pub(in crate::editor) fn pattern_axis_count(&self) -> usize {
        self.parts
            .iter()
            .filter_map(|p| p.spec.base.as_ref())
            .flat_map(|op| op.pattern_bindings())
            .filter_map(Binding::axis_id)
            .count()
    }
    pub(in crate::editor) fn pattern_axes_dirty(&self) -> Result<bool> {
        let mut dirty = false;
        for part in &self.parts {
            let Some(link) = part.spec.array_link() else {
                continue;
            };
            let Some(def) = &link.definition else {
                continue;
            };
            for guide in def.guides.iter().flatten() {
                let Some(binding) = &guide.binding else {
                    continue;
                };
                if binding.axis_id().is_none() {
                    continue;
                }
                let current = binding.resolve(self, false)?;
                let outputs = self
                    .pattern_rows(link.owner)
                    .into_iter()
                    .map(|i| self.parts[i].spec.model_id)
                    .collect();
                if self
                    .views
                    .related_datums(&outputs, None)
                    .contains(current.title.as_str())
                {
                    return Err(
                        "Ось массива не может зависеть от его собственных экземпляров".into(),
                    );
                }
                dirty |= current != *guide;
            }
        }
        Ok(dirty)
    }
}

impl Binding {
    pub(super) fn face_source(&self)->bool {matches!(self.source,Source::Face{..})}
}
impl Document {
    pub(in crate::editor) fn repair_guide(&mut self,owner:u64,index:usize,part:&Part,hit:viewport::Hit,edge:Option<usize>)->Result<()> {
        let row=self.row_id(part.spec.model_id).ok_or("Направляющая удалена")?;
        let mut def=self.pattern_definition(owner).ok_or("Массив удалён")?.clone();
        let old=def.guides.get(index).and_then(Option::as_ref).and_then(|g|g.binding.as_ref()).ok_or("Нет направляющей")?;
        let mut binding=if let Some(edge)=edge {
            edge_guides(self,row)?.into_iter().filter_map(|g|g.binding).find(|b|matches!(b.source,Source::Edge{edge:e,..} if e==edge))
        }else{
            Guide::surface_axis(self,row,hit.id as usize,hit.point).and_then(|g|g.binding)
        }.ok_or("Выберите геометрическое ребро или осевую поверхность")?;
        binding.reversed=old.reversed;
        let path=def.kind=="pattern.path";
        let current=binding.resolve(self,path)?;
        def.path_cache=Default::default();
        if path{ def.rebuild_route(current)?; } else {def.guides[index]=Some(current);}
        def.check()?;
        if let Some(empty)=self.views.empty_patterns.get_mut(&owner){*empty=def;return Ok(())}
        let p=self.parts.iter_mut().find(|p|p.spec.array_link().is_some_and(|l|l.owner==owner && l.definition.is_some())).ok_or("Не найдено определение массива")?;
        let mut spec=p.spec.clone();
        let link=spec.base.as_mut().and_then(|op|op.array.as_mut()).ok_or("Нет связи массива")?;
        Rc::make_mut(link).definition=Some(def);
        *p=Rc::new(p.with_local_geometry(spec)?);
        Ok(())
    }
}
