#![forbid(unsafe_code)]
use solidarcad_cad_api::{PlateProbe, Reference};
use solidarcad_contracts::Plate;
pub use solidcore_ops::{BooleanOp, boolean::boolean};
use solidcore_ops::{make_box, make_cylinder};
pub use solidcore_ops::make_cone;
use solidcore_step_export::{brep_to_model, write};

pub fn build(p: Plate) -> Result<(solidcore_ops::Body, f64), Box<dyn std::error::Error>> {
    let expected = Reference.measure(p).map_err(|e| format!("{e:?}"))?;
    let mut body = make_box([0.0; 3], [p.width, p.height, p.thickness])?;
    for x in [p.inset, p.width - p.inset] {
        let drill = make_cylinder(
            [x, p.height / 2.0, -1.0],
            p.diameter / 2.0,
            p.thickness + 2.0,
        )?;
        body = boolean(body, drill, BooleanOp::Subtract)?.ok_or("empty result")?;
    }
    let volume = body.volume(1e-9)?;
    if !volume.is_finite() || (expected.volume_mm3 - volume).abs() > 0.001 {
        return Err(format!("invalid volume {volume}").into());
    }
    Ok((body, volume))
}
pub fn step(body: &solidcore_ops::Body) -> Result<String, Box<dyn std::error::Error>> {
    use solidcore_record::step::model::{Curve, Surface};
    // Drop the kernel guard before obtaining a record from the same body.
    let direct = brep_to_model(&body.kernel());
    let mut uncertainty = 1e-6_f64;
    let mut model = match direct {
        Ok(model) => model,
        Err(err) if err.message.contains("unsupported surface kind ProceduralBlend") => {
            // STEP has no SolidCore blend definition. Its certified spline net
            // already uses the face UV coordinates, including the trim curves.
            // Substitute that net on an export-only copy, without resampling.
            let (mut record, _) = body.to_record()?;
            // The edges were fitted to the blend within per-entity tolerances.
            // Transfer those actual tolerances to the STEP representation context.
            uncertainty = record
                .edges
                .iter()
                .map(|edge| edge.tolerance)
                .chain(record.vertices.iter().map(|vertex| vertex.tolerance))
                .fold(uncertainty, f64::max);
            for face in &mut record.faces {
                if matches!(face.surface, solidcore_record::brep::Surface::Blend { .. }) {
                    face.surface = face.nurbs.take().ok_or("У скругления нет сплайновой поверхности")?;
                }
            }
            let (export, _) = Body::from_record(&record, true)?;
            brep_to_model(&export.kernel())?
        }
        Err(err) => return Err(err.into()),
    };
    // Imported and trimmed spline patches also take the direct path. Keep
    // the model's real precision when a spline is no longer a procedural blend.
    // A fitted trim on an analytic surface (e.g. a cone) needs the
    // same treatment even when the surface itself was canonicalized.
    if model.bodies.iter().any(|b| {
        b.faces.iter().any(|f| matches!(&f.surface, Surface::BSpline(_)))
            || b.edges.iter().any(|e| matches!(&e.curve, Curve::BSpline(_)))
    }) {
        let brep = body.kernel();
        uncertainty = uncertainty.max(brep.tolerance());
        for &id in brep.edge_list() {
            uncertainty = uncertainty.max(brep.edge(id)?.tolerance);
        }
        for &id in brep.vertex_list() {
            uncertainty = uncertainty.max(brep.vertex(id)?.tolerance);
        }
    }
    // STEP cones open along positive Z. A narrowing revolved section uses
    // a signed angle in the kernel. Reverse the axis and both UV parameters
    // together, preserving the 3D surface, its normal and the trimmed edges.
    for face in model.bodies.iter_mut().flat_map(|b| &mut b.faces) {
        if let Surface::Cone {
            frame,
            semi_angle_deg,
            ..
        } = &mut face.surface
            && *semi_angle_deg < -1e-12
        {
            frame.z = frame.z.map(|v| -v);
            frame.y = frame.y.map(|v| -v);
            *semi_angle_deg = -*semi_angle_deg;
            let id = face.step_id;
            for (_, curves) in model
                .pcurves
                .range_mut((id, 0, 0)..=(id, usize::MAX, usize::MAX))
            {
                for [u, v] in curves.iter_mut().flatten() {
                    *u = -*u;
                    *v = -*v;
                }
            }
        }
    }
    let mut text = write(&model)?;
    if uncertainty > 1e-6 {
        // The current writer hardcodes the context even when the model declares
        // uncertainty_mm. Only touch the numeric argument of that entity.
        const PREFIX: &str = "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(";
        if let Some(at) = text.find(PREFIX) {
            let from = at + PREFIX.len();
            if text[from..].starts_with("1.E-6),#") {
                text.replace_range(from..from + "1.E-6".len(), &format!("{uncertainty:.16E}"));
            }
        }
    }
    Ok(text)
}

use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};
/// Right handed local frames: XY/+Z, XZ/-Y and YZ/+X.
/// Consecutive points are joined by lines. A circle uses center and rim.
pub fn extrude(
    axes: &str,
    points: &[[f64; 2]],
    circle: bool,
    offset: f64,
    depth: f64,
) -> Result<(solidcore_ops::Body, f64), Box<dyn std::error::Error>> {
    let plane = match axes {
        "XY" => Plane::XY,
        "YZ" => Plane::YZ,
        "XZ" => Plane {
            origin: Vec3::ZERO,
            x: Vec3::X,
            y: Vec3::Z,
        },
        _ => return Err("Плоскость не определена".into()),
    };
    if points.len() > 512
        || !points
            .iter()
            .flatten()
            .chain([&offset, &depth])
            .all(|x| x.is_finite() && x.abs() <= 100000.)
        || depth.abs() < 0.001
    {
        return Err("Проверьте координаты и глубину (от 0,001 мм)".into());
    }
    let v = |[x, y]: [f64; 2]| Vec2 { x, y };
    let end = offset + depth;
    let (body, area) = if circle {
        let &[a, b] = points else {
            return Err("Задайте центр и точку окружности".into());
        };
        let radius = (a[0] - b[0]).hypot(a[1] - b[1]);
        if radius < 0.001 {
            return Err("Слишком малый радиус".into());
        }
        let body = make_cylinder([a[0], a[1], offset.min(end)], radius, depth.abs())?;
        let x = [1., 0., 0., 0.];
        let y = [0., 1., 0., 0.];
        let z = [0., 0., 1., 0.];
        let w = [0., 0., 0., 1.];
        match axes {
            "XZ" => body.transform(&[x, z, [0., -1., 0., 0.], w])?,
            "YZ" => body.transform(&[y, z, x, w])?,
            _ => {}
        }
        (body, std::f64::consts::PI * radius * radius)
    } else {
        if points.len() < 3 {
            return Err("Нужны хотя бы три вершины".into());
        }
        let mut path = points.to_vec();
        let mut area = 0.;
        let n = path.len();
        let turn = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        };
        for i in 0..n {
            let (a, b) = (path[i], path[(i + 1) % n]);
            if (a[0] - b[0]).hypot(a[1] - b[1]) < 0.001 {
                return Err("Совпадающие вершины".into());
            }
            area += turn(path[0], a, b) * 0.5;
            for j in i + 2..n {
                if i == 0 && j == n - 1 {
                    continue;
                }
                let (c, d) = (path[j], path[(j + 1) % n]);
                if (0..2)
                    .all(|k| a[k].min(b[k]) <= c[k].max(d[k]) && c[k].min(d[k]) <= a[k].max(b[k]))
                    && turn(a, b, c) * turn(a, b, d) <= 0.
                    && turn(c, d, a) * turn(c, d, b) <= 0.
                {
                    return Err("Контур пересекает сам себя".into());
                }
            }
        }
        if area.abs() < 1e-6 {
            return Err("Нулевая площадь эскиза".into());
        }
        if area < 0. {
            path.reverse();
        }
        let segs = (0..n)
            .map(|i| Seg2::Line {
                a: v(path[i]),
                b: v(path[(i + 1) % n]),
            })
            .collect();
        let region = Region2 {
            outer: Loop2 { segs },
            holes: vec![],
        };
        (
            solidcore_ops::prism::extrude_planar_regions(
                &plane,
                &[region],
                offset.min(end),
                offset.max(end),
            )?,
            area.abs(),
        )
    };
    let volume = body.volume(1e-8)?;
    let expected = area * depth.abs();
    if !volume.is_finite() || (volume - expected).abs() > 0.001_f64.max(expected * 1e-6) {
        return Err("Объём не совпал с площадью профиля × глубину".into());
    }
    Ok((body, volume))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles() {
        for plane in ["XY", "XZ", "YZ"] {
            let points = [
                [0., 0.],
                [0., 20.],
                [10., 20.],
                [10., 10.],
                [20., 10.],
                [20., 0.],
            ];
            let (body, v) = extrude(plane, &points, false, 3., -4.).unwrap();
            assert!((v - 1200.).abs() < 1e-4);
            assert!(step(&body).unwrap().contains("MANIFOLD_SOLID_BREP"));
            let (body, _) = extrude(plane, &[[0., 0.], [10., 0.]], true, 0., 10.).unwrap();
            assert!(step(&body).unwrap().contains("CYLINDRICAL_SURFACE"));
        }
        assert!(
            extrude(
                "XY",
                &[[0., 0.], [10., 10.], [0., 10.], [10., 0.]],
                false,
                0.,
                5.
            )
            .is_err()
        );
    }
}

pub use solidcore_ops::Body;

/// Keep the negative half-space of a plane. Bound the cutter by the entire
/// solid, including its curved faces, rather than a fixed modelling size.
pub fn trim_to_plane(
    body: Body,
    origin: [f64; 3],
    normal: [f64; 3],
) -> Result<(Body, f64), Box<dyn std::error::Error>> {
    let [x, y, z] = normal;
    let length = x.hypot(y).hypot(z);
    if !length.is_finite() || (length - 1.).abs() > 1e-7 || !origin.iter().all(|v| v.is_finite()) {
        return Err("Некорректная плоскость окончания".into());
    }
    let (a, b, c) = if z.abs() < 0.95 {
        (-y, x, 0.)
    } else {
        (z, 0., -x)
    };
    let u = [a, b, c].map(|v| v / a.hypot(b).hypot(c));
    let v = [
        y * u[2] - z * u[1],
        z * u[0] - x * u[2],
        x * u[1] - y * u[0],
    ];
    let (lo, hi) = body.bounds()?;
    let radius = 1.
        + (0..3)
            .map(|i| (lo[i] - origin[i]).abs().max((hi[i] - origin[i]).abs()))
            .sum::<f64>();
    let clip = make_box([-radius; 3], [2. * radius, 2. * radius, radius])?;
    let row = |[a, b, c]: [f64; 3]| [a, b, c, 0.];
    clip.transform(&[
        row(u),
        row(v),
        row(normal),
        [origin[0], origin[1], origin[2], 1.],
    ])?;
    let result = solidcore_ops::boolean::intersect_copies(&body, &clip)?
        .ok_or("Грань отсекает всю область")?;
    let volume = result.volume(1e-8)?;
    if !volume.is_finite() || volume <= 0. {
        return Err("Пустое выдавливание".into());
    }
    Ok((result, volume))
}

/// Local U,V,N axes and face origin in world millimetres. SolidCore uses row vectors.
pub fn combine(
    base: Body,
    tool: Body,
    frame: [[f64; 3]; 4],
    cut: bool,
) -> Result<(Body, f64), Box<dyn std::error::Error>> {
    combine_with_inputs(base, tool, frame, cut, Vec::new())
}

/// Fuse all operands before checking connectivity. An intermediate may be
/// disconnected when several sketch islands are bridged by the last input.
pub fn combine_with_inputs(
    base: Body,
    tool: Body,
    frame: [[f64; 3]; 4],
    cut: bool,
    inputs: Vec<Body>,
) -> Result<(Body, f64), Box<dyn std::error::Error>> {
    if cut && !inputs.is_empty() {
        return Err("Вырез не поддерживает объединение тел".into());
    }
    let [u, v, n, o] = frame;
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    if !frame
        .iter()
        .flatten()
        .all(|x| x.is_finite() && x.abs() < 1e6)
        || [u, v, n].iter().any(|&a| (dot(a, a) - 1.).abs() > 1e-8)
        || dot(u, v).abs() > 1e-8
        || (0..3).any(|i| (cross[i] - n[i]).abs() > 1e-8)
    {
        return Err("Некорректные оси эскиза".into());
    }
    let row = |a: [f64; 3]| [a[0], a[1], a[2], 0.];
    tool.transform(&[row(u), row(v), row(n), [o[0], o[1], o[2], 1.]])?;
    let before = base.volume(1e-8)?;
    let op = if cut {
        BooleanOp::Subtract
    } else {
        BooleanOp::Union
    };
    let mut body = boolean(base, tool, op)?.ok_or("Операция удаляет всё тело")?;
    for input in inputs {
        body = boolean(body, input, BooleanOp::Union)?.ok_or("Не удалось объединить тела")?;
    }
    let after = body.volume(1e-8)?;
    if !after.is_finite()
        || after <= 0.
        || (if cut { before - after } else { after - before }) <= 1e-8
    {
        return Err("Объём не изменился. Проверьте направление и положение контура".into());
    }
    if step(&body)?.matches("MANIFOLD_SOLID_BREP(").count() > 1 {
        return Err("Операция создаёт раздельные тела".into());
    }
    Ok((body, after))
}
#[test]
fn boolean_on_face() {
    let frame = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [40., 25., 10.]];
    let base = make_box([0.; 3], [80., 50., 10.]).unwrap();
    let boss = make_cylinder([0., 0., 0.], 10., 5.).unwrap();
    let (part, v) = combine(base, boss, frame, false).unwrap();
    assert!((v - 40000. - 500. * std::f64::consts::PI).abs() < 0.001);
    let hole = make_cylinder([0., 0., -15.], 3., 15.).unwrap();
    let mut top = frame;
    top[3][2] = 15.;
    let (_, v) = combine(part, hole, top, true).unwrap();
    assert!((v - 40000. - 365. * std::f64::consts::PI).abs() < 0.001);
}

pub fn finish_edges(
    body: &Body,
    ids: &[usize],
    size: f64,
    round: bool,
) -> Result<f64, Box<dyn std::error::Error>> {
    finish_contour(
        body,
        ids,
        size,
        EdgeTreatment::Constant {
            round,
            corner: false,
        },
        false,
    )
}

pub enum EdgeTreatment {
    Constant {
        round: bool,
        corner: bool,
    },
    TwoDistances {
        second: f64,
        flip: bool,
    },
    DistanceAngle {
        degrees: f64,
        flip: bool,
    },
    Variable {
        start: [f64; 3],
        end_radius: f64,
        stations: [[f64; 2]; 5],
    },
    Advanced {
        g2: bool,
        chord: bool,
        setback: f64,
        smooth: bool,
        radii: Option<[f64; 7]>,
    },
}

pub fn finish_contour(
    body: &Body,
    ids: &[usize],
    size: f64,
    treatment: EdgeTreatment,
    tangent: bool,
) -> Result<f64, Box<dyn std::error::Error>> {
    use solidcore_ops::{Blend, BlendOptions, ChamferSecond, Corners, blend, blend_ordered};
    if !size.is_finite() || !(0.001..=10000.).contains(&size) || ids.is_empty() || ids.len() > 64 {
        return Err("Проверьте размер и выберите от 1 до 64 рёбер".into());
    }
    let (record, order) = body.to_record()?;
    let expanded;
    let ids = if tangent && !matches!(treatment, EdgeTreatment::Variable { .. }) {
        expanded =
            solidcore_ops::tangent_chain(body, Some(&order), ids, &[], 0.5_f64.to_radians())?
                .members;
        if expanded.len() > 64 {
            return Err("Цепочка длиннее 64 рёбер. Отключите выбор по касательной".into());
        }
        expanded.as_slice()
    } else {
        ids
    };
    match treatment {
        EdgeTreatment::Advanced {
            g2,
            chord,
            setback,
            smooth,
            radii,
        } => {
            let mut sizes = vec![size; ids.len()];
            if let Some(per_edge) = radii {
                if tangent || ids.len() > 8 {
                    return Err(
                        "Для отдельных радиусов выберите до восьми рёбер без цепочки".into(),
                    );
                }
                for (value, r) in sizes.iter_mut().skip(1).zip(per_edge) {
                    if !(0.001..=10000.).contains(&r) {
                        return Err("Проверьте радиусы рёбер".into());
                    }
                    *value = r;
                }
            }
            let kind = if g2 {
                Blend::Curvature
            } else if chord {
                Blend::Chord
            } else {
                Blend::Round
            };
            let mut corners = Vec::new();
            if setback > 0. {
                let mut counts = std::collections::BTreeMap::new();
                for &id in ids {
                    let [a, b] = record.edges.get(id).ok_or("Не найдено ребро")?.vertices;
                    if a != b {
                        for v in [a, b] {
                            *counts.entry(v as usize).or_insert(0) += 1;
                        }
                    }
                }
                for (vertex, n) in counts {
                    if n >= 3 {
                        corners.push(solidcore_ops::SetBack {
                            vertex,
                            distance: setback,
                        });
                    }
                }
                if corners.is_empty() {
                    return Err("Выберите не менее трёх рёбер с общей вершиной".into());
                }
            }
            let mut opts = BlendOptions::default();
            if smooth && !g2 && !chord {
                opts.turn = solidcore_ops::Turn::Auto;
            }
            let result = blend_ordered(
                body,
                &order,
                kind,
                ids,
                &sizes,
                &corners,
                Corners::Filled,
                opts,
            )
            .map_err(|e| format!("Измените размер, отступ или набор рёбер ({e})"))?;
            if result.made.is_empty() || result.dropped.iter().any(|d| *d) {
                return Err("Обработаны не все рёбра".into());
            }
        }
        EdgeTreatment::Variable {
            start,
            end_radius,
            stations,
        } => {
            if ids.len() != 1 {
                return Err("Для переменного радиуса выберите одно незамкнутое ребро".into());
            }
            let mut knots = vec![0., 0.];
            let mut radii = vec![size];
            for [t, r] in stations {
                if t == 0. && r == 0. {
                    continue;
                }
                if !(t > *knots.last().unwrap() && t < 1.) || !(0.001..=10000.).contains(&r) {
                    return Err("Расположите точки по порядку между началом и концом ребра".into());
                }
                knots.push(t);
                radii.push(r);
            }
            knots.extend([1., 1.]);
            radii.push(end_radius);
            solidcore_ops::fillet_variable_ordered(body, &order, ids[0], start, 1, &knots, &radii)
                .map_err(|e| format!("Проверьте радиусы в начале и конце ребра ({e})"))?;
        }
        EdgeTreatment::TwoDistances { second, flip }
        | EdgeTreatment::DistanceAngle {
            degrees: second,
            flip,
        } => {
            let other = if matches!(treatment, EdgeTreatment::DistanceAngle { .. }) {
                ChamferSecond::Angle(second.to_radians())
            } else {
                ChamferSecond::Distance(second)
            };
            let axis = [0., 0., 1.];
            let first = blend::chamfer_first_faces_ordered(body, &order, ids, axis)?;
            let mut sides = Vec::new();
            for (&edge, (face, _)) in ids.iter().zip(first) {
                let face = if flip {
                    blend::edge_faces_along_ordered(body, &order, edge, axis)?
                        .into_iter()
                        .find(|(i, _)| *i != face)
                        .ok_or("У ребра нет второй грани")?
                        .0
                } else {
                    face
                };
                sides.push(face);
            }
            solidcore_ops::chamfer_sides_ordered(body, &order, ids, &sides, size, other)
                .map_err(|e| format!("Измените отступы фаски или направление ({e})"))?;
        }
        EdgeTreatment::Constant { round, corner } => {
            let mut opts = BlendOptions::default();
            if corner && round {
                opts.turn = solidcore_ops::Turn::Auto;
            }
            if corner && !round {
                opts.chamfer_corner = solidcore_ops::ChamferCorner::Facet;
            }
            let operation = if round { Blend::Round } else { Blend::Chamfer };
            let result = blend_ordered(
                body,
                &order,
                operation,
                ids,
                &vec![size; ids.len()],
                &[],
                Corners::Filled,
                opts,
            )
            .map_err(|e| {
                format!("Не удалось обработать рёбра. Уменьшите размер или измените выбор ({e})")
            })?;
            if result.dropped.iter().any(|d| *d) || result.made.is_empty() {
                return Err("Обработаны не все рёбра".into());
            }
        }
    }
    let v = body.volume(1e-8)?;
    if !v.is_finite() || v <= 0. {
        return Err("Некорректное тело после обработки рёбер".into());
    }
    Ok(v)
}
#[test]
fn step_rounds_preserve_procedural_model() -> Result<(), Box<dyn std::error::Error>> {
    let start = [0., 0., 10.];
    for treatment in [
        EdgeTreatment::Variable {
            start,
            end_radius: 1.8,
            stations: [[0.35, 3.8], [0.65, 2.4], [0.; 2], [0.; 2], [0.; 2]],
        },
        EdgeTreatment::Advanced {
            g2: true,
            chord: false,
            setback: 0.,
            smooth: false,
            radii: None,
        },
    ] {
        let b = make_box([0.; 3], [40., 20., 10.])?;
        let (r, _) = b.to_record()?;
        let id = r.edges.iter().position(|edge| {
            let ends = edge.vertices.map(|i| r.vertices[i as usize].point);
            ends.contains(&start) && ends.contains(&[40., 0., 10.])
        }).unwrap();
        let v = finish_contour(&b, &[id], 1.2, treatment, false)?;
        let before = b.to_record()?.0;
        let text = step(&b)?;
        assert!(text.contains("MANIFOLD_SOLID_BREP"));
        assert!(text.contains("B_SPLINE_SURFACE_WITH_KNOTS"));
        assert!(before == b.to_record()?.0);
        assert!((b.volume(1e-8)? - v).abs() < 1e-6);
    }
    Ok(())
}

#[test]
fn edge_finishing() {
    for round in [true, false] {
        let b = make_box([0.; 3], [20.; 3]).unwrap();
        let v = finish_edges(&b, &[0], 2., round).unwrap();
        let removed = if round { 4. - std::f64::consts::PI } else { 2. };
        assert!((v - (8000. - 20. * removed)).abs() < 0.001, "{v}");
        assert!(step(&b).unwrap().contains("MANIFOLD_SOLID_BREP"));
    }
}

pub fn overlap(a: &Body, b: &Body) -> Result<f64, Box<dyn std::error::Error>> {
    let Some(body) = solidcore_ops::boolean::intersect_copies(a, b)? else {
        return Ok(0.);
    };
    let v = body.volume(1e-8)?.abs();
    if !v.is_finite() {
        return Err("Не удалось измерить пересечение".into());
    }
    Ok(v)
}

#[derive(Clone)]
pub struct Projection {
    pub circles: Vec<([f64; 2], f64)>,
    pub paths: Vec<(bool, Vec<[f64; 2]>)>,
    pub uncertain: usize,
}
pub fn views(parts: &[&Body]) -> Result<Vec<Projection>, Box<dyn std::error::Error>> {
    use solidcore_ops::hlr::*;
    use solidcore_record::{Seg2, Vec3};
    let opts = Options {
        tangent_edges: false,
        freeform: true,
        ..Default::default()
    };
    let mut defs = Vec::new();
    let mut scene = Vec::new();
    let x = Vec3 {
        x: 1.,
        y: 0.,
        z: 0.,
    };
    let y = Vec3 {
        x: 0.,
        y: 1.,
        z: 0.,
    };
    let z = Vec3 {
        x: 0.,
        y: 0.,
        z: 1.,
    };
    for (i, p) in parts.iter().enumerate() {
        let (record, _) = p.to_record()?;
        defs.push(prepare(&record, &opts)?);
        scene.push(Placement {
            body: i,
            rotation: [x, y, z],
            translation: Vec3 {
                x: 0.,
                y: 0.,
                z: 0.,
            },
        });
    }
    let mut out = vec![];
    for view in [
        View::new(y, z)?,
        View::new(Vec3 { z: -1., ..z }, y)?,
        View::new(x, z)?,
    ] {
        let result = hidden_lines(&defs, &scene, &view, &opts, &|| false)?;
        let mut paths = vec![];
        let mut arcs: Vec<([f64; 2], f64, f64)> = vec![];
        let mut uncertain = result.unsupported.len();
        for line in result.lines {
            for piece in line.pieces {
                if piece.covered {
                    continue;
                }
                if piece.visibility == Visibility::Uncertain {
                    uncertain += 1
                }
                for seg in piece.geometry {
                    if piece.visibility == Visibility::Visible
                        && let Seg2::Arc {
                            center,
                            radius,
                            sweep,
                            ..
                        } = seg
                    {
                        if let Some(q) = arcs.iter_mut().find(|q| {
                            (q.0[0] - center.x).hypot(q.0[1] - center.y) < 1e-5
                                && (q.1 - radius).abs() < 1e-5
                        }) {
                            q.2 += sweep.abs();
                        } else {
                            arcs.push(([center.x, center.y], radius, sweep.abs()))
                        }
                    }
                    let points = sample(seg);
                    let count = points.len() - 1;
                    if piece.visibility == Visibility::Visible && matches!(seg, Seg2::Conic { .. })
                    {
                        let [x, y] = points[0];
                        let [u, v] = [points[count / 2][0] - x, points[count / 2][1] - y];
                        let [w, z] = [points[count][0] - x, points[count][1] - y];
                        let den = 2. * (u * z - v * w);
                        if den.abs() > 1e-10 {
                            let a = u * u + v * v;
                            let b = w * w + z * z;
                            let cx = x + (z * a - v * b) / den;
                            let cy = y + (u * b - w * a) / den;
                            let radius = (x - cx).hypot(y - cy);
                            if points
                                .iter()
                                .all(|p| ((p[0] - cx).hypot(p[1] - cy) - radius).abs() < 1e-6)
                            {
                                let sweep = points
                                    .windows(2)
                                    .map(|p| {
                                        2. * (((p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])
                                            / (2. * radius))
                                            .min(1.))
                                        .asin()
                                    })
                                    .sum::<f64>();
                                if let Some(q) = arcs.iter_mut().find(|q| {
                                    (q.0[0] - cx).hypot(q.0[1] - cy) < 1e-5
                                        && (q.1 - radius).abs() < 1e-5
                                }) {
                                    q.2 += sweep
                                } else {
                                    arcs.push(([cx, cy], radius, sweep))
                                }
                            }
                        }
                    }
                    paths.push((piece.visibility != Visibility::Visible, points));
                }
            }
        }
        if paths.is_empty() {
            return Err("Пустая проекция".into());
        }
        let circles = arcs
            .into_iter()
            .filter(|q| q.2 >= std::f64::consts::TAU - 1e-5)
            .map(|q| (q.0, q.1))
            .collect();
        out.push(Projection {
            paths,
            uncertain,
            circles,
        });
    }
    Ok(out)
}
fn sample(seg: Seg2) -> Vec<[f64; 2]> {
    let count = match seg {
        Seg2::Line { .. } => 1,
        Seg2::Arc { sweep, .. } => (sweep.abs() * 32.).ceil().max(2.) as usize,
        _ => 48,
    };
    let points: Vec<[f64; 2]> = (0..=count)
        .map(|k| {
            let t = k as f64 / count as f64;
            let u = 1. - t;
            let pair = |p: solidcore_record::Vec2| [p.x, p.y];
            let blend = |a, b: [f64; 2]| std::array::from_fn(|j| u * pair(a)[j] + t * b[j]);
            match seg {
                Seg2::Line { a, b } => blend(a, pair(b)),
                Seg2::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => {
                    let (s, c) = (start + t * sweep).sin_cos();
                    [center.x + radius * c, center.y + radius * s]
                }
                Seg2::Conic { a, apex, b, w } => std::array::from_fn(|j| {
                    (u * u * pair(a)[j] + 2. * w * u * t * pair(apex)[j] + t * t * pair(b)[j])
                        / (u * u + 2. * w * u * t + t * t)
                }),
                Seg2::Cubic { p0, p1, p2, p3 } => std::array::from_fn(|j| {
                    u * u * u * pair(p0)[j]
                        + 3. * u * u * t * pair(p1)[j]
                        + 3. * u * t * t * pair(p2)[j]
                        + t * t * t * pair(p3)[j]
                }),
                Seg2::Bezier { n, p } => {
                    let mut q = p.map(pair);
                    for l in (1..=n as usize).rev() {
                        for i in 0..l {
                            q[i] = std::array::from_fn(|j| q[i][j] * u + q[i + 1][j] * t)
                        }
                    }
                    q[0]
                }
            }
        })
        .collect();
    points
}
pub type Rings = Vec<Vec<[f64; 2]>>;
pub fn section(
    body: &Body,
    view: usize,
    level: f64,
) -> Result<Vec<Rings>, Box<dyn std::error::Error>> {
    let plane = match view {
        0 => Plane {
            origin: Vec3 {
                x: 0.,
                y: level,
                z: 0.,
            },
            x: Vec3::X,
            y: Vec3::Z,
        },
        1 => Plane {
            origin: Vec3 {
                x: 0.,
                y: 0.,
                z: level,
            },
            x: Vec3::X,
            y: Vec3::Y,
        },
        2 => Plane {
            origin: Vec3 {
                x: level,
                y: 0.,
                z: 0.,
            },
            x: Vec3 {
                x: 0.,
                y: -1.,
                z: 0.,
            },
            y: Vec3::Z,
        },
        _ => return Err("Плоскость сечения не определена".into()),
    };
    let regions = solidcore_ops::prism::plane_section_regions(body, &plane, 1e-6)?;
    let mut out = vec![];
    for region in regions {
        let mut rings = vec![];
        for path in region.loops() {
            let mut p: Vec<[f64; 2]> = vec![];
            for seg in &path.segs {
                let points = sample(seg.clone());
                if let Some(q) = p.last()
                    && (q[0] - points[0][0]).hypot(q[1] - points[0][1]) > 1e-4
                {
                    return Err("Разрыв контура сечения".into());
                }
                p.extend(points);
            }
            if p.len() < 3 {
                return Err("Пустой контур".into());
            }
            p.push(p[0]);
            rings.push(p);
        }
        out.push(rings)
    }
    Ok(out)
}
pub fn clip(
    body: &Body,
    lo: [f64; 3],
    hi: [f64; 3],
) -> Result<Option<Body>, Box<dyn std::error::Error>> {
    let block = make_box(lo, std::array::from_fn(|k| hi[k] - lo[k]))?;
    Ok(solidcore_ops::boolean::intersect_copies(body, &block)?)
}
#[test]
fn section_with_bores() {
    let (p, _) = build(Plate::SAMPLE).unwrap();
    let r = section(&p, 1, 1.).unwrap();
    assert_eq!(r.len(), 1);
    // build() drills two bores, so the region has an outer loop and two holes.
    assert_eq!(r[0].len(), 3);
    let back = clip(&p, [-5., 0., 1.], [200., 200., 200.])
        .unwrap()
        .unwrap();
    assert!(back.volume(1e-7).unwrap() > 0.);
}

pub fn prism(
    axes: &str,
    region: Region2,
    offset: f64,
    depth: f64,
) -> Result<(Body, f64), Box<dyn std::error::Error>> {
    prisms(axes, &[region], offset, depth)
}
pub fn prisms(
    axes: &str,
    regions: &[Region2],
    offset: f64,
    depth: f64,
) -> Result<(Body, f64), Box<dyn std::error::Error>> {
    drafted_prisms(axes, regions, offset, depth, offset, 0.)
}

/// Draft starts at the sketch's offset plane. Both sides grow outwards for
/// positive angles. The kernel uses radians and the opposite sign convention.
pub fn drafted_prisms(
    axes: &str,
    regions: &[Region2],
    offset: f64,
    depth: f64,
    start: f64,
    degrees: f64,
) -> Result<(Body, f64), Box<dyn std::error::Error>> {
    use solidcore_ops::sweep::{self, Curve, DraftCorner};
    let plane = match axes {
        "XY" => Plane::XY,
        "YZ" => Plane::YZ,
        "XZ" => Plane {
            origin: Vec3::ZERO,
            x: Vec3::X,
            y: Vec3::Z,
        },
        _ => return Err("Плоскость не определена".into()),
    };
    if !depth.is_finite()
        || !offset.is_finite()
        || depth.abs() < 0.001
        || depth.abs() > 1e5
        || offset.abs() > 1e5
    {
        return Err("Проверьте глубину и смещение".into());
    }
    let low = offset.min(offset + depth);
    let high = offset.max(offset + depth);
    let b = if degrees == 0. {
        solidcore_ops::prism::extrude_planar_regions(&plane, regions, low, high)?
    } else {
        if !degrees.is_finite()
            || degrees.abs() >= 90.
            || !start.is_finite()
            || start < low - 1e-8
            || start > high + 1e-8
        {
            return Err(
                "Проверьте начальную плоскость и угол уклона (меньше 90° по модулю)".into(),
            );
        }
        let axis = match axes {
            "XZ" => [0., -1., 0.],
            "YZ" => [1., 0., 0.],
            _ => [0., 0., 1.],
        };
        let plane = Plane {
            origin: Vec3 {
                x: axis[0] * start,
                y: axis[1] * start,
                z: axis[2] * start,
            },
            ..plane
        };
        let mut result = None;
        for height in [low - start, high - start] {
            if height.abs() < 1e-9 {
                continue;
            }
            let sweep_ring =
                |ring: &Loop2, angle: f64| -> Result<Body, Box<dyn std::error::Error>> {
                    if let Some((_, radius)) = solidcore_ops::prism::loop_circle(ring)
                        && radius + height.abs() * angle.tan() <= 1e-7
                    {
                        return Err(
                            "Уклон сводит окружность в точку. Уменьшите угол или расстояние".into(),
                        );
                    }
                    let edges = ring
                        .segs
                        .iter()
                        .map(|s| Curve::from_seg2(s, &plane))
                        .collect::<Option<Vec<_>>>()
                        .ok_or("Недопустимый сегмент профиля")?;
                    let curves = sweep::join_profile_arcs(&edges)?;
                    let corner = if curves.iter().any(|e| matches!(e, Curve::Nurbs { .. })) {
                        DraftCorner::Tangent
                    } else {
                        DraftCorner::Curvature
                    };
                    Ok(sweep::extrude(
                        &curves,
                        axis.map(|c| c * height.signum()),
                        height.abs(),
                        -angle,
                        corner,
                        true,
                    )
                    .map_err(|e| {
                        format!("Не удалось построить уклон. Проверьте угол и глубину ({e})")
                    })?)
                };
            for region in regions {
                let mut piece = sweep_ring(&region.outer, degrees.to_radians())?;
                for hole in &region.holes {
                    let tool = sweep_ring(hole, -degrees.to_radians())?;
                    piece = boolean(piece, tool, BooleanOp::Subtract)?
                        .ok_or("Уклон уничтожает стенки")?;
                }
                result = Some(if let Some(prev) = result {
                    boolean(prev, piece, BooleanOp::Union)?
                        .ok_or("Не удалось соединить стороны уклона")?
                } else {
                    piece
                });
            }
        }
        result.ok_or("Пустая область выдавливания")?
    };
    let v = b.volume(1e-8)?;
    if !v.is_finite() || v <= 0. {
        return Err("Пустая область".into());
    }
    Ok((b, v))
}

pub fn slice_edges(
    body: &Body,
    axes: usize,
    height: f64,
) -> Result<Rings, Box<dyn std::error::Error>> {
    if !height.is_finite() || height.abs() > 100000. {
        return Err("Проверьте положение сечения".into());
    }
    let plane = match axes {
        0 => Plane {
            origin: Vec3 {
                x: 0.,
                y: 0.,
                z: height,
            },
            ..Plane::XY
        },
        1 => Plane {
            origin: Vec3 {
                x: 0.,
                y: -height,
                z: 0.,
            },
            x: Vec3::X,
            y: Vec3::Z,
        },
        2 => Plane {
            origin: Vec3 {
                x: height,
                y: 0.,
                z: 0.,
            },
            ..Plane::YZ
        },
        _ => return Err("Неизвестная плоскость".into()),
    };
    let mut edges = Vec::new();
    for r in solidcore_ops::prism::plane_section_regions(body, &plane, 1e-6)? {
        for path in r.loops() {
            for seg in &path.segs {
                edges.push(sample(seg.clone()))
            }
        }
    }
    if edges.is_empty() {
        return Err("Плоскость не пересекает тело".into());
    }
    Ok(edges)
}
