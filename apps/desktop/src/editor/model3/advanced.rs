//! Multi-sided draft and surface tools operate on local B-reps. Never join or
//! discard fragments when the chosen faces do not determine a unique result.
use super::*;
use kernel::api::record::{Plane, Vec3};
use modify::{Point, add, cross, dot, unit};
use solidarcad_step::{Body, BooleanOp, boolean};

fn plane(v: &V) -> Result<(Point, Point)> {
    let (o, n) = match v.as_str() {
        Some("XY") => ([0.; 3], [0., 0., 1.]),
        Some("YZ") => ([0.; 3], [1., 0., 0.]),
        Some("XZ") => ([0.; 3], [0., 1., 0.]),
        _ => (
            serde_json::from_value(v["origin"].clone())?,
            serde_json::from_value(v["normal"].clone())?,
        ),
    };
    Ok((o, unit(n).ok_or("Не задана нормаль")?))
}
fn frame(o: Point, n: Point) -> Result<Plane> {
    let x = unit(cross(
        if n[2].abs() > 0.9 {
            [0., 1., 0.]
        } else {
            [0., 0., 1.]
        },
        n,
    ))
    .ok_or("Проверьте плоскость")?;
    Ok(Plane {
        origin: o.into(),
        x: x.into(),
        y: cross(n, x).into(),
    })
}
fn closed(b: &kernel::Body) -> Result<Body> {
    Ok(Body::from_record(b.try_record()?, true)?.0)
}
fn xyz(p: Vec3) -> Point {
    [p.x, p.y, p.z]
}

// Vertical walls use the kernel's simultaneous draft. A pre-inclined
// plane needs an explicit rotation about its intersection with the datum.
fn tilt(
    b: &kernel::Body,
    points: &[Vec3],
    pl: &Plane,
    pull: Point,
    angle: f64,
    absolute: bool,
) -> Result<Body> {
    let mut walls = vec![];
    let mut untouched = vec![];
    for &p in points {
        let id = b.face_at(p, 1e-5).ok_or("Не найдена стенка")?;
        let n = xyz(b
            .face_normal_at(id, p)?
            .ok_or("Не определена нормаль стенки")?);
        let sin = dot(n, pull).clamp(-1., 1.);
        if sin.abs() < 1e-7 || b.planar_face(id).is_none() {
            untouched.push(p);
            continue;
        }
        let axis = unit(cross(n, pull)).ok_or("Стенка параллельна плоскости разъёма")?;
        let tangent = cross(axis, n);
        let q = xyz(p);
        let hinge = add(
            q,
            tangent,
            dot(add(xyz(pl.origin), q, -1.), pull) / dot(tangent, pull),
        );
        let turn = if absolute { angle - sin.asin() } else { angle };
        if (sin.asin() + turn).abs() >= std::f64::consts::FRAC_PI_2 - 0.001 {
            return Err("Итоговый уклон должен быть меньше 90°".into());
        }
        if turn.abs() > 1e-9 {
            walls.push((p, hinge, axis, turn));
        }
    }
    let mut changed = if !untouched.is_empty() && angle.abs() > 1e-9 {
        Some(kernel::draft(b, &untouched, pl, pull.into(), angle)?)
    } else {
        None
    };
    for (p, o, axis, turn) in walls {
        let base = changed.as_ref().unwrap_or(b);
        changed = Some(kernel::transform_face(
            base,
            p,
            [0.; 3].into(),
            o.into(),
            axis.into(),
            turn,
        )?);
    }
    closed(&changed.ok_or("Исходный уклон уже соответствует заданному")?)
}

// Concentric surfaces can be matched exactly, even if they do not
// intersect the stock. Account for inward-facing cylindrical holes.
fn radial(s: &kernel::api::record::brep::Surface, p: Point) -> Option<(Point, f64, Option<Point>)> {
    use kernel::api::record::brep::Surface;
    match s {
        Surface::Sphere { frame, radius } => Some((add(p, frame.origin, -1.), *radius, None)),
        Surface::Cylinder { frame, radius } => {
            let z = unit(cross(frame.x_axis, frame.y_axis))?;
            let d = add(p, frame.origin, -1.);
            Some((add(d, z, -dot(d, z)), *radius, Some(z)))
        }
        _ => None,
    }
}
fn match_radius(
    b: &kernel::Body,
    id: usize,
    q: Point,
    sheet: &kernel::Body,
    index: usize,
) -> Result<Option<Body>> {
    if let Some((r, size, z)) = radial(&b.try_record()?.faces[id].surface, q)
        && let Some((s, target, w)) = radial(&sheet.try_record()?.faces[index].surface, q)
        && match (z, w) {
            (None, None) => true,
            (Some(a), Some(b)) => dot(a, b).abs() > 1. - 1e-9,
            _ => false,
        }
        && let diff = add(r, s, -1.)
        && dot(diff, diff) < 1e-12
        && let Some(n) = b.face_normal_at(id, q.into())?
    {
        let d = (target - size) * dot(r, xyz(n)).signum();
        if d.abs() < 1e-7 {
            return Err("Поверхности совпадают".into());
        }
        return Ok(Some(closed(&kernel::offset_faces(b, &[q.into()], d)?)?));
    }
    Ok(None)
}
mod spatial;

impl Op {
    pub(super) fn advanced(&self, body: &Body) -> Result<(Body, f64)> {
        let b = kernel::Body::from_record(body.to_record()?.0)?;
        let a = &self.args;
        let mut points: Vec<Point> = serde_json::from_value(a["faces"].clone())?;
        if points.is_empty() || points.len() > 256 {
            return Err("Выберите от 1 до 256 граней".into());
        }
        let result = if self.key == "draft" {
            self.parting_draft(&b, &points)?
        } else {
            let sheet;
            let tool = if self.tool.is_some() {
                let (raw, _) = self.snapshot()?;
                let shift = a["_shift"].as_f64().unwrap_or_default();
                if shift != 0. {
                    let n: Point = serde_json::from_value(a["_dir"].clone())?;
                    let mut pose = assembly::Pose::default();
                    pose.t = n.map(|x| x * shift);
                    pose.apply(&raw)?;
                }
                sheet = kernel::Body::from_record(raw.to_record()?.0)?;
                let face = a["tool_face"]
                    .as_u64()
                    .map(|i| i as usize)
                    .filter(|i| sheet.try_record().is_ok_and(|r| *i < r.faces.len()))
                    .ok_or("Перевыберите целевую поверхность")?;
                kernel::SplitTool::Face { body: &sheet, face }
            } else {
                let (o, n) = plane(&a["target"])?;
                kernel::SplitTool::Plane(frame(o, n)?)
            };
            let ids = points
                .iter()
                .map(|&q| b.face_at(q.into(), 1e-5).ok_or("Не найдена исходная грань"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            if self.key == "split_face" {
                closed(&kernel::split_faces(&b, &ids, &tool)?)?
            } else {
                if points.len() == 1
                    && a["bounded"] != true
                    && let kernel::SplitTool::Face { body: sheet, face } = &tool
                    && let Some(matched) = match_radius(&b, ids[0], points[0], sheet, *face)?
                {
                    let v = matched.volume(1e-9)?;
                    return Ok((matched, v));
                }
                let mut extra = a["_extend"].as_f64().unwrap_or_default();
                let patches = self.target_patches()?;
                let cut = |stock: &kernel::Body| -> Result<Vec<kernel::Body>> {
                    if let kernel::SplitTool::Face { body: sheet, face } = &tool
                        && a["bounded"] == true
                    {
                        if patches
                            .iter()
                            .any(|&i| i >= sheet.try_record().map_or(0, |r| r.faces.len()))
                        {
                            return Err("Перевыберите участки целевой поверхности".into());
                        }
                        return kernel::split_body_by_faces(stock, sheet, *face, &patches).map_err(
                            |e| {
                                format!(
                                    "Выберите смежные грани, полностью пересекающие заготовку. {e}"
                                )
                                .into()
                            },
                        );
                    }
                    Ok(kernel::split_body(stock, &tool)?)
                };
                let mut initial = None;
                let extended;
                let mut stock = &b;
                if points.len() == 1 && b.planar_face(ids[0]).is_some() {
                    let at = points[0];
                    let n = xyz(b
                        .face_normal_at(ids[0], at.into())?
                        .ok_or("Не найдена нормаль")?);
                    if let kernel::SplitTool::Plane(_) = &tool {
                        let (o, mut target) = plane(&a["target"])?;
                        if dot(n, target) < 0. {
                            target = target.map(|x| -x);
                        }
                        let distance = dot(add(o, at, -1.), target);
                        let out = if let Some(axis) = unit(cross(n, target)) {
                            let rotation = dot(n, target).clamp(-1., 1.).acos();
                            if rotation > 1.569 {
                                return Err("Целевая плоскость перпендикулярна исходной".into());
                            }
                            kernel::transform_face(
                                &b,
                                at.into(),
                                target.map(|x| distance * x).into(),
                                at.into(),
                                axis.into(),
                                rotation,
                            )?
                        } else {
                            kernel::offset_faces(&b, &[at.into()], distance)?
                        };
                        let out = closed(&out)?;
                        let v = out.volume(1e-9)?;
                        return Ok((out, v));
                    }
                    if a["_auto_extend"] == true
                        && let kernel::SplitTool::Face { body: sheet, face } = &tool
                    {
                        // Only extend if the original stock cannot be cut. Size the
                        // extension from the actual support boxes in source coordinates.
                        if let Ok(parts) = cut(&b)
                            && parts.len() >= 2
                        {
                            initial = Some(parts);
                            extra = 0.;
                        } else {
                            let extents = sheet.face_boxes();
                            let bounds = sheet.exact_bounds()?;
                            let mut far = 0_f64;
                            for i in std::iter::once(face).chain(patches.iter()) {
                                let bx =
                                    extents.as_ref().and_then(|v| v.get(*i)).unwrap_or(&bounds);
                                let lo = xyz(bx.min);
                                let hi = xyz(bx.max);
                                let q =
                                    std::array::from_fn(|j| if n[j] < 0. { lo[j] } else { hi[j] });
                                far = far.max(dot(add(q, at, -1.), n));
                            }
                            if far > 0. {
                                extra = far + (far * 1e-4).max(0.01);
                            }
                        }
                    }
                    if extra > 0. {
                        extended = kernel::offset_faces(&b, &[at.into()], extra)?;
                        points[0] = add(at, n, extra);
                        stock = &extended;
                    }
                }
                let mut halves = match initial {
                    Some(v) => v,
                    None => cut(stock).map_err(|e| format!("Не удалось заменить грань. {e}"))?,
                };
                if halves.len() < 2 {
                    return Err(
                        "Целевая поверхность не пересекла заготовку. Измените продление".into(),
                    );
                }
                let mut remove = std::collections::BTreeSet::new();
                for &q in &points {
                    let mut found = None;
                    for (i, piece) in halves.iter().enumerate() {
                        if piece.classify_point(q.into())? != kernel::PointClass::Outside
                            && found.replace(i).is_some()
                        {
                            return Err("Выберите точку грани вне линии пересечения".into());
                        }
                    }
                    remove.insert(found.ok_or("Не найден удаляемый участок")?);
                }
                let mut keep =
                    (0..halves.len()).filter(|i| remove.contains(i) == (a["_reverse"] == true));
                let id = keep
                    .next()
                    .ok_or("Исходные грани находятся по разные стороны поверхности")?;
                if keep.next().is_some() {
                    return Err("После обрезки осталось несколько частей. Уточните исходные грани или сторону".into());
                }
                closed(&halves.swap_remove(id))?
            }
        };
        let v = result.volume(1e-9)?;
        if !v.is_finite() || v <= 0. {
            return Err("Пустой результат операции".into());
        }
        Ok((result, v))
    }

    fn parting_draft(&self, b: &kernel::Body, points: &[Point]) -> Result<Body> {
        let a = &self.args;
        let (o, n) = plane(&a["neutral"])?;
        let origin = add(o, n, a["_level"].as_f64().unwrap_or_default());
        let pl = frame(origin, n)?;
        let pull = if a.get("pull").is_some() {
            serde_json::from_value(a["pull"].clone())?
        } else {
            n
        };
        let angle = a["angle"].as_f64().ok_or("Задайте угол")?.to_radians();
        let other = match a["_sides"].as_u64().unwrap_or_default() {
            0 => {
                return tilt(
                    b,
                    &points.iter().copied().map(Into::into).collect::<Vec<_>>(),
                    &pl,
                    pull,
                    angle,
                    a["_absolute"] == true,
                );
            }
            1 => 0.,
            2 => angle,
            3 => a["_angle2"]
                .as_f64()
                .ok_or("Укажите угол второй стороны")?
                .to_radians(),
            _ => return Err("Проверьте режим уклона".into()),
        };
        if let Some(path) = a.get("_parting") {
            let path: Vec<[Point; 2]> = serde_json::from_value(path.clone())?;
            let shift = n.map(|x| x * a["_level"].as_f64().unwrap_or_default());
            return spatial::draft(b, points, &path, shift, pull, [angle, other]);
        }
        let halves = kernel::split_body(b, &kernel::SplitTool::Plane(pl.clone()))
            .map_err(|e| format!("Плоскость разъёма должна пересекать тело. {e}"))?;
        if halves.len() != 2 {
            return Err("Плоскость разъёма должна делить тело на две части".into());
        }
        let mut sections = Vec::new();
        for half in halves {
            let centre = xyz(kernel::measure_mass(&half)?.centroid);
            let d = dot(add(centre, origin, -1.), pull);
            let (dir, alpha) = if d > 0. {
                (pull, angle)
            } else {
                (pull.map(|x| -x), other)
            };
            if alpha == 0. {
                sections.push(closed(&half)?);
                continue;
            }
            let mut selected = Vec::new();
            for &q in points {
                let id = b
                    .face_at(q.into(), 1e-5)
                    .ok_or("Не найдена грань для уклона")?;
                // Re-pick on the original support in each half. The old witness may
                // now lie in the other half, including on a cylindrical wall.
                let mut found = None;
                for fraction in [1., 0.5, 0.2, 0.05, 0.01] {
                    let probe = add(q, pull, d * fraction - dot(add(q, origin, -1.), pull));
                    if let Some(p) = b.face_surface_points(id, &[probe])?[0]
                        && b.point_lies_on_face(id, p.into(), 1e-6)?.is_some()
                        && half.face_at(p.into(), 1e-6).is_some()
                        && dot(add(p, origin, -1.), dir) > 1e-7
                    {
                        found = Some(p);
                        break;
                    }
                }
                selected.push(Vec3::from(
                    found.ok_or("Выбранная стенка должна проходить через плоскость разъёма")?,
                ));
            }
            sections.push(tilt(&half, &selected, &pl, dir, alpha, false)?);
        }
        boolean(sections.remove(0), sections.remove(0), BooleanOp::Union)?
            .ok_or_else(|| "Не удалось объединить стороны уклона".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn advanced_tilt_target_and_extend_stock() -> Result<()> {
        let (b, _) = Op::new("box", None).build(&Profile::default(), None)?;
        let mut op = Op::new("replace_face", None);
        op.args = json!({"faces":[[20.,10.,10.]],"_fit_plane":true,"target":{"origin":[20.,10.,14.],"normal":[-0.1,0.,1.]}});
        let (_, v) = op.build(&Profile::default(), Some(&b))?;
        assert!((v - 11200.).abs() < 1e-3, "{v}");
        let mut cylinder = Op::new("cylinder", None);
        cylinder.args = json!({"radius":30.,"height":18.,"base":[20.,10.,0.]});
        let other = Profile {
            base: Some(cylinder),
            model_id: 2,
            ..Default::default()
        }
        .make()?;
        let i = other
            .pick_geometry()?
            .face_at([50., 10., 5.].into(), 1e-6)
            .unwrap();
        op.set_cutter(&other, Default::default(), i)?;
        op.args["faces"] = json!([[40., 10., 5.]]);
        op.args["_extend"] = json!(18.);
        let (_, v) = op.build(&Profile::default(), Some(&b))?;
        assert!(v > 9500. && v < 10000., "{v}");
        op.args["_auto_extend"] = json!(true);
        op.args["_extend"] = json!(0.);
        let (_, v2) = op.build(&Profile::default(), Some(&b))?;
        assert!((v - v2).abs() < 0.001, "{v} vs {v2}");
        Ok(())
    }
    #[test]
    fn extended_bounded_blend() -> Result<()> {
        let (stock, _) = Op::new("box", None).build(&Profile::default(), None)?;
        let mut tool = Op::new("box", None);
        tool.args = json!({"corner":[-10.,10.,-5.],"length":30.,"width":23.,"height":20.});
        let mut spec = Profile {
            base: Some(tool),
            model_id: 2,
            ..Default::default()
        };
        let base = spec.make()?;
        let edge = (0..base.local().edges.len())
            .filter_map(|i| detail::EdgeKey::from(base.local(), i).ok())
            .find(|e| {
                e.ends
                    .iter()
                    .all(|p| (p[0] - 20.).abs() < 1e-6 && (p[1] - 10.).abs() < 1e-6)
            })
            .unwrap();
        spec.details.push(Detail {
            id: 1,
            after: 0,
            disabled: false,
            expressions: Default::default(),
            kind: detail::Kind::Finish {
                round: true,
                size: 3.,
                edges: vec![edge],
                options: Default::default(),
            },
        });
        let p = spec.make()?;
        let id = |q: Point| p.pick_geometry().unwrap().face_at(q.into(), 1e-6).unwrap();
        let mut op = Op::new("replace_face", None);
        let start = [20., 16., 6.];
        op.set_surface_cutter(&p, Default::default(), id(start), start, [1., 0., 0.])?;
        op.args["faces"] = json!([[34., 0., 4.]]);
        op.args["bounded"] = json!(true);
        let r = 3. / 2_f64.sqrt();
        for q in [[17. + r, 13. - r, 5.], [10., 10., 5.]] {
            op.patch_at(&p, id(q), Some(q))?;
        }
        op.sync_cutter(&p, Default::default())?;
        let (result, v) = op.build(&Profile::default(), Some(&stock))?;
        assert!(
            (v - 2000. + 90. * (1. - std::f64::consts::PI / 4.)).abs() < 0.001,
            "{v}"
        );
        assert!(solidarcad_step::step(&result)?.contains("CYLINDRICAL_SURFACE"));
        Ok(())
    }

    #[test]
    fn extended_bounded_patches() -> Result<()> {
        // A tool corner inside the stock. Both picked walls are needed to
        // close the L-shaped cut. Neither trimmed wall can cut it on its own.
        let (stock, _) = Op::new("box", None).build(&Profile::default(), None)?;
        let mut tool = Op::new("box", None);
        tool.args = json!({"corner":[20.,10.,-5.],"length":35.,"width":23.,"height":20.});
        let p = Profile {
            base: Some(tool),
            model_id: 2,
            ..Default::default()
        }
        .make()?;
        let id = |q: Point| p.pick_geometry().unwrap().face_at(q.into(), 1e-6).unwrap();
        let mut op = Op::new("replace_face", None);
        op.set_cutter(&p, Default::default(), id([20., 15., 6.]))?;
        op.args["faces"] = json!([[40., 16., 7.]]);
        op.args["bounded"] = json!(true);
        assert!(op.build(&Profile::default(), Some(&stock)).is_err());
        op.toggle_patch(&p, id([25., 10., 7.]))?;
        op.sync_cutter(&p, Default::default())?;
        let (b, v) = op.build(&Profile::default(), Some(&stock))?;
        assert!((v - 6000.).abs() < 1e-4, "{v}");
        assert!(b.to_record()?.0.faces.len() >= 8);
        op.args["_reverse"] = json!(true);
        let (_, v) = op.build(&Profile::default(), Some(&stock))?;
        assert!((v - 2000.).abs() < 1e-4, "{v}");
        Ok(())
    }

    #[test]
    fn advanced_inclined_wall_and_coaxial_surface() -> Result<()> {
        let (b, _) = Op::new("box", None).build(&Profile::default(), None)?;
        let mut op = Op::new("draft", None);
        op.args = json!({"faces":[[20.,0.,5.]],"neutral":"XY","angle":5.,"_absolute":false});
        let (tilted, _) = op.build(&Profile::default(), Some(&b))?;
        for (absolute, expected) in [(true, 12_f64), (false, 17.)] {
            op.args["faces"] = json!([[20., 5. * 5_f64.to_radians().tan(), 5.]]);
            op.args["angle"] = json!(12.);
            op.args["_absolute"] = json!(absolute);
            let (_, v) = op.build(&Profile::default(), Some(&tilted))?;
            assert!(
                (v - 8000. + 2000. * expected.to_radians().tan()).abs() < 1e-3,
                "{v}"
            );
        }
        let mut cylinder = Op::new("cylinder", None);
        let (b, _) = cylinder.build(&Profile::default(), None)?;
        cylinder.args["radius"] = json!(14.);
        let other = Profile {
            base: Some(cylinder),
            model_id: 2,
            ..Default::default()
        }
        .make()?;
        let mut op = Op::new("replace_face", None);
        let i = other
            .pick_geometry()?
            .face_at([0., 14., 5.].into(), 1e-6)
            .unwrap();
        op.set_cutter(&other, Default::default(), i)?;
        op.args["faces"] = json!([[10., 0., 5.]]);
        let (_, v) = op.build(&Profile::default(), Some(&b))?;
        assert!((v - 3920. * std::f64::consts::PI).abs() < 0.001, "{v}");
        Ok(())
    }
    #[test]
    fn advanced_independent_radii() -> Result<()> {
        let b = Op::new("box", None).build(&Profile::default(), None)?.0;
        let record = b.to_record()?.0;
        let ids: Vec<_> = record
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let [a, b] = e.vertices.map(|i| record.vertices[i as usize].point);
                (a[0] - b[0]).abs() > 39. && a[2] > 9.
            })
            .map(|(i, _)| i)
            .collect();
        assert_eq!(ids.len(), 2);
        let v = solidarcad_step::finish_contour(
            &b,
            &ids,
            2.,
            solidarcad_step::EdgeTreatment::Advanced {
                g2: false,
                chord: false,
                setback: 0.,
                smooth: false,
                radii: Some([3.; 7]),
            },
            false,
        )?;
        assert!(
            (v - 8000. + 40. * 13. * (1. - std::f64::consts::PI / 4.)).abs() < 0.001,
            "{v}"
        );
        Ok(())
    }
    #[test]
    fn advanced_surface_step_round_trip() -> Result<()> {
        for (sample, expected) in [
            ("patches-g2", 1980.6858347),
            ("patches-variable", 1987.5892831),
            ("spatial-path", 7804.5520680),
            ("tapered-cap", 16516.6832185),
        ] {
            let path = format!(
                "{}/../../examples/{sample}.sldrcad",
                env!("CARGO_MANIFEST_DIR")
            );
            let doc = crate::editor::File::load(&path)?;
            assert!((doc.parts[0].volume - expected).abs() < 1e-4, "{sample}");
            for part in &doc.parts {
                let imported = kernel::step_import(part.step()?)?;
                assert!(
                    imported.warnings.is_empty(),
                    "{sample}: {:?}",
                    imported.warnings
                );
                assert_eq!(imported.bodies.len(), 1);
                let volume = imported.bodies[0].body.volume_at(1e-8).unwrap();
                assert!((volume - part.volume).abs() < 1e-4, "{sample}: {volume}");
            }
        }
        Ok(())
    }

    #[test]
    fn advanced_sample_step_round_trip() -> Result<()> {
        let doc = crate::editor::File::load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/modify-advanced.sldrcad"
        ))?;
        assert_eq!(doc.parts.len(), 6);
        for (i, part) in doc.parts.iter().enumerate() {
            let imported = kernel::step_import(part.step()?)?;
            assert!(imported.warnings.is_empty(), "{i}: {:?}", imported.warnings);
            assert_eq!(imported.bodies.len(), 1);
            let restored = imported.bodies[0].body.volume_at(1e-8).unwrap();
            assert!((restored - part.volume).abs() < 1e-4, "{i}: {restored}");
        }
        Ok(())
    }

    #[test]
    fn advanced_rounds() -> Result<()> {
        use solidarcad_step::{EdgeTreatment::*, finish_contour};
        for treatment in [
            Advanced {
                g2: true,
                chord: false,
                setback: 0.,
                smooth: false,
                radii: None,
            },
            Advanced {
                g2: false,
                chord: true,
                setback: 0.,
                smooth: false,
                radii: None,
            },
            Advanced {
                g2: false,
                chord: false,
                setback: 4.,
                smooth: false,
                radii: None,
            },
            Variable {
                start: [0.; 3],
                end_radius: 1.,
                stations: [[0.45, 3.], [0.65, 2.], [0.; 2], [0.; 2], [0.; 2]],
            },
        ] {
            let b = Op::new("box", None).build(&Profile::default(), None)?.0;
            let r = b.to_record()?.0;
            let ids: Vec<_> = r
                .edges
                .iter()
                .enumerate()
                .filter(|(_, e)| e.vertices.contains(&0))
                .map(|(i, _)| i)
                .collect();
            let n = if matches!(treatment, Advanced { setback: 4., .. }) {
                3
            } else {
                1
            };
            let t = if let Variable {
                end_radius,
                stations,
                ..
            } = treatment
            {
                Variable {
                    start: r.vertices[0].point,
                    end_radius,
                    stations,
                }
            } else {
                treatment
            };
            let v = finish_contour(&b, &ids[..n], 2., t, false)?;
            assert!(v < 8000. && v > 7000., "{v}");
        }
        Ok(())
    }
    #[test]
    fn parting_draft_volume() -> Result<()> {
        let b = Op::new("box", None).build(&Profile::default(), None)?.0;
        for (sides, other) in [(1, 0_f64), (2, 5.), (3, 8.)] {
            let mut op = Op::new("draft", None);
            op.args = json!({"faces":[[18,0,8]],"neutral":"XY","_level":5.,"angle":5.,"_sides":sides,"_angle2":other});
            let (_, v) = op.build(&Profile::default(), Some(&b))?;
            let expected = 8000. - 500. * (5_f64.to_radians().tan() + other.to_radians().tan());
            assert!((v - expected).abs() < 0.001, "{sides} {v} {expected}");
        }
        Ok(())
    }
    #[test]
    fn curved_tool_on_box() -> Result<()> {
        let b = Op::new("box", None).build(&Profile::default(), None)?.0;
        let mut op = Op::new("split_face", None);
        let mut cyl = Op::new("cylinder", None);
        cyl.args = json!({"radius":8.,"height":20.,"base":[20.,10.,0.]});
        let p = Profile {
            base: Some(cyl),
            model_id: 2,
            ..Default::default()
        }
        .make()?;
        let i = p
            .pick_geometry()?
            .try_record()?
            .faces
            .iter()
            .position(|f| {
                matches!(
                    f.surface,
                    kernel::api::record::brep::Surface::Cylinder { .. }
                )
            })
            .unwrap();
        op.set_cutter(&p, Default::default(), i)?;
        op.args["faces"] = json!([[3., 5., 10.]]);
        let (out, v) = op.build(&Profile::default(), Some(&b))?;
        assert!((v - 8000.).abs() < 1e-4);
        assert!(out.to_record()?.0.faces.len() > 6);
        op.key = "replace_face".into();
        op.args["faces"] = json!([[0., 7., 6.]]);
        let (_, v) = op.build(&Profile::default(), Some(&b))?;
        assert!((v - 640. * std::f64::consts::PI).abs() < 1e-4, "{v}");
        Ok(())
    }
}
