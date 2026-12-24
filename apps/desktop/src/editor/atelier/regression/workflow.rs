use super::*;
fn editor() -> Editor {
    Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()))
}
fn parametric() -> Document {
    let mut doc = Document::default();
    doc.variables = vec![
        Variable::length(1, "W", "80 mm"),
        Variable::length(2, "W2", "W/2"),
    ];
    let mut d = sketch();
    d.spec.seed(&doc.variables);
    d.sync_studio();
    let a = d.studio.as_mut().unwrap();
    a.choose("rectangle.two_point");
    a.dims = ["W".into(), "W2".into(), "".into()];
    a.xy = vec![[1., 1.], [81., 41.]];
    let b = d.spec.book.as_mut().unwrap();
    a.apply(b);
    assert_eq!(a.scene.areas.len(), 1, "{}", a.report);
    b.depth_expr = "W/10".into();
    d.spec.model_id = 1;
    doc.parts.push(Rc::new(d.spec.make().unwrap()));
    let mut d = sketch();
    d.spec.model_id = 2;
    d.spec.seed(&doc.variables);
    add(
        &mut d,
        "circle.center",
        json!({"center":[2,2],"radius":"W/10"}),
    );
    doc.sketches.push(d.spec);
    doc
}
#[test]
fn document_parameters_rebuild_undo_and_versions() {
    let mut e = editor();
    e.doc = parametric();
    assert!((e.doc.parts[0].volume - 25600.).abs() < 1e-4);
    let mut next = e.doc.variables.clone();
    next[0] = Variable::length(1, "Width", "100 mm");
    e.change(e.doc.reparameterize(next).unwrap());
    assert_eq!(e.doc.variables[1].expression, "Width/2");
    assert!((e.doc.parts[0].volume - 50000.).abs() < 1e-4);
    assert!((e.doc.sketches[0].make().unwrap().volume - 1200. * std::f64::consts::PI).abs() < 1e-4);
    e.travel(false);
    assert_eq!(e.doc.parts[0].spec.depth, 8.);
    assert!(!e.project.dirty);
    for value in ["W2", "20 deg", "W2/0"] {
        let mut bad = e.doc.variables.clone();
        bad[0].expression = value.into();
        assert!(e.doc.reparameterize(bad).is_err(), "{value}");
        assert_eq!(e.redo.len(), 1);
    }
    e.travel(true);
    assert_eq!(e.doc.parts[0].spec.depth, 10.);
    let f = File {
        parameter_workbook: false,
            views:Default::default(),
        format: "solidarcad.sketch/8".into(),
        variables: e.doc.variables.clone(),
        profiles: vec![e.doc.parts[0].spec.clone()],
        sketches: e.doc.sketches.clone(),
        versions: vec![],
        selected: Some(0),
        drawing: Default::default(),
        hidden: vec![],
    };
    let d =
        File::restore(serde_json::from_slice(&serde_json::to_vec(&f).unwrap()).unwrap()).unwrap();
    assert_eq!(
        d.parts[0].spec.book.as_ref().unwrap().depth_expr,
        "Width/10"
    );
}
#[test]
fn clipboard_round_trip_with_parametric_dimension() {
    let mut doc = parametric();
    let mut d = sketch();
    d.spec.seed(&doc.variables);
    d.spec.model_id = 2;
    add(
        &mut d,
        "circle.center",
        json!({"center":[20,20],"radius":8}),
    );
    add(
        &mut d,
        "dimension",
        json!({"type":"diameter","entities":["c1"],"value":"W / 5"}),
    );
    add(&mut d, "copy", json!({"entities":["c1"]}));
    add(&mut d, "paste", json!({"translate":[40,0]}));
    doc.sketches = vec![d.spec];
    let mut p = doc.parts[0].spec.clone();
    p.book.as_mut().unwrap().depth_expr = "8 mm".into();
    for x in [-20., 20.] {
        p.features.push(Feature {
            outer_support: false,
            reserve: None,
            pull: None,
            id: 0,
            book: None,
            rules: vec![],
            witness: Some([10., -5.]),
            frame: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [41., 21., 8.]],
            cut: true,
            tool: Tool::Rect,
            points: vec![[x - 3., -10.], [x + 3., -4.]],
            depth: 2.,
        });
    }
    p.details.push(Detail {
        id: 0,
        after: 2,
        disabled: false,
        expressions: Default::default(),
        kind: Kind::Repeat {
            source: 0,
            layout: crate::editor::detail::Layout2::Grid {
                nx: 1,
                ny: 2,
                du: 10.,
                dv: 15.,
            },
        },
    });
    let f = File {
        parameter_workbook: false,
            views:Default::default(),
        format: "solidarcad.sketch/9".into(),
        variables: doc.variables.clone(),
        profiles: vec![p],
        sketches: doc.sketches.clone(),
        versions: vec![],
        selected: Some(0),
        drawing: Default::default(),
        hidden: vec![],
    };
    let bytes = serde_json::to_vec_pretty(&f).unwrap();
    let loaded = File::restore(serde_json::from_slice(&bytes).unwrap()).unwrap();
    assert!((loaded.parts[0].volume - 25384.).abs() < 1e-4);
    let sample = File::restore(
        serde_json::from_slice(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/sketch-history.sldrcad"
        )))
        .unwrap(),
    )
    .unwrap();
    assert!((sample.parts[0].volume - loaded.parts[0].volume).abs() < 1e-4);
    assert_eq!(sample.sketches[0].book.as_ref().unwrap().clips.len(), 1);
    let mut next = loaded.variables.clone();
    next[0] = Variable::length(1, "Width", "100 mm");
    let revised = loaded.reparameterize(next).unwrap();
    assert!((revised.parts[0].volume - 39784.).abs() < 1e-4);
    let mut s = revised.sketches[0].book.as_ref().unwrap().replay().unwrap();
    let scene = Scene::read(&mut s).unwrap();
    assert_eq!(scene.areas.len(), 2);
    assert!(
        scene
            .areas
            .iter()
            .all(|a| (a - 100. * std::f64::consts::PI).abs() < 0.001)
    );
}
#[test]
fn units_batch_and_shared_consumers() {
    let mut doc = parametric();
    let mut vars = doc.variables.clone();
    vars.push(Variable::length(3, "Bore", "12,5 mm"));
    vars.push(Variable::length(4, "Inch", "1 in"));
    let doc2 = doc.reparameterize(vars).unwrap();
    let s = doc2.sketches[0].book.as_ref().unwrap().replay().unwrap();
    assert_eq!(
        s.doc
            .eval("Bore", solidcraft_engine::doc::expr::Kind::Length)
            .unwrap(),
        12.5
    );
    assert_eq!(
        s.doc
            .eval("Inch", solidcraft_engine::doc::expr::Kind::Length)
            .unwrap(),
        25.4
    );
    for i in [3, 4] {
        let mut p = doc.sketches[0].clone();
        p.shared = Some(2);
        p.model_id = i;
        p.depth = i as f64;
        doc.parts.push(Rc::new(p.make().unwrap()));
    }
    doc.sketches[0].book.as_mut().unwrap().ops[0].1["radius"] = json!("W/20");
    doc.solve().unwrap();
    for p in &doc.parts[1..] {
        assert!((p.volume - p.spec.depth * 16. * std::f64::consts::PI).abs() < 1e-4)
    }
}
#[test]
fn detail_formulas_and_component_collision() {
    use crate::editor::detail::Layout2;
    let mut doc = parametric();
    let mut p = doc.parts[0].spec.clone();
    p.details.push(Detail {
        id: 0,
        disabled: false,
        after: 1,
        expressions: ["4".into(), "30 deg".into(), "W/2".into(), "10 mm".into()],
        kind: Kind::Repeat {
            source: 0,
            layout: Layout2::Polar {
                count: 3,
                center: [0.; 2],
                angle: 0.,
            },
        },
    });
    p.resolve_values().unwrap();
    let Kind::Repeat {
        layout: Layout2::Polar {
            count,
            center,
            angle,
        },
        ..
    } = p.details[0].kind
    else {
        panic!()
    };
    assert_eq!(count, 4);
    assert_eq!(center, [40., 10.]);
    assert!((angle - 30.).abs() < 1e-6);
    let mut clash = parametric();
    clash.variables[0].expression = "100 mm".into();
    assert!(doc.merge_component_parameters(&clash).is_err());
    assert_eq!(doc.variables[0].expression, "80 mm");
}
#[test]
fn suppress_and_restore_cut_keeps_stage_identity() {
    let mut e = editor();
    e.edit(None, Tool::Rect);
    let d = e.draft.as_mut().unwrap();
    d.spec.depth = 10.;
    d.add([-20., -20.]);
    d.add([20., 20.]);
    e.commit();
    let m = &e.doc.parts[0].mesh;
    e.face = m
        .tri_face
        .iter()
        .filter_map(|&id| Support::pick(m, id).ok())
        .find(|s| s.frame[2][2] > 0.999);
    e.start_face(true, Tool::Circle);
    let d = e.draft.as_mut().unwrap();
    d.spec.depth = 2.;
    d.studio_start();
    add(d, "circle.center", json!({"center":[0,0],"radius":5}));
    e.commit();
    let v = e.doc.parts[0].volume;
    let id = e.doc.parts[0].spec.features[0].id;
    assert!(id > 0);
    e.suppress_feature(0, 0).unwrap();
    assert!((e.doc.parts[0].volume - 16000.).abs() < 1e-6);
    e.suppress_feature(0, 0).unwrap();
    assert!((e.doc.parts[0].volume - v).abs() < 1e-6);
    assert_eq!(e.doc.parts[0].spec.features[0].id, id);
    e.travel(false);
    assert_eq!(e.doc.parts[0].spec.suppressed, [0]);
    e.travel(true);
    assert!(e.doc.parts[0].spec.suppressed.is_empty())
}
#[test]
fn reorder_body_stages_is_atomic_and_keeps_pattern_source() {
    use crate::editor::detail::Layout2;
    let mut e = editor();
    let mut p = Profile {
        tool: Tool::Rect,
        points: vec![[-40., -40.], [40., 40.]],
        depth: 10.,
        ..Default::default()
    };
    for x in [-20., 20.] {
        p.features.push(Feature {
            outer_support: false,
            reserve: None,
            pull: None,
            id: 0,
            book: None,
            rules: vec![],
            witness: None,
            frame: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 10.]],
            cut: true,
            tool: Tool::Rect,
            points: vec![[x, 0.], [x + 5., 5.]],
            depth: 2.,
        });
    }
    p.details.push(Detail {
        id: 0,
        after: 2,
        disabled: false,
        expressions: Default::default(),
        kind: Kind::Repeat {
            source: 0,
            layout: Layout2::Grid {
                nx: 1,
                ny: 2,
                du: 10.,
                dv: 15.,
            },
        },
    });
    e.doc.parts.push(Rc::new(p.make().unwrap()));
    let old = e.doc.parts[0].spec.clone();
    assert!((old.stage_at(0, 0).unwrap().volume - 64000.).abs() < 1e-4);
    assert!((old.stage_at(2, 0).unwrap().volume - 63900.).abs() < 1e-4);
    assert!(old.stage_at(1, 1).is_err());
    let id = old.features[0].id;
    let pattern = old.details[0].id;
    e.move_stage(0, id, 1).unwrap();
    let next = e.doc.parts[0].spec.clone();
    assert_eq!(next.features[1].id, id);
    assert!(matches!(
        next.details[0].kind,
        Kind::Repeat { source: 1, .. }
    ));
    assert!((e.doc.parts[0].volume - 63850.).abs() < 1e-4);
    let err = e.move_stage(0, pattern, -1).unwrap_err();
    assert!(err.to_string().contains("источником"));
    assert!(e.doc.parts[0].spec == next);
    e.travel(false);
    assert!(e.doc.parts[0].spec == old);
    e.travel(true);
    assert!(e.doc.parts[0].spec == next);
    e.suppress_feature(0, 0).unwrap();
    e.move_stage(0, id, -1).unwrap();
    assert_eq!(e.doc.parts[0].spec.suppressed, [1]);
    e.move_stage(0, pattern, -1).unwrap();
    assert_eq!(e.doc.parts[0].spec.details[0].after, 1);
}
#[test]
fn associative_pattern_and_release() {
    let mut d = sketch();
    add(
        &mut d,
        "line",
        json!({"points":[[12,1],[15,7]],"ids":["seed"]}),
    );
    add(
        &mut d,
        "pattern.rectangular",
        json!({"entities":["seed"],"count":3,"spacing":10}),
    );
    let name = d.studio.as_ref().unwrap().scene.patterns[0].0.clone();
    add(
        &mut d,
        "pattern.rectangular",
        json!({"pattern":name,"count":4,"spacing":15}),
    );
    assert_eq!(d.studio.as_ref().unwrap().scene.lines.len(), 4);
    add(&mut d, "pattern.detach", json!({"pattern":name}));
    let b = d.spec.book.as_ref().unwrap();
    let mut s = b.replay().unwrap();
    let scene = Scene::read(&mut s).unwrap();
    assert_eq!(scene.lines.len(), 4);
    assert!(scene.patterns.is_empty());
    rewind(&mut d, false);
    assert_eq!(d.studio.as_ref().unwrap().scene.patterns.len(), 1);
}
#[test]
fn legacy_no_change_and_duplicate_ids_rejected() {
    let mut e = editor();
    e.edit(None, Tool::Rect);
    let d = e.draft.as_mut().unwrap();
    d.spec.depth = 10.;
    d.add([-20., -20.]);
    d.add([20., 20.]);
    e.commit();
    let n = e.undo.len();
    e.edit(Some(0), Tool::Poly);
    e.draft.as_mut().unwrap().studio_start();
    e.finish_sketch();
    assert_eq!(n, e.undo.len());
    let mut b = Book::default();
    for y in [1, 2] {
        b.ops.push(("line".into(), json!({"points":[[1,y],[5,y]]})))
    }
    assert!(b.revise_action(0, None, 1).is_err());
}
#[test]
fn pick_and_marquee_order() {
    let mut d = sketch();
    for y in [2., 3.] {
        add(
            &mut d,
            "line",
            json!({"points":[[1,y],[6,y]],"connect":false}),
        );
    }
    let a = d.studio.as_mut().unwrap();
    let first = a.candidates([1., 2.8], 1.5);
    a.scene.points.reverse();
    a.scene.lines.reverse();
    assert_eq!(a.candidates([1., 2.8], 1.5), first);
    assert!(first.len() >= 4);
    a.marquee([2., 1.], [4., 4.], false, false);
    assert!(a.picks.is_empty());
    a.marquee([4., 1.], [2., 4.], false, false);
    assert_eq!(a.picks.len(), 2);
    a.marquee([4., 1.], [2., 2.5], false, true);
    assert_eq!(a.picks.len(), 1);
}
