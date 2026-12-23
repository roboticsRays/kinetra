//! Piecewise planar parting lines. Each hinge lies on its own wall, in
//! the local coordinates used by the feature. There is no global split plane.
use super::*;

fn norm(v: Point) -> f64 {
    dot(v, v).sqrt()
}
fn project(p: Point, q: Point, n: Point) -> Point {
    add(p, n, dot(add(q, p, -1.), n))
}
fn join(parts: Vec<kernel::Body>) -> Result<kernel::Body> {
    let mut pieces = parts.iter();
    let mut solid = closed(pieces.next().ok_or("Нет секций уклона")?)?;
    for p in pieces {
        solid = boolean(solid, closed(p)?, BooleanOp::Union)?
            .ok_or("Не удалось сшить стороны уклона")?;
    }
    Ok(kernel::Body::from_record(solid.to_record()?.0)?)
}

struct Wall {
    at: Point,
    normal: Point,
    along: Point,
    up: Point,
    segments: Vec<[Point; 2]>,
}

pub(super) fn draft(
    b: &kernel::Body,
    points: &[Point],
    path: &[[Point; 2]],
    shift: Point,
    pull: Point,
    angles: [f64; 2],
) -> Result<Body> {
    if path.is_empty() || path.len() > 64 {
        return Err("Укажите от 1 до 64 участков линии разъёма".into());
    }
    let pull = unit(pull).ok_or("Не задано направление вытяжки")?;
    let mut walls = Vec::new();
    for &at in points {
        let id = b.face_at(at.into(), 1e-5).ok_or("Не найдена стенка")?;
        if b.planar_face(id).is_none() {
            return Err("Для разъёма по линии выберите плоские стенки".into());
        }
        let normal = xyz(b
            .face_normal_at(id, at.into())?
            .ok_or("Не найдена нормаль стенки")?);
        let along =
            unit(cross(normal, pull)).ok_or("Направление вытяжки перпендикулярно стенке")?;
        walls.push(Wall {
            at,
            normal,
            along,
            up: cross(along, normal),
            segments: vec![],
        });
    }
    for &ends in path {
        let mut nearest = None;
        let mut distance = f64::INFINITY;
        for (i, w) in walls.iter().enumerate() {
            if dot(add(ends[1], ends[0], -1.), w.along).abs() < 1e-6 {
                continue;
            }
            let dist = ends
                .map(|p| dot(add(p, w.at, -1.), w.normal).abs())
                .into_iter()
                .sum::<f64>();
            if dist < distance {
                nearest = Some(i);
                distance = dist
            }
        }
        let w = &mut walls[nearest.ok_or("Участок разъёма идёт вдоль вытяжки")?];
        let mut edge = ends.map(|p| project(add(p, shift, 1.), w.at, w.normal));
        if dot(edge[0], w.along) > dot(edge[1], w.along) {
            edge.reverse()
        }
        w.segments.push(edge);
    }
    let mut out = None;
    for w in &mut walls {
        if w.segments.is_empty() {
            return Err("Нужен участок разъёма для каждой выбранной стенки".into());
        }
        w.segments
            .sort_by(|a, b| dot(a[0], w.along).total_cmp(&dot(b[0], w.along)));
        if w.segments
            .windows(2)
            .any(|s| norm(add(s[0][1], s[1][0], -1.)) > 1e-5)
        {
            return Err("Соедините участки линии на каждой стенке без разрывов и наложений".into());
        }
        let mut rest = None;
        let mut sections = Vec::new();
        for (idx, &edge) in w.segments.iter().enumerate() {
            let stock = rest.as_ref().or(out.as_ref()).unwrap_or(b);
            if idx + 1 == w.segments.len() {
                sections.push(w.rotate(stock, edge, angles, pull)?);
            } else {
                let mut split =
                    kernel::split_body(stock, &kernel::SplitTool::Plane(frame(edge[1], w.along)?))?;
                if split.len() != 2 {
                    return Err("Вершина линии разъёма должна находиться внутри стенки".into());
                }
                let second = split.pop().unwrap();
                sections.push(w.rotate(&split[0], edge, angles, pull)?);
                rest = Some(second);
            }
        }
        out = Some(if sections.len() == 1 {
            sections.pop().unwrap()
        } else {
            join(sections)?
        });
    }
    closed(out.as_ref().ok_or("Выберите стенку")?)
}

impl Wall {
    fn rotate(
        &self,
        stock: &kernel::Body,
        [a, b]: [Point; 2],
        angles: [f64; 2],
        pull: Point,
    ) -> Result<kernel::Body> {
        let edge = add(b, a, -1.);
        let axis = unit(edge).ok_or("Нулевая длина участка разъёма")?;
        let transverse = cross(axis, self.normal);
        let mid = add(a, edge, 0.5);
        let halves = kernel::split_body(stock, &kernel::SplitTool::Plane(frame(mid, transverse)?))?;
        if !(1..=2).contains(&halves.len()) {
            return Err("Разъём пересекает несколько несвязанных областей".into());
        }
        let mut output = Vec::new();
        let mut changed = false;
        for half in halves {
            let side = dot(
                add(xyz(kernel::measure_mass(&half)?.centroid), mid, -1.),
                transverse,
            );
            let above = side > 0.;
            let angle = angles[if above { 0 } else { 1 }];
            if angle.abs() < 1e-12 {
                output.push(half);
                continue;
            }
            // Find an interior witness even when a hinge terminates at a trimmed corner.
            let mut witness = None;
            for t in [0.5, 0.25, 0.75, 0.1, 0.9] {
                for step in [0.2, 0.05, 0.005, 0.0001, 0.7] {
                    let p = add(add(a, edge, t), self.up, step * side);
                    if let Some(id) = half.face_at(p.into(), 1e-6)
                        && let Some(n) = half.face_normal_at(id, p.into())?
                        && dot(xyz(n), self.normal) > 0.9999999
                    {
                        witness = Some(p);
                        break;
                    }
                }
                if witness.is_some() {
                    break;
                }
            }
            let p = witness.ok_or("Линия разъёма должна проходить по выбранной стенке")?;
            // Measure draft in the pull section. The slope along the hinge
            // compensates its tilt so successive ruled faces share a generator.
            let sign = if above { 1. } else { -1. };
            let delta = (sign * angle.tan() * dot(self.up, pull) - dot(self.normal, pull))
                / (dot(self.up, pull) + sign * angle.tan() * dot(self.normal, pull));
            let turn = (delta / dot(transverse, self.up)).atan();
            if !turn.is_finite() || turn.abs() > 1.569 {
                return Err("Уменьшите угол или наклон линии".into());
            }
            output.push(kernel::transform_face(
                &half,
                p.into(),
                [0.; 3].into(),
                a.into(),
                axis.into(),
                turn,
            )?);
            changed = true;
        }
        if !changed {
            return Err("На выбранной стороне нет стенки. Обратите направление вытяжки".into());
        }
        if output.len() == 1 {
            return Ok(output.pop().unwrap());
        }
        join(output)
    }
}

#[test]
fn spatial_parting_line() -> Result<()> {
    let b = Op::new("box", None).build(&Profile::default(), None)?.0;
    for (faces, line) in [
        (json!([[20, 0, 9]]), json!([[[0, 0, 2], [40, 0, 8]]])),
        (
            json!([[20, 0, 9], [40, 11, 9]]),
            json!([[[0, 0, 2], [40, 0, 8]], [[40, 0, 8], [40, 20, 3]]]),
        ),
        (
            json!([[20, 0, 9]]),
            json!([[[0, 0, 3], [20, 0, 6]], [[20, 0, 6], [40, 0, 4]]]),
        ),
    ] {
        let mut op = Op::new("draft", None);
        op.args = json!({"faces":faces,"neutral":"XY","_parting":line,"_sides":3,"angle":5.,"_angle2":8.});
        let (part, v) = op.build(&Profile::default(), Some(&b))?;
        assert!(v > 7500. && v < 7950., "{v}");
        if line.as_array().unwrap().len() == 1 {
            let expected = 8000. - 560. * (5_f64.to_radians().tan() + 8_f64.to_radians().tan());
            assert!((v - expected).abs() < 1e-4, "{v} expected {expected}");
        }
        assert!(solidarcad_step::step(&part)?.contains("MANIFOLD_SOLID_BREP"));
    }
    Ok(())
}

#[test]
fn spatial_parting_at_boundary() -> Result<()> {
    let b = Op::new("box", None).build(&Profile::default(), None)?.0;
    let mut op = Op::new("draft", None);
    op.args = json!({"faces":[[20,0,9]],"neutral":"XY","_parting":[[[0,0,0],[40,0,0]]],"_sides":1,"angle":5.});
    let (_, v) = op.build(&Profile::default(), Some(&b))?;
    assert!(
        (v - 8000. + 2000. * 5_f64.to_radians().tan()).abs() < 1e-5,
        "{v}"
    );
    Ok(())
}
