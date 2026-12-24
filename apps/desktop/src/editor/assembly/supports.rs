//! Persistent local supports for assembly constraints. Numeric face IDs
//! remain a display cache, never the source of truth for anchored mates.
use super::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) enum SupportKey {
    Plane(super::super::face::PlaneAnchor),
    Cylinder {
        axis: V,
        point: V,
        radial: V,
        outside: bool,
    },
}

fn axis_point(p: V, r: Ref) -> V {
    add(r.p, mul(r.n, dot(sub(p, r.p), r.n)))
}
impl SupportKey {
    pub(super) fn capture(part: &Part, id: u32, axis: bool) -> Result<Self> {
        let mesh = part.local();
        if !axis {
            // The mate fixes the contact point. A pocket or a boss that
            // removes it must not move the constraint to a spare sample.
            let anchor = super::super::face::PlaneAnchor::capture_mount(mesh, id)?;
            return Ok(Self::Plane(anchor));
        }
        let r = part.reference(id, true)?;
        let at = part.spec.component.pose;
        let b = part.pick_geometry()?;
        // A triangle centroid is inside the cylinder. Project it onto
        // the analytic wall and verify it against the trimmed B-rep.
        let mut best = None;
        for (tri, face) in mesh.triangles.iter().zip(&mesh.tri_face) {
            if *face != id {
                continue;
            }
            let [a, b, c] = tri.map(|k| {
                let v = mesh.positions[k as usize];
                [v.x, v.y, v.z]
            });
            let area = length(cross(sub(b, a), sub(c, a)));
            if area <= 1e-12 || best.is_some_and(|(score, _, _)| score >= area) {
                continue;
            }
            let p = mul(add(add(a, b), c), 1. / 3.);
            let center = axis_point(p, r);
            let dir = unit(sub(p, center));
            let radius = length(sub(a, axis_point(a, r)));
            best = Some((area, center, mul(dir, radius)));
        }
        let (_, point, radial) = best.ok_or("Нет участка цилиндрической грани")?;
        let n = b
            .face_normal_at(id as usize, at.point(add(point, radial)).into())?
            .ok_or("Ось не принадлежит цилиндру")?;
        let sense = dot(at.dir(unit(radial)), [n.x, n.y, n.z]);
        if sense.abs() < 0.999999 {
            return Err("Проверьте цилиндрическую поверхность".into());
        }
        Ok(Self::Cylinder {
            axis: r.n,
            point,
            radial: unit(radial),
            outside: sense > 0.,
        })
    }

    pub(super) fn resolve(&self, part: &Part, axis_mode: bool) -> Result<u32> {
        let mesh = part.local();
        match self {
            Self::Plane(s) if !axis_mode => s.resolve(mesh),
            Self::Cylinder {
                axis,
                point,
                radial,
                outside,
            } if axis_mode => {
                if (length(*axis) - 1.).abs() > 1e-6
                    || (length(*radial) - 1.).abs() > 1e-6
                    || dot(*axis, *radial).abs() > 1e-6
                {
                    return Err("Повреждена опора оси".into());
                }
                let b = part.pick_geometry()?;
                let at = part.spec.component.pose;
                let mut found = None;
                let mut seen = std::collections::BTreeSet::new();
                for (tri, &id) in mesh.triangles.iter().zip(&mesh.tri_face) {
                    if !seen.insert(id) {
                        continue;
                    }
                    let Ok(r) = part.reference(id, true) else {
                        continue;
                    };
                    if dot(r.n, *axis).abs() < 0.99999999
                        || length(sub(*point, axis_point(*point, r))) > 1e-6
                    {
                        continue;
                    }
                    let v = mesh.positions[tri[0] as usize];
                    let p = [v.x, v.y, v.z];
                    let radius = length(sub(p, axis_point(p, r)));
                    let q = at.point(add(*point, mul(*radial, radius)));
                    if let Some(n) = b.face_normal_at(id as usize, q.into())? {
                        let sense = dot(at.dir(*radial), [n.x, n.y, n.z]);
                        if sense.abs() < 0.999999 || (sense > 0.) != *outside {
                            continue;
                        }
                        if found.replace(id).is_some() {
                            return Err("Несколько подходящих цилиндров. Перевыберите опору".into());
                        }
                    }
                }
                found.ok_or_else(|| "Цилиндрическая опора потеряна. Перевыберите грань".into())
            }
            _ => Err("Тип опоры не соответствует сопряжению".into()),
        }
    }
}

impl Mate {
    pub(super) fn axis_support(&self, index: usize) -> bool {
        match self.kind {
            Axis => true,
            Tangency => self.supports.as_ref().map_or(index == 0, |keys| matches!(keys[index], SupportKey::Cylinder { .. })),
            Revolute | Prismatic => self
                .supports
                .as_ref()
                .is_some_and(|keys| matches!(keys[index], SupportKey::Cylinder { .. })),
            _ => false,
        }
    }

    // Tessellation can reverse the order of the points on a circular edge.
    // Keep positive travel and rotation referenced to the original axis.
    pub(super) fn orient_axis(&self, mut r: Ref) -> Ref {
        if let Some(keys) = &self.supports
            && let SupportKey::Cylinder { axis, .. } = &keys[1]
            && dot(*axis, r.n) < 0.
        {
            r.n = mul(r.n, -1.);
        }
        r
    }

    pub(super) fn anchored(mut self, a: &Part, b: &Part) -> Result<Self> {
        if !matches!(self.kind, Parent | Rigid) {
            let capture = |part: &Part, face, index| {
                if self.kind.is_pair() || self.kind == Tangency {
                    if part.reference(face, false).is_ok() {
                        return SupportKey::capture(part, face, false);
                    }
                    if part.reference(face, true).is_err() {
                        return Err(
                            "Выберите плоский торец или боковую поверхность цилиндра".into()
                        );
                    }
                    return SupportKey::capture(part, face, true);
                }
                SupportKey::capture(part, face, self.axis_support(index))
            };
            self.supports = Some(Box::new([
                capture(a, self.a, 0).map_err(|e| format!("Подвижная грань · {e}"))?,
                capture(b, self.b, 1).map_err(|e| format!("Опора · {e}"))?,
            ]));
        }
        if self.kind == Tangency {
            self.value = self.tangent_radius(a,b)?;
        }
        Ok(self)
    }
    fn tangent_radius(&self,a:&Part,b:&Part)->Result<f64>{
        match (self.axis_support(0),self.axis_support(1)) {
            (true,false)=>a.cylinder_radius(self.a),
            (false,true)=>b.cylinder_radius(self.b),
            (true,true)=>{
                let (x,y)=(a.cylinder_radius(self.a)?,b.cylinder_radius(self.b)?);
                Ok(if self.flip {(x-y).abs()} else {x+y})
            }
            _=>Err("Для касания выберите цилиндр и плоскость или два цилиндра".into())
        }
    }
    pub(super) fn refresh_faces(&mut self, a: &Part, b: &Part) -> Result<()> {
        if let Some(axis) = &self.info.mount {
            if (!self.kind.is_pair() && self.kind != Rigid) || !self.value.is_finite()
                || axis.point.iter().chain(&axis.normal).any(|x| !x.is_finite() || x.abs()>1e7)
                || (length(axis.normal)-1.).abs()>1e-6 {
                return Err("Повреждена ось соединения по месту".into());
            }
            return Ok(());
        }
        if self.kind.is_pair() && (self.supports.is_none() || !self.value.is_finite()) {
            return Err("Проверьте опоры и значение кинематической пары".into());
        }
        if let Some(keys) = &self.supports {
            if matches!(self.kind, Parent | Rigid) {
                return Err("Жёсткая связь не использует грани".into());
            }
            let ids = (
                keys[0]
                    .resolve(a, self.axis_support(0))
                    .map_err(|e| binding::mark(binding::Slot::Mate(0,a.spec.model_id,0),format!("Подвижная грань · {e}").into()))?,
                keys[1]
                    .resolve(b, self.axis_support(1))
                    .map_err(|e| binding::mark(binding::Slot::Mate(0,b.spec.model_id,1),format!("Опора · {e}").into()))?,
            );
            (self.a, self.b) = ids;
        }
        if self.kind == Tangency {
            self.value = self.tangent_radius(a,b)?;
        }
        Ok(())
    }
}

impl Document {
    pub(in crate::editor) fn repair_mate(&mut self,owner:u64,index:usize,side:usize,part:&Part,face:u32)->Result<()> {
        let i=self.row_id(owner).ok_or("Тело соединения удалено")?;
        let mut s=self.parts[i].spec.clone();
        let m=s.component.mates.get_mut(index).ok_or("Соединение удалено")?;
        let row=if side==0{i}else{m.target};
        if self.parts.get(row).is_none_or(|p|p.spec.model_id!=part.spec.model_id){return Err("Проверьте тело опоры".into())}
        let key=SupportKey::capture(part,face,m.axis_support(side))?;
        m.supports.as_mut().ok_or("Нет привязок соединения")?[side]=key;
        if side==0 {m.a=face} else {m.b=face}
        self.parts[i]=Rc::new(self.parts[i].with_local_geometry(s)?);
        Ok(())
    }
}
