use super::*;
type V = [f64; 3];
type Basis = [V; 4];
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: V, b: V) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(v: V) -> V {
    let l = dot(v, v).sqrt();
    v.map(|a| a / l)
}
fn triangles(m: &Mesh, id: u32) -> impl Iterator<Item = [V; 3]> + '_ {
    m.triangles
        .iter()
        .zip(&m.tri_face)
        .filter(move |(_, f)| **f == id)
        .map(|(t, _)| {
            t.map(|i| {
                let p = m.positions[i as usize];
                [p.x, p.y, p.z]
            })
        })
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Feature {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<extrusion::Params>,
    #[serde(default)]
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book: Option<atelier::Book>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<constraints::Rule>,
    pub frame: Basis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub witness: Option<Pt>,
    // Only a verified outer support can follow a parallel displacement.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outer_support: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve: Option<Box<PatchSamples>>,
    pub cut: bool,
    pub tool: Tool,
    pub points: Vec<Pt>,
    pub depth: f64,
}
impl Feature {
    pub(super) fn base_plane(&self, base: &Mesh) -> Option<f64> {
        (self.pull.is_none() && self.witness.is_some())
            .then(|| PlaneAnchor::extent(base, self.frame[2]))
    }

    pub(super) fn refresh_support(&mut self, mesh: &Mesh, base: Option<f64>, earlier:&[Self], suppressed:&[usize]) -> Result<()> {
        let [u,v,n,o]=self.frame;
        let producer=self.reserve.as_ref().and_then(|s|s.cap);
        let caps=|| earlier.iter().enumerate().filter(|(i,f)| {
            !suppressed.contains(i) && f.pull.is_none() && dot(n,f.frame[2])>0.999999
        }).map(|(_,f)|f);
        let level=|f:&Self| dot(n,f.frame[3])+if f.cut{-f.depth}else{f.depth};
        let delta=if let Some(id)=producer {
            let parent=caps().find(|f| f.id==id).ok_or("Недоступен шаг, создавший торец. Выберите новую грань")?;
            level(parent)-dot(n,o)
        }else if self.outer_support {
            base.map_or(0.,|extent|extent-dot(n,o))
        }else{0.};
        let next=if delta.abs()>1e-5 {
            [u,v,n,std::array::from_fn(|i|o[i]+delta*n[i])]
        }else{self.frame};
        let (support,w)=if let Some(w)=self.witness {
            let (support,w)=Support::recover(mesh,next,w,None,self.reserve.as_deref())?;
            (support,Some(w))
        }else{
            (Support::restore(mesh,next,None)?,None)
        };
        let outer=producer.is_none() && base.is_some_and(|extent|(extent-dot(n,next[3])).abs()<1e-5);
        let mut cap=producer;
        if !outer && cap.is_none() && !earlier.is_empty() && let Some([a,b])=w.or_else(||support.witness()) {
            let point:V=std::array::from_fn(|i|next[3][i]+a*u[i]+b*v[i]);
            let mut candidates=caps().filter(|f|(level(f)-dot(n,point)).abs()<1e-5 && f.inside_cap(point));
            if let Some(parent)=candidates.next() && candidates.next().is_none(){cap=Some(parent.id);}
        }
        let point=if cap.is_some(){w.or_else(||support.witness())}else{w};
        if let Some(p)=point {
            if self.reserve.is_none() || self.witness!=point {self.reserve=Some(Box::new(support.samples(p)));}
            if let Some(samples)=&mut self.reserve {samples.cap=cap;}
        }
        self.witness=point;
        self.frame=next;
        self.outer_support=outer;
        Ok(())
    }

    fn inside_cap(&self,p:V)->bool {
        // Old face sketches store their contour directly. Do not infer the
        // inside of a sketch with islands from its bounding rectangle.
        if self.book.is_some() || self.points.len()<2 {return false;}
        let [u,v,_,o]=self.frame;
        let [x,y]=[dot(u,sub(p,o)),dot(v,sub(p,o))];
        if self.tool==Tool::Circle {
            let [a,b]=self.points[0];
            return (x-a).hypot(y-b)<(self.points[1][0]-a).hypot(self.points[1][1]-b)-1e-6;
        }
        let path=self.profile().outline();
        path.iter().zip(path.iter().cycle().skip(1)).fold(false,|inside,(&[a,b],&[c,d])|{
            inside ^ ((b>y)!=(d>y) && x<a+(c-a)*(y-b)/(d-b))
        })
    }

    pub fn name(&self) -> &'static str {
        if self.pull.as_ref().is_some_and(|p| p.is_revolve()) {
            return if self.cut {
                "Вырез вращением"
            } else {
                "Добавление вращением"
            };
        }
        if self.cut {
            "Вырез"
        } else {
            "Добавление"
        }
    }
    pub fn profile(&self) -> Profile {
        Profile {
            book: self.book.clone(),
            tool: self.tool,
            points: self.points.clone(),
            rules: self.rules.clone(),
            depth: self.depth,
            ..Profile::default()
        }
    }
}
// Shared by mates and "to object" extrusions. Store it in the target's
// local frame so rigid motion does not change the identity of a patch.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct PlaneAnchor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reserve: Option<Box<PatchSamples>>,
    frame: Basis,
    witness: Pt,
    outer: bool,
}
fn valid_frame(frame: Basis) -> bool {
    let [u, v, normal, _] = frame;
    !(!frame.iter().flatten().all(|n| n.is_finite())
        || [u, v, normal]
            .iter()
            .any(|&a| (dot(a, a) - 1.).abs() > 1e-6)
        || dot(u, v).abs() > 1e-6
        || dot(u, normal).abs() > 1e-6
        || dot(v, normal).abs() > 1e-6
        || dot(cross(u, v), normal) < 0.999999)
}
impl PlaneAnchor {
    pub(in crate::editor) fn original_at(&self, point: Option<V>) -> bool {
        let [u, v, _, o] = self.frame;
        let [x, y] = self.witness;
        point
            .is_some_and(|p| topology::same(p, std::array::from_fn(|j| o[j] + x * u[j] + y * v[j])))
    }
    pub(in crate::editor) fn valid(&self) -> bool {
        valid_frame(self.frame) && self.witness.iter().all(|v| v.is_finite())
    }
    fn extent(m: &Mesh, n: V) -> f64 {
        m.positions
            .iter()
            .map(|p| dot(n, [p.x, p.y, p.z]))
            .fold(f64::NEG_INFINITY, f64::max)
    }
    pub(in crate::editor) fn capture(m: &Mesh, id: u32) -> Result<Self> {
        Self::capture_at(m, id, None)
    }
    pub(in crate::editor) fn capture_mount(m: &Mesh, id: u32) -> Result<Self> {
        let mut mount = Self::capture(m, id)?;
        mount.reserve = None;
        Ok(mount)
    }
    pub(in crate::editor) fn capture_at(m: &Mesh, id: u32, at: Option<V>) -> Result<Self> {
        let s = Support::pick(m, id)?;
        let [u, v, n, o] = s.frame;
        let witness = if let Some(q) = at {
            let d = sub(q, o);
            let xy = [dot(u, d), dot(v, d)];
            if dot(n, d).abs() > 1e-5 || !s.contains(xy) {
                return Err("Укажите точку внутри плоской грани, вдали от кромки".into());
            }
            xy
        } else {
            s.witness().ok_or("На грани нет внутренней точки")?
        };
        Ok(Self {
            frame: s.frame,
            reserve: at.is_none().then(|| Box::new(s.samples(witness))),
            witness,
            outer: (Self::extent(m, n) - dot(n, o)).abs() < 1e-5,
        })
    }
    pub(in crate::editor) fn resolve(&self, m: &Mesh) -> Result<u32> {
        Ok(self.resolve_point(m)?.0)
    }
    pub(in crate::editor) fn resolve_point(&self, m: &Mesh) -> Result<(u32, V)> {
        let [u, v, n, o] = self.frame;
        let shifted = if self.outer {
            let delta = Self::extent(m, n) - dot(o, n);
            (delta.abs() > 1e-5).then(|| [u, v, n, std::array::from_fn(|i| o[i] + n[i] * delta)])
        } else {
            None
        };
        let (patch, [x, y]) = Support::recover(
            m,
            self.frame,
            self.witness,
            shifted,
            self.reserve.as_deref(),
        )?;
        let q = std::array::from_fn(|i| patch.frame[3][i] + u[i] * x + v[i] * y);
        Ok((patch.id, q))
    }
}
#[derive(Clone)]
pub(super) struct Support {
    pub id: u32,
    pub frame: Basis,
    pub patches: Vec<[Pt; 3]>,
    pub edges: Vec<Vec<Pt>>,
}
fn side(a: Pt, b: Pt, p: Pt) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}
// Spare witnesses are generated only on material of the original trimmed
// face. The user's explicit mate point must never slide to a spare witness.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct PatchSamples {
    original: Pt,
    points: Vec<Pt>,
    // An extrusion end belongs to its producing stage, not to the stock's
    // extreme plane. Remember the producer only after a unique match.
    #[serde(default,skip_serializing_if="Option::is_none")]
    cap:Option<u64>,
}
impl Support {
    fn samples(&self, original: Pt) -> PatchSamples {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in self.patches.iter().flatten() {
            for j in 0..2 {
                lo[j] = lo[j].min(p[j]);
                hi[j] = hi[j].max(p[j]);
            }
        }
        let mut points = Vec::new();
        for x in [0.2, 0.5, 0.8] {
            for y in [0.2, 0.5, 0.8] {
                let p = std::array::from_fn(|j| lo[j] + [x, y][j] * (hi[j] - lo[j]));
                if self.contains(p) {
                    points.push(p);
                }
            }
        }
        PatchSamples { original, points, cap:None }
    }

    fn recover(
        m: &Mesh,
        frame: Basis,
        w: Pt,
        shifted: Option<Basis>,
        reserve: Option<&PatchSamples>,
    ) -> Result<(Self, Pt)> {
        let error = match Self::restore_mount(m, frame, Some(w), shifted) {
            Ok(patch) => return Ok((patch, w)),
            Err(e) => e,
        };
        let Some(samples) =
            reserve.filter(|s| topology::same(s.original, w) && s.points.len() <= 9)
        else {
            return Err(error);
        };
        // A new hole may consume a generated witness. Require independent
        // corroboration on one surviving patch, never vote across islands.
        let mut chosen = None;
        let mut count = 0;
        for &q in &samples.points {
            if let Ok(patch) = Self::restore_mount(m, frame, Some(q), shifted) {
                if let Some((ref prev, _)) = chosen {
                    let prev: &Support = prev;
                    if prev.id != patch.id {
                        return Err(error);
                    }
                } else {
                    chosen = Some((patch, q));
                }
                count += 1;
            }
        }
        chosen.filter(|_| count >= 2).ok_or(error)
    }

    pub fn pick(m: &Mesh, id: u32) -> Result<Self> {
        // Largest triangle avoids near-degenerate normals along circular boundaries.
        let [a, b, c] = triangles(m, id)
            .max_by(|a, b| {
                let area = |[p, q, r]: [V; 3]| {
                    let v = cross(sub(q, p), sub(r, p));
                    dot(v, v)
                };
                area(*a).total_cmp(&area(*b))
            })
            .ok_or("Грань не найдена")?;
        let n = unit(cross(sub(b, a), sub(c, a)));
        if !n.iter().all(|v| v.is_finite()) {
            return Err("Вырожденная грань".into());
        }
        let u = if n[2].abs() > 0.99999 {
            unit(cross([0., 1., 0.], n))
        } else {
            unit(cross([0., 0., 1.], n))
        };
        let v = cross(n, u);
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in triangles(m, id).flatten() {
            if dot(n, sub(p, a)).abs() > 1e-6 {
                return Err(
                    "Выберите плоскую грань. На криволинейной поверхности эскиз недоступен.".into(),
                );
            }
            for (i, x) in [dot(u, p), dot(v, p)].into_iter().enumerate() {
                lo[i] = lo[i].min(x);
                hi[i] = hi[i].max(x);
            }
        }
        let origin = std::array::from_fn(|i| {
            u[i] * (lo[0] + hi[0]) * 0.5 + v[i] * (lo[1] + hi[1]) * 0.5 + n[i] * dot(a, n)
        });
        Ok(Self::at(m, id, [u, v, n, origin]))
    }
    fn at(m: &Mesh, id: u32, frame: Basis) -> Self {
        let [u, v, _, o] = frame;
        let patches = triangles(m, id)
            .map(|t| t.map(|p| [dot(u, sub(p, o)), dot(v, sub(p, o))]))
            .collect();
        let edges = m
            .edges
            .iter()
            .zip(&m.edge_faces)
            .enumerate()
            .filter(|(i, (_, faces))| faces.contains(&id) && m.seams.get(*i) != Some(&true))
            .map(|(_, (edge, _))| {
                edge.iter()
                    .map(|q| {
                        let d = sub([q.x, q.y, q.z], o);
                        [dot(u, d), dot(v, d)]
                    })
                    .collect()
            })
            .collect();
        Self {
            id,
            frame,
            patches,
            edges,
        }
    }
    // The projected bounding box centre can be in a hole. Keep an interior
    // point of the selected face in its own coordinates, independent of mesh IDs.
    pub fn witness(&self) -> Option<Pt> {
        self.patches
            .iter()
            .max_by(|a, b| {
                let area = |t: &&[Pt; 3]| side(t[0], t[1], t[2]).abs();
                area(a).total_cmp(&area(b))
            })
            .map(|t| std::array::from_fn(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.))
    }
    // The chosen face comes from the current body. Check that the same patch
    // existed immediately before the operation being edited.
    pub(in crate::editor) fn reattach(
        &self,
        base: &Mesh,
        op: &mut Feature,
        world: bool,
    ) -> Result<()> {
        let local = self.witness().ok_or("На грани нет внутренней точки")?;
        let [u, v, n, o] = self.frame;
        let witness_world: V = std::array::from_fn(|i| o[i] + u[i] * local[0] + v[i] * local[1]);
        let frame = if world {
            if dot(n, op.frame[2]) < 0.999999 || dot(n, sub(o, op.frame[3])).abs() > 1e-5 {
                return Err("Мировые координаты можно сохранить только на совпадающей плоскости с той же нормалью".into());
            }
            op.frame
        } else {
            self.frame
        };
        let delta = sub(witness_world, frame[3]);
        let witness = [dot(delta, frame[0]), dot(delta, frame[1])];
        Self::restore(base, frame, Some(witness))?;
        op.frame = frame;
        op.outer_support = false;
        op.witness = Some(witness);
        op.reserve = None;
        Ok(())
    }
    // A witness on a cut edge no longer identifies material on both sides.
    // Count the angle covered by the incident triangles, so an internal mesh
    // diagonal or a vertex introduced by a different tessellation stays valid.
    fn contains(&self, point: Pt) -> bool {
        use std::f64::consts::{PI, TAU};
        if !point.into_iter().all(f64::is_finite) {
            return false;
        }
        let mut covered = 0.;
        for t in &self.patches {
            let area = side(t[0], t[1], t[2]);
            if area.abs() <= 1e-14 {
                continue;
            }
            let weights = [0, 1, 2].map(|i| side(t[(i + 1) % 3], t[(i + 2) % 3], point) / area);
            if weights.iter().any(|&w| w < -1e-9) {
                continue;
            }
            match weights.iter().filter(|&&w| w <= 1e-9).count() {
                0 => return true,
                1 => covered += PI,
                _ => {
                    let Some(i) = weights.iter().position(|&w| w > 0.5) else {
                        continue;
                    };
                    let [x, y] = t[i];
                    let [a, b] = t[(i + 1) % 3];
                    let [c, d] = t[(i + 2) % 3];
                    covered += area.abs().atan2((a - x) * (c - x) + (b - y) * (d - y));
                }
            }
        }
        (covered - TAU).abs() < 1e-7
    }
    pub fn restore(m: &Mesh, frame: Basis, witness: Option<Pt>) -> Result<Self> {
        Self::restore_mount(m, frame, witness, None)
    }
    fn restore_mount(
        m: &Mesh,
        frame: Basis,
        witness: Option<Pt>,
        shifted: Option<Basis>,
    ) -> Result<Self> {
        let [_, _, normal, origin] = frame;
        if !valid_frame(frame) {
            return Err("Повреждена система координат грани".into());
        }
        let mut candidates = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (&id, t) in m.tri_face.iter().zip(&m.triangles) {
            if !seen.insert(id) {
                continue;
            }
            let p = m.positions[t[0] as usize];
            if dot(normal, sub([p.x, p.y, p.z], origin)).abs() > 1e-5 {
                continue;
            }
            if let Ok(s) = Self::pick(m, id)
                && dot(s.frame[2], normal) > 0.999999
                // A slightly rotated wall may still share an entire edge
                // with the former plane. The sketch must lie on the whole
                // trimmed support, regardless of triangle winding or order.
                && triangles(m,id).flatten().all(|q|dot(normal,sub(q,origin)).abs()<=1e-5)
            {
                candidates.push(Self::at(m, id, frame));
            }
        }
        // Follow a height change only if the previous mounting plane has
        // disappeared entirely. A boss may have covered just the witness.
        if candidates.is_empty()
            && let Some(next) = shifted
        {
            return Self::restore(m, next, witness);
        }
        // Even a single remaining coplanar patch can be a different
        // island after a split or a change to an earlier cut.
        if let Some(point) = witness {
            candidates.retain(|c| c.contains(point));
            if candidates.is_empty() {
                return Err("Исходный участок опоры исчез. Перевыберите грань".into());
            }
        }
        if candidates.len() == 1 {
            return Ok(candidates.remove(0));
        }
        if candidates.len() > 1 {
            return Err("Найдено несколько граней в плоскости опоры. Уточните опору".into());
        }
        Err(
            "Опорная плоскость изменилась. Выберите новую грань."
                .into(),
        )
    }
}
pub(super) struct FaceDraft {
    pub support: Support,
    pub cut: bool,
    pub slot: usize,
}
impl Profile {
    pub(in crate::editor) fn remove_feature_at(&mut self, slot: usize) -> Result<()> {
        if slot >= self.features.len() {
            return Err("Нет операции".into());
        }
        for d in &mut self.details {
            if let Kind::Repeat { source, .. } = &mut d.kind {
                if *source == slot {
                    return Err("Сначала удалите зависимый массив или зеркало".into());
                }
                if *source > slot {
                    *source -= 1;
                }
            }
            if d.after > slot {
                d.after -= 1;
            }
        }
        self.suppressed.retain(|i| *i != slot);
        for i in &mut self.suppressed {
            if *i > slot {
                *i -= 1
            }
        }
        self.before_remove(self.features[slot].id);
        self.features.remove(slot);

        Ok(())
    }
}
impl Editor {
    pub(super) fn start_face(&mut self, cut: bool, tool: Tool) {
        if !self.begin_edit() {
            return;
        }
        let (Some(support), Some(i)) = (self.face.clone(), self.doc.selected) else {
            return;
        };
        let slot = self.doc.parts[i].spec.features.len();
        let mut d = Draft::new(
            Profile {
                tool,
                depth: 5.,
                ..Profile::default()
            },
            Some(i),
        );
        d.on_face = Some(FaceDraft { support, cut, slot });
        d.fit();
        self.draft = Some(d);
        self.message.clear();
    }
    pub(super) fn revise(&mut self, i: usize, slot: usize, remove: bool) -> Result<()> {
        self.take_edit()?;
        if !remove && self.doc.parts[i].spec.features[slot].pull.is_some() {
            self.begin_pull(Some((i, Some(slot))));
            return Ok(());
        }
        let mut spec = self.doc.parts[i].spec.clone();
        if remove {
            if self.preview_tree_removal([spec.model_id, spec.features[slot].id])? {
                return Ok(());
            }
            spec.remove_feature_at(slot)?;
            let part = spec.make()?;
            let mut next = self.doc.clone();
            next.parts[i] = Rc::new(part);
            next.selected = Some(i);
            next.solve()?;
            self.change(next);
            self.message = "Операция удалена".into();
        } else {
            let f = spec.features[slot].clone();
            spec.resume_at = None;
            spec.features.truncate(slot);
            spec.suppressed.retain(|&i| i < slot);
            spec.details.retain(|d| d.after <= slot);
            let base = spec.make()?;
            let support = Support::restore(base.local(), f.frame, f.witness)?;
            let mut d = Draft::new(f.profile(), Some(i));
            d.on_face = Some(FaceDraft {
                support,
                cut: f.cut,
                slot,
            });
            d.fit();
            self.doc.selected = Some(i);
            self.face = None;
            self.texture = None;
            self.draft = Some(d);
            self.message.clear();
        }
        Ok(())
    }
    pub(super) fn result_spec(&self, d: &Draft) -> Profile {
        if let Some(fd) = &d.on_face {
            let mut p = self.doc.parts[d.index.unwrap()].spec.clone();
            let op = Feature {
                outer_support: false,
                reserve: None,
                pull: p.features.get(fd.slot).and_then(|f| f.pull.clone()),
                id: p.features.get(fd.slot).map_or(0, |f| f.id),
                book: d.spec.book.clone(),
                rules: d.spec.rules.clone(),
                frame: fd.support.frame,
                witness: fd.support.witness(),
                tool: d.spec.tool,
                points: d.spec.points.clone(),
                cut: fd.cut,
                depth: d.spec.depth,
            };
            if fd.slot == p.features.len() {
                p.insert_feature(op)
            } else {
                p.features[fd.slot] = op
            }
            p
        } else {
            d.spec.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn upper(mesh: &Mesh) -> Support {
        let (_, ids) = view::scene(
            &[(mesh, true)],
            Camera {
                yaw: 0.,
                tilt: 0.,
                zoom: 1.,
                ..Default::default()
            },
            [400, 400],
            None,
        );
        let (i, id) = ids[200 * 400 + 200];
        assert_eq!(i, 0);
        let face = Support::pick(mesh, id).unwrap();
        assert!(face.frame[2][2] > 0.999);
        face
    }
    #[test]
    fn pick_and_edit() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.edit(None, Tool::Rect);
        let d = e.draft.as_mut().unwrap();
        d.spec.depth = 10.;
        d.add([-40., -25.]);
        d.add([40., 25.]);
        e.commit();
        for (cut, r, depth) in [(false, 10., 5.), (true, 3., 15.)] {
            e.face = Some(upper(&e.doc.parts[0].mesh));
            e.start_face(cut, Tool::Circle);
            let d = e.draft.as_mut().unwrap();
            d.spec.depth = depth;
            d.add([0., 0.]);
            d.add([r, 0.]);
            e.commit();
            assert!(e.draft.is_none(), "{}", e.message);
        }
        let p = &e.doc.parts[0];
        assert!((p.volume - 40000. - 365. * std::f64::consts::PI).abs() < 0.001);
        let (_, hits) = view::scene(
            &[(&p.mesh, true)],
            Camera {
                yaw: 0.,
                tilt: 0.,
                zoom: 1.,
                ..Default::default()
            },
            [400, 400],
            None,
        );
        assert_eq!(hits[200 * 400 + 200].0, u32::MAX);
        assert!(
            p.mesh
                .tri_face
                .iter()
                .any(|&id| Support::pick(&p.mesh, id).is_err())
        );
        let doc = File::load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/face-demo.sldrcad"
        ))
        .unwrap();
        assert!((doc.parts[0].volume - p.volume).abs() < 1e-5);
        e.revise(0, 1, false).unwrap();
        e.draft.as_mut().unwrap().spec.depth = 2.;
        e.commit();
        assert!(e.draft.is_none());
        assert!((e.doc.parts[0].volume - 40000. - 482. * std::f64::consts::PI).abs() < 0.001);
        e.revise(0, 1, true).unwrap();
        assert_eq!(e.doc.parts[0].spec.features.len(), 1);
        e.face = Some(upper(&e.doc.parts[0].mesh));
        e.start_face(true, Tool::Rect);
        let d = e.draft.as_mut().unwrap();
        d.add([200., 200.]);
        d.add([220., 220.]);
        e.commit();
        assert!(e.draft.is_some());
        assert_eq!(e.doc.parts[0].spec.features.len(), 1);
    }
    #[test]
    fn topology_generated_witness_survives_a_hole_but_an_explicit_pivot_does_not() -> Result<()> {
        let mut spec = Profile {
            tool: Tool::Rect,
            points: vec![[0., 0.], [60., 60.]],
            depth: 10.,
            ..Default::default()
        };
        let part = spec.clone().make()?;
        let face = upper(part.local());
        let anchor = PlaneAnchor::capture(part.local(), face.id)?;
        let (_, point) = anchor.resolve_point(part.local())?;
        let explicit = PlaneAnchor::capture_at(part.local(), face.id, Some(point))?;
        let [x, y] = anchor.witness;
        spec.features.push(Feature {
            id: 1,
            outer_support: false,
            reserve: None,
            witness: Some([0., 0.]),
            frame: face.frame,
            pull: None,
            book: None,
            rules: vec![],
            cut: true,
            tool: Tool::Circle,
            points: vec![[x, y], [x + 2., y]],
            depth: 5.,
        });
        let cut = spec.make()?;
        let saved: PlaneAnchor = serde_json::from_slice(&serde_json::to_vec(&anchor)?)?;
        assert_eq!(saved.resolve(cut.local())?, upper(cut.local()).id);
        assert!(explicit.resolve(cut.local()).is_err());
        Ok(())
    }
    #[test]
    fn distinct_coplanar_faces_use_saved_interior_point() {
        let p = Profile {
            tool: Tool::Rect,
            points: vec![[1., 2.], [21., 42.]],
            depth: 7.,
            ..Default::default()
        }
        .make()
        .unwrap();
        let mut mesh = p.mesh;
        let f = upper(&mesh);
        let id = mesh.tri_face.iter().copied().max().unwrap() + 1;
        *mesh.tri_face.iter_mut().find(|r| **r == f.id).unwrap() = id;
        let selected = Support::pick(&mesh, id).unwrap();
        let w = selected.witness().unwrap();
        assert!(Support::restore(&mesh, selected.frame, None).is_err());
        assert_eq!(
            Support::restore(&mesh, selected.frame, Some(w)).unwrap().id,
            id
        );
        assert!(Support::restore(&mesh, selected.frame, Some([1000., 0.])).is_err());
        // Delete the chosen patch. One coplanar patch still exists,
        // but the saved point is in the removed triangle.
        let k = mesh.tri_face.iter().position(|k| *k == id).unwrap();
        mesh.tri_face.remove(k);
        mesh.triangles.remove(k);
        assert!(Support::restore(&mesh, selected.frame, None).is_ok());
        assert!(Support::restore(&mesh, selected.frame, Some(w)).is_err());
        let mut invalid = selected.frame;
        invalid[0] = invalid[1];
        assert!(Support::restore(&mesh, invalid, Some(w)).is_err());
    }
    #[test]
    fn protected_mount_inside_mesh_seams_but_not_trimmed_edges() -> Result<()> {
        let p = Profile {
            tool: Tool::Rect,
            points: vec![[1., 2.], [21., 42.]],
            depth: 7.,
            ..Default::default()
        }
        .make()?;
        let mut mesh = p.mesh;
        let f = upper(&mesh);
        let point = [0., 0.];
        assert_eq!(f.patches.len(), 2);
        // Diagonal shared by two triangles in a single face.
        assert_eq!(Support::restore(&mesh, f.frame, Some(point))?.id, f.id);
        let mut invalid = f.frame;
        invalid[0] = unit([1., 0., 0.0005]);
        assert!(Support::restore(&mesh, invalid, Some(point)).is_err());
        let index = mesh.tri_face.iter().position(|&id| id == f.id).unwrap();
        mesh.tri_face.remove(index);
        mesh.triangles.remove(index);
        assert!(Support::restore(&mesh, f.frame, Some(point)).is_err());
        let tri = Support::pick(&mesh, f.id)?;
        assert_eq!(Support::restore(&mesh, tri.frame, tri.witness())?.id, f.id);
        assert!(Support::restore(&mesh, tri.frame, Some(tri.patches[0][0])).is_err());
        Ok(())
    }
    #[test]
    fn protected_mount_at_internal_vertex_needs_entire_fan() {
        let mut f = Support {
            id: 0,
            frame: [[0.; 3]; 4],
            patches: vec![],
            edges: vec![],
        };
        let corners = [[1., 0.], [0., 1.], [-1., 0.], [0., -1.]];
        for k in 0..4 {
            f.patches.push([[0., 0.], corners[k], corners[(k + 1) % 4]]);
            assert_eq!(f.contains([0., 0.]), k == 3);
        }
        assert!(f.contains([0.3, 0.]));
        assert!(!f.contains([0.5, 0.5]));
        assert!(!f.contains([f64::NAN, 0.]));
    }
    #[test]
    fn small_tilt_around_shared_edge_cannot_reuse_old_sketch_plane() {
        let p = Profile {
            tool: Tool::Rect,
            points: vec![[1., 2.], [21., 42.]],
            depth: 7.,
            ..Default::default()
        }
        .make()
        .unwrap();
        let mut mesh = p.mesh;
        let old = upper(&mesh);
        let witness = old.witness().unwrap();
        let i = mesh.tri_face.iter().position(|&id| id == old.id).unwrap();
        let pivot = mesh.positions[mesh.triangles[i][0] as usize].x;
        for v in &mut mesh.positions {
            v.z += (v.x - pivot) * 0.0005;
        }
        let tilted = Support::pick(&mesh, old.id).unwrap();
        assert!(dot(old.frame[2], tilted.frame[2]) > 0.999999);
        for _ in 0..3 {
            assert!(Support::restore(&mesh, old.frame, Some(witness)).is_err());
            assert!(Support::restore(&mesh, old.frame, None).is_err());
            assert_eq!(
                Support::restore(&mesh, tilted.frame, tilted.witness())
                    .unwrap()
                    .id,
                old.id
            );
            mesh.triangles[i].rotate_left(1);
        }
    }
    #[test]
    fn sloped_wall() {
        let mut spec = Profile {
            points: vec![[0., 0.], [40., 0.], [0., 40.]],
            depth: 20.,
            ..Default::default()
        };
        let p = spec.make().unwrap();
        let f = p
            .mesh
            .tri_face
            .iter()
            .find_map(|&id| {
                Support::pick(&p.mesh, id)
                    .ok()
                    .filter(|s| s.frame[2][0] > 0.7 && s.frame[2][1] > 0.7)
            })
            .unwrap();
        spec.features.push(Feature {
            outer_support: false,
            reserve: None,
            pull: None,
            id: 0,
            book: None,
            rules: vec![],
            frame: f.frame,
            witness: f.witness(),
            cut: true,
            tool: Tool::Rect,
            points: vec![[-3., -4.], [3., 4.]],
            depth: 5.,
        });
        let cut = spec.make().unwrap();
        assert!((p.volume - cut.volume - 240.).abs() < 1e-4);
    }
}
