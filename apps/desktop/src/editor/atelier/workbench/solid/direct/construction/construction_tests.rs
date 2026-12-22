use super::super::super::sample;
use super::*;
fn model() -> Result<Editor> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.draft = None;
    e.doc = Document::default();
    e.doc.parts.push(sample::part(
        1,
        "Блок",
        vec![sample::block(0., 20., 0., 20., 0., 20.)?],
    )?);
    e.doc.parts.push(sample::part(
        2,
        "Вал",
        vec![sample::shaft([50., 0., 0.], [50., 0., 30.], 10.)?],
    )?);
    e.doc.solve()?;
    Ok(e)
}
fn trial(
    e: &Editor,
    key: &'static str,
    refs: Vec<Anchor>,
    value: f64,
    mode: usize,
) -> Result<Document> {
    let mut d = Edit::new(key, e.doc.revision);
    d.geo.params.mode = mode;
    d.input = value.to_string();
    for (i, a) in refs.into_iter().enumerate() {
        d.select_anchor(i, a);
    }
    d.update_construction(e);
    d.trial
        .map(|b| *b)
        .ok_or_else(|| format!("{key} · {}", d.error).into())
}
fn vertex(p: Q) -> Anchor {
    Anchor::new(json!({"body":"B1","vertex":p}), p, [0.; 3])
}
fn edge(p: Q, x: Q) -> Anchor {
    Anchor::new(json!({"body":"B1","edge":p}), p, x)
}
fn plane(p: Q, x: Q) -> Anchor {
    Anchor::new(json!({"body":"B1","face":p}), p, x)
}
#[test]
fn construction_all_commands_and_native_references() -> Result<()> {
    let e = model()?;
    let a = || vertex([0.; 3]);
    let b = || vertex([20., 0., 0.]);
    let c = || vertex([0., 20., 0.]);
    let x = || edge([10., 0., 0.], XYZ[0]);
    let y = || edge([0., 10., 0.], XYZ[1]);
    let z = || edge([0., 0., 10.], XYZ[2]);
    let top = || plane([10., 10., 20.], XYZ[2]);
    let left = || plane([0., 10., 10.], [-1., 0., 0.]);
    let front = || plane([10., 0., 10.], [0., -1., 0.]);
    let bottom = || plane([10., 10., 0.], [0., 0., -1.]);
    let shaft = || {
        Anchor::new(
            json!({"body":"B2","face":[50.,10.,15.]}),
            [50., 10., 15.],
            XYZ[1],
        )
    };
    let circle = || {
        Anchor::new(
            json!({"body":"B2","edge":[50.,10.,30.]}),
            [50., 10., 30.],
            XYZ[0],
        )
    };
    let cases = [
        ("plane.at_angle", vec![x()], 45., 0),
        ("plane.offset", vec![top()], -2., 0),
        ("plane.offset", vec![top(), a()], 0., 1),
        ("plane.perpendicular", vec![top()], 4., 0),
        ("plane.tangent", vec![shaft()], 30., 0),
        ("plane.midplane", vec![top(), bottom()], 0., 0),
        ("plane.two_edges", vec![x(), y()], 0., 0),
        ("plane.three_points", vec![a(), b(), c()], 0., 0),
        ("plane.along_path", vec![x()], 0.5, 0),
        ("axis.through_cylinder", vec![shaft()], 0., 0),
        (
            "axis.normal_to_face",
            vec![top(), vertex([20., 20., 20.])],
            0.,
            0,
        ),
        ("axis.two_planes", vec![top(), left()], 0., 0),
        ("axis.two_points", vec![a(), c()], 0., 0),
        ("axis.edge", vec![x()], 0., 0),
        ("point.vertex", vec![b()], 0., 0),
        ("point.two_edges", vec![x(), y()], 0., 0),
        ("point.three_planes", vec![top(), left(), front()], 0., 0),
        ("point.center", vec![circle()], 0., 0),
        ("point.edge_plane", vec![z(), top()], 0., 0),
        ("point.along_path", vec![x()], 5., 1),
        ("point.along_path", vec![x(), b()], 0., 2),
        ("point.along_path", vec![x()], -5., 1),
        ("plane.along_path", vec![x()], 1.2, 0),
        ("plane.along_path", vec![picks::base(&e, Line, 0)], 15., 1),
        (
            "axis.normal_to_face",
            vec![picks::base(&e, Plane, 0), b()],
            0.,
            0,
        ),
        (
            "axis.two_planes",
            vec![picks::base(&e, Plane, 0), picks::base(&e, Plane, 2)],
            0.,
            0,
        ),
        ("plane.offset", vec![picks::base(&e, Plane, 0)], 10., 0),
        ("plane.at_angle", vec![picks::base(&e, Line, 0)], 30., 0),
    ];
    let mut errors = vec![];
    for (key, refs, value, mode) in cases {
        match trial(&e, key, refs, value, mode) {
            Ok(mut doc) => {
                doc.solve()?;
                let (_, f, _, _) = doc.construction_geometry(0, 1.).unwrap();
                if key == "plane.offset" && value == -2. {
                    assert!((f[3][2] - 18.).abs() < 1e-6);
                }
                if key == "point.along_path" && mode == 1 && value > 0. {
                    assert!((f[3][0] - 5.).abs() < 1e-6 || (f[3][0] - 15.).abs() < 1e-6);
                }
                let saved = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
                assert_eq!(saved.views.active_datums(), 1);
            }
            Err(err) => errors.push(err.to_string()),
        }
    }
    assert!(errors.is_empty(), "{errors:#?}");
    Ok(())
}
#[test]
fn construction_ucs_and_editing() -> Result<()> {
    let mut e = model()?;
    e.solid_action("ucs");
    let mut edit = e.sk_ui.solid.direct.take().expect("UCS panel");
    edit.select_anchor(0, vertex([0., 0., 20.]));
    edit.select_anchor(1, edge([0., 10., 0.], XYZ[1]));
    edit.select_anchor(2, edge([0., 10., 0.], XYZ[1]));
    edit.update_construction(&e);
    assert!(edit.trial.is_none());
    edit.select_anchor(2, edge([0., 0., 10.], XYZ[2]));
    edit.update_construction(&e);
    let doc = edit.trial.unwrap();
    let loaded = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    assert_eq!(loaded.local_frame().0, [0., 0., 20.]);
    assert_eq!(loaded.local_frame().1, [XYZ[2], XYZ[0], XYZ[1]]);
    e.doc = trial(&e, "plane.offset", vec![picks::base(&e, Plane, 0)], 10., 0)?;
    assert!(e.edit_construction(0));
    let mut edit = e.sk_ui.solid.direct.take().unwrap();
    edit.input = "-".into();
    edit.update_construction(&e);
    assert!(edit.trial.is_none());
    edit.set(-6.);
    edit.update_construction(&e);
    let doc = edit.trial.unwrap();
    assert_eq!(doc.views.active_datums(), 1);
    assert!((doc.last_plane_patch().unwrap()[3][2] + 6.).abs() < 1e-6);
    Ok(())
}

#[test]
fn construction_lengths_and_sketch_axis() -> Result<()> {
    let e = model()?;
    let sketch_line = || {
        Anchor::new(
            json!({"origin":[0.,5.,8.],"dir":[1.,0.,0.]}),
            [0., 5., 8.],
            XYZ[0],
        )
    };
    let plane = trial(&e, "plane.at_angle", vec![sketch_line()], 35., 0)?;
    let [_, _, normal, center] = plane.last_plane_patch().unwrap();
    assert!(dot(normal, sub(center, [15., 5., 8.])).abs() < 1e-8);
    let doc = trial(&e, "axis.edge", vec![sketch_line()], 0., 0)?;
    assert_eq!(doc.datum_axes().next().unwrap().2, XYZ[0]);
    trial(
        &e,
        "point.edge_plane",
        vec![sketch_line(), picks::base(&e, Plane, 2)],
        0.,
        0,
    )?;
    let shape = Anchor::new(
        json!({"samples":[[0.,0.,0.],[8.,0.,0.],[8.,2.,0.]]}),
        [0.; 3],
        XYZ[0],
    );
    let point = trial(&e, "point.along_path", vec![shape], 0.5, 0)?;
    let q = point.construction_geometry(0, 1.).unwrap().1[3];
    assert!(len(sub(q, [5., 0., 0.])) < 0.001);
    let arc = Anchor::new(
        json!({"body":"B2","edge":[50.,10.,30.]}),
        [50., 10., 30.],
        XYZ[0],
    );
    let path = e.doc.construction_path(arc.value.clone(), false)?;
    let distance: f64 = path.windows(2).map(|p| len(sub(p[0], p[1]))).sum();
    assert!(
        (distance - 20. * std::f64::consts::PI).abs() < 0.001,
        "{distance}"
    );
    Ok(())
}
