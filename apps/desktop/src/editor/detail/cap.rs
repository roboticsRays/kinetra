//! A rolling sphere tangent to the two flanks and the middle face.
//! On the middle plane the three equal signed distances reduce to a line.
use super::*;
use modify::{add, cross, dot, unit};
use solidarcad_step::{Body, EdgeTreatment, finish_contour};

pub(super) struct Section {
    pub radius: f64,
    pub seam: V,
    pub tangent: V,
    pub rate: f64,
    pub normals: [V; 3],
}
pub(super) fn section(m: &Mesh, ids: &[usize]) -> Result<Section> {
    let &[a, b] = ids else {
        return Err("Выберите среднюю грань".into());
    };
    let middle = m.edge_faces[a]
        .iter()
        .find(|f| m.edge_faces[b].contains(f))
        .ok_or("Рёбра не ограничивают один торец")?;
    let n = Support::pick(m, *middle)?.frame[2];
    let side = |id: usize| -> Result<(V, V, EdgeKey)> {
        let face = m.edge_faces[id]
            .iter()
            .find(|f| *f != middle)
            .ok_or("Нет боковой грани")?;
        let u = Support::pick(m, *face)?.frame[2];
        let k = 1. - dot(n, u);
        if k < 1e-7 {
            return Err("Смежные грани совпадают".into());
        }
        let edge = EdgeKey::from(m, id)?;
        Ok((u, u.map(|v| v / k), edge))
    };
    let (u, ua, left) = side(a)?;
    let (v, va, right) = side(b)?;
    let a_dir = unit(cross(n, u)).ok_or("Не найдена образующая")?;
    let b_dir = unit(cross(n, v)).ok_or("Не найдена образующая")?;
    // Adjacent edges sharing an endpoint are not opposite flanks.
    let width = add(right.mid, left.mid, -1.);
    if dot(u, width) >= -1e-6
        || dot(v, width) <= 1e-6
        || dot(a_dir, b_dir) > -1e-6
        || left.ends.iter().any(|&p| {
            right.ends.iter().any(|&q| {
                let d = add(p, q, -1.);
                dot(d, d) < 1e-12
            })
        })
    {
        return Err("Выберите противоположные выпуклые рёбра торца".into());
    }
    let mid = add(left.mid, width, 0.5);
    let diff = add(ua, va, -1.);
    let cut = add(diff, n, -dot(diff, n));
    let tangent = unit(cross(n, cut)).ok_or("Не найдена линия касания")?;
    let radius_at = |p: V| dot(ua, add(left.mid, p, -1.));
    let seam = add(
        mid,
        cut,
        (radius_at(mid) - dot(va, add(right.mid, mid, -1.))) / dot(cut, cut),
    );
    let radius = radius_at(seam);
    let rate = -dot(ua, tangent);
    if !radius.is_finite() || radius <= 0.001 || !rate.is_finite() {
        return Err("Не удалось вписать дугу между стенками".into());
    }
    Ok(Section {
        radius,
        seam,
        tangent,
        rate,
        normals: [u, n, v],
    })
}
pub(super) fn apply(body: Body, mesh: &Mesh, ids: &[usize]) -> Result<(Body, f64)> {
    let s = section(mesh, ids)?;
    if s.rate.abs() > 1e-8 {
        return tapered(body, &s);
    }
    let v = finish_contour(
        &body,
        ids,
        s.radius,
        EdgeTreatment::Constant {
            round: true,
            corner: false,
        },
        false,
    )?;
    Ok((body, v))
}

// For diverging edges the centres move along a line and the sphere radius
// varies linearly. Their envelope is a cone. Split at the common chord of
// the two contact generators so only the cap is trimmed, not the whole body.
fn tapered(body: Body, s: &Section) -> Result<(Body, f64)> {
    use solidarcad_step::{BooleanOp, boolean, trim_to_plane};
    let [u, n, v] = s.normals;
    let origin = add(s.seam, n, -s.radius);
    let tangent = add(s.tangent, n, -s.rate);
    let z = unit(tangent)
        .ok_or("Не определена ось скругления")?
        .map(|x| x * s.rate.signum());
    let contact = add(origin, u, s.radius);
    let mut through = unit(cross(add(u, v, -1.), add(tangent, u, s.rate)))
        .ok_or("Не найдена плоскость касания")?;
    if dot(through, add(s.seam, contact, -1.)) < 0. {
        through = through.map(|v| -v)
    }
    let (lo, hi) = body.bounds()?;
    let t = |sign: f64| {
        dot(
            z,
            add(
                std::array::from_fn(|i| if z[i] * sign > 0. { hi[i] } else { lo[i] }),
                origin,
                -1.,
            ),
        )
    };
    let slope = s.rate.abs();
    let base = s.radius * slope.hypot(1.);
    let start = (t(-1.) - 1.).max(-base / slope + 1e-4);
    let end = t(1.) + 1.;
    let cone = solidarcad_step::make_cone(
        [0.; 3],
        base + slope * start,
        base + slope * end,
        end - start,
    )?;
    let y = unit(cross(n, z)).ok_or("Не определено направление конуса")?;
    let x = cross(y, z);
    assembly::Pose::from_frame([x, y, z, add(origin, z, start)]).apply(&cone)?;
    let initial = body.volume(1e-8)?;
    let (front, _) = trim_to_plane(body.copy()?, contact, through.map(|v| -v))?;
    let (back, _) = trim_to_plane(body, contact, through)?;
    let cap = boolean(front, cone, BooleanOp::Intersect)?.ok_or("Линии касания вне тела")?;
    let result =
        boolean(back, cap, BooleanOp::Union)?.ok_or("Не удалось присоединить скругление")?;
    let volume = result.volume(1e-8)?;
    if !(volume > 0. && volume < initial) {
        return Err("Проверьте толщину стенок".into());
    }
    Ok((result, volume))
}

#[test]
fn cap_tapered_length() -> Result<()> {
    let mut base = model3::Op::new("box", None);
    base.args["height"] = serde_json::json!(25.);
    let mut draft = model3::Op::new("draft", None);
    draft.args = serde_json::json!({"neutral":"YZ","angle":6.,"faces":[[20,0,9]]});
    let p = Profile {
        base: Some(base),
        model_id: 1,
        details: vec![Detail {
            id: 1,
            after: 0,
            disabled: false,
            expressions: Default::default(),
            kind: Kind::Model(draft),
        }],
        ..Default::default()
    }
    .make()?;
    let m = p.local();
    let top = p
        .pick_geometry()?
        .face_at([20., 10., 25.].into(), 1e-5)
        .unwrap() as u32;
    let ids: Vec<_> = m
        .edge_faces
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let k = EdgeKey::from(m, i).ok()?;
            (f.contains(&top) && (k.ends[0][0] - k.ends[1][0]).abs() > 39.).then_some(i)
        })
        .collect();
    let s = section(m, &ids)?;
    assert!(s.rate.abs() > 0.01);
    let (out, v) = apply(p.body()?.copy()?, m, &ids)?;
    assert!(v < p.volume && v > 0.8 * p.volume, "{v}");
    assert!(solidarcad_step::step(&out)?.contains("CONICAL_SURFACE"));
    Ok(())
}

#[test]
fn cap_sloping_flanks() -> Result<()> {
    let make = |args| {
        Profile {
            base: Some(model3::Op::new("box", None)),
            details: vec![Detail {
                id: 1,
                after: 0,
                disabled: false,
                expressions: Default::default(),
                kind: Kind::Model({
                    let mut o = model3::Op::new("draft", None);
                    o.args = args;
                    o
                }),
            }],
            model_id: 1,
            ..Default::default()
        }
        .make()
    };
    for selected in [
        serde_json::json!([[19, 0, 6]]),
        serde_json::json!([[19, 0, 6], [19, 20, 6]]),
    ] {
        let p = make(serde_json::json!({"neutral":"XY","angle":8.,"faces":selected}))?;
        let m = p.local();
        let top = p
            .pick_geometry()?
            .face_at([20., 10., 10.].into(), 1e-5)
            .unwrap() as u32;
        let ids: Vec<_> = m
            .edge_faces
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let k = EdgeKey::from(m, i).ok()?;
                (f.contains(&top) && (k.ends[0][0] - k.ends[1][0]).abs() > 39.).then_some(i)
            })
            .collect();
        let s = section(m, &ids)?;
        let count = selected.as_array().unwrap().len() as f64;
        let expected = (20. - 10. * count * 8_f64.to_radians().tan())
            / (2. - count + count * 41_f64.to_radians().tan());
        assert!((s.radius - expected).abs() < 1e-5, "{}", s.radius);
        let (body, v) = apply(p.body()?.copy()?, m, &ids)?;
        assert!(v < p.volume && v > 0.);
        assert!(solidarcad_step::step(&body)?.contains("MANIFOLD_SOLID_BREP"));
    }
    Ok(())
}
