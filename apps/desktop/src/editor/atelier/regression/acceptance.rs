use super::*;

#[test]
fn driven_quarter_arc_length_uses_a_readable_caption() {
    let mut d = sketch();
    add(&mut d, "arc.center_point", json!({"center":[0,0],"start":[18,0],"end":[0,18]}));
    add(&mut d, "dimension", json!({"entities":["a1"],"type":"arc_length","driven":true}));
    let session = d.studio.as_ref().unwrap().session.as_ref().unwrap();
    let state = session.model.state();
    let sk = &state.sketch(session.active_sketch.unwrap()).unwrap().sketch;
    let label = display::dim_text(sk.constraints.last().unwrap()).unwrap();
    assert_eq!(label, "(Дуга 28,274334 мм)");
}
#[test]
fn quarter_arc_caption_clears_the_tool_and_grid_header() {
    let mut d = sketch();
    add(&mut d, "draw.dimensioned", json!({
        "command":"sketch.arc.center_point",
        "params":{"center":[-65,25],"start":[-47,25],"end":[-65,43]},
        "dimensions":{"radius":18,"sweep":"90 deg"},"locate":false
    }));
    add(&mut d, "dimension", json!({"entities":["a1"],"type":"arc_length","driven":true}));
    let a = d.studio.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    a.choose("@more");
    for scale in [1., 1.5, 2.] {
        let ctx = Context::default();
        let mut input = RawInput::default();
        input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(scale);
        let out = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let (res, paint) = ui.allocate_painter(vec2(598., 434.), Sense::click());
                a.canvas(ui, &paint, &res, b, res.rect.center(), 4., 5., false);
            });
        });
        let rect = |name: &str| {
            out.shapes.iter().find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().contains(name) =>
                    Some(t.galley.rect.translate(t.pos.to_vec2())),
                _ => None,
            }).unwrap()
        };
        assert!(!rect("Сетка").intersects(rect("Дуга 28")));
    }
}

#[test]
fn current_files_pin_numeric_regions_before_first_change() {
    for version in [7, 8, 9] {
        let mut f:File=serde_json::from_value(json!({"format":format!("solidarcad.sketch/{version}"),"profiles":[{"tool":"Poly","points":[],"plane":0,"offset":0,"depth":10,"book":{"region":0,"ops":[["circle.center",{"center":[5,5],"radius":4}],["circle.center",{"center":[20,20],"radius":9}]]}}]})).unwrap();
        f.prepare().unwrap();
        let b = f.profiles[0].book.as_mut().unwrap();
        assert_eq!(b.choices.len(), 1);
        let id = b.choices[0].outer[0].clone();
        b.ops.push(("delete".into(), json!({"entities":[id]})));
        assert!(f.profiles[0].make().is_err());
    }
}
#[test]
fn annulus_island_hole_change_and_confirmation() {
    let mut d = sketch();
    d.spec.depth = 10.;
    for r in [20, 5, 2] {
        add(&mut d, "circle.center", json!({"center":[0,0],"radius":r}));
    }
    let a = d.studio.as_ref().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    let i = b.selected(&a.scene).unwrap();
    let [x, y] = b.choices[0].witness.unwrap();
    assert!(a.scene.profiles[i].contains(cad_values::Vec2::new(x, y)));
    *b = b
        .revise_action(1, Some(json!({"center":[0,0],"radius":6})), 0)
        .unwrap();
    d.sync_studio();
    assert!((d.spec.make().unwrap().volume - 3640. * std::f64::consts::PI).abs() < 0.001);
    add(&mut d, "delete", json!({"entities":["c2"]}));
    assert!(d.spec.make().is_err());
    assert!(
        d.spec
            .book
            .as_ref()
            .unwrap()
            .selection_warning(&d.studio.as_ref().unwrap().scene.profiles)
            .is_some()
    );
}

fn dof(d: &Draft) -> usize {
    d.studio
        .as_ref()
        .unwrap()
        .scene
        .solution
        .as_ref()
        .unwrap()
        .shown_dof()
}
#[test]
fn locked_tee_freedoms_conflict_and_undo() {
    let mut d = sketch();
    let v: V = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketch-locked.sldrcad"
    )))
    .unwrap();
    let ops: Vec<Op> = serde_json::from_value(v["sketches"][0]["book"]["ops"].clone()).unwrap();
    for (i, (k, p)) in ops.iter().enumerate() {
        add(&mut d, k, p.clone());
        if let Some(expected) = match i {
            2 => Some(4),
            3 => Some(3),
            4 => Some(2),
            6 => Some(0),
            _ => None,
        } {
            assert_eq!(dof(&d), expected)
        }
    }
    let a = d.studio.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    let original = b.clone();
    for (id, x) in [("top.start", -50.), ("top.end", 50.)] {
        assert!(
            a.scene
                .points
                .iter()
                .any(|q| q.0 == id && dist(q.1, [x, 60.]) < 1e-5)
        );
    }
    a.choose("@select");
    a.one(
        b,
        "drag",
        json!({"entity":"top.start","from":[-50.,60.],"to":[10,20]}),
    );
    assert!(*b == original);
    a.one(
        b,
        "dimension",
        json!({"type":"length","entities":["top"],"value":120,"text_at":[42,73]}),
    );
    assert!(*b == original);
    assert!(a.conflicts.contains(&"top".to_owned()));
    assert!(!a.feedback.affected.is_empty());
    let retry = a.feedback.retry.clone().unwrap();
    assert_eq!(retry["text_at"], json!([42, 73]));
    a.one(b, "dimension", retry);
    assert_eq!(b.ops.len(), original.ops.len() + 1, "{}", a.report);
    assert!(a.scene.dimension_roles.values().any(|v| *v));
}
#[test]
fn reference_name_position_role_undo_and_reopen() {
    let mut d = sketch();
    add(&mut d, "circle.center", json!({"center":[4,8],"radius":5}));
    let free = dof(&d);
    add(
        &mut d,
        "dimension",
        json!({"type":"diameter","entities":["c1"],"driven":true}),
    );
    assert_eq!(dof(&d), free);
    let id = d.studio.as_ref().unwrap().scene.dimension_ids[0].clone();
    add(
        &mut d,
        "toggle_driven",
        json!({"constraint":id,"driven":true,"name":"Measure"}),
    );
    add(
        &mut d,
        "dimension_text",
        json!({"dimension":id,"at":[30,25]}),
    );
    add(
        &mut d,
        "toggle_driven",
        json!({"constraint":id,"driven":false}),
    );
    assert_eq!(dof(&d), free - 1);
    rewind(&mut d, false);
    assert_eq!(dof(&d), free);
    let b: Book =
        serde_json::from_slice(&serde_json::to_vec(d.spec.book.as_ref().unwrap()).unwrap())
            .unwrap();
    let mut s = b.replay().unwrap();
    let scene = Scene::read(&mut s).unwrap();
    assert_eq!(scene.dimensions_by_param["Measure"], id);
    assert!(scene.dimension_roles[&id]);
    let sk = s.doc.sketch(s.active_sketch.unwrap()).unwrap();
    let c = &sk.constraints[0];
    let frame = sketch::dim_frame_at(sk, &c.kind, c.text).unwrap();
    let layout = sketch::dim_layout(&frame, c.text, 0.25, cad_values::Vec2::new(5., 2.));
    assert!(dist([layout.text.x, layout.text.y], [30., 25.]) < 1e-6);
    rewind(&mut d, true);
    add(&mut d, "delete", json!({"entities":[id]}));
    assert_eq!(d.studio.unwrap().scene.lines.len(), 1);
}
#[test]
fn constrained_diameter_undo_redo_and_saved_geometry() {
    let mut d = sketch();
    add(&mut d, "circle.center", json!({"center":[0,0],"radius":6}));
    add(
        &mut d,
        "dimension",
        json!({"entities":["c1"],"type":"diameter","value":12}),
    );
    let name = d
        .studio
        .as_ref()
        .unwrap()
        .scene
        .dimensions_by_param
        .keys()
        .next()
        .unwrap()
        .clone();
    let check = |d: &Draft, r: f64| {
        assert_eq!(dof(d), 0);
        assert!(
            (d.studio.as_ref().unwrap().scene.areas[0] - std::f64::consts::PI * r * r).abs() < 1e-5
        )
    };
    check(&d, 6.);
    add(
        &mut d,
        "parameters.change",
        json!({"name":name,"expression":"16 mm"}),
    );
    check(&d, 8.);
    rewind(&mut d, false);
    check(&d, 6.);
    rewind(&mut d, true);
    check(&d, 8.);
}

#[test]
fn live_source_namespaces_freeze_resume_and_cycle() {
    let mut origin = sketch();
    origin.spec.model_id = 4;
    add(
        &mut origin,
        "parameters.add",
        json!({"name":"W","expression":"12 mm","unit":"mm"}),
    );
    add(
        &mut origin,
        "circle.center",
        json!({"center":[0,0],"radius":"W/2"}),
    );
    let mut dependent = sketch();
    dependent.spec.model_id = 8;
    add(
        &mut dependent,
        "parameters.add",
        json!({"name":"W","expression":"3 mm","unit":"mm"}),
    );
    add(
        &mut dependent,
        "circle.center",
        json!({"center":[10,10],"radius":"W"}),
    );
    let initial = dependent.spec.book.as_ref().unwrap();
    assert!(initial.from_source(&origin.spec, true, "").is_err());
    dependent.spec.book = Some(initial.from_source(&origin.spec, true, "Src_").unwrap());
    let mut doc = Document::default();
    doc.sketches = vec![dependent.spec, origin.spec];
    doc.solve().unwrap();
    assert!(doc.used_by_body(4));
    let check = |doc: &Document, v: f64| {
        let b = doc.sketches[0].book.as_ref().unwrap();
        let s = b.replay().unwrap();
        let mm = solidcraft_engine::doc::expr::Kind::Length;
        assert_eq!(s.doc.eval("Src_W", mm).unwrap(), v);
        assert_eq!(s.doc.eval("W", mm).unwrap(), 3.);
    };
    check(&doc, 12.);
    doc.sketches[1].book.as_mut().unwrap().ops[0].1["expression"] = json!("16 mm");
    doc.solve().unwrap();
    check(&doc, 16.);
    doc.sketches[0]
        .book
        .as_mut()
        .unwrap()
        .source
        .as_mut()
        .unwrap()
        .frozen = true;
    doc.sketches[1].book.as_mut().unwrap().ops[0].1["expression"] = json!("20 mm");
    doc.solve().unwrap();
    check(&doc, 16.);
    doc.sketches[0]
        .book
        .as_mut()
        .unwrap()
        .source
        .as_mut()
        .unwrap()
        .frozen = false;
    doc.solve().unwrap();
    check(&doc, 20.);
    doc.sketches[1].book.as_mut().unwrap().source = Some(sources::Source {
        id: 8,
        frozen: false,
        prefix: "".into(),
    });
    let before = doc.sketches.clone();
    let msg = doc.solve().unwrap_err().to_string();
    assert!(msg.contains("#4") && msg.contains("#8"));
    assert!(doc.sketches == before);
}

#[test]
fn modification_preview_matches_committed_curves_and_undo() {
    for (k, v) in [
        ("mirror", json!({"entities":["l1"],"line":"l2"})),
        (
            "offset",
            json!({"curves":["l1"],"distance":2,"chain":false}),
        ),
        (
            "pattern.rectangular",
            json!({"entities":["l1"],"count":3,"spacing":10}),
        ),
        ("trim", json!({"curve":"l1","at":[8,5]})),
    ] {
        let mut d = sketch();
        add(&mut d, "line", json!({"points":[[-10,5],[10,5]]}));
        add(&mut d, "line", json!({"points":[[2,-8],[2,8]]}));
        let before = d.spec.book.clone();
        let delta = d
            .studio
            .as_ref()
            .unwrap()
            .trial_change(&(k.to_owned(), v.clone()))
            .unwrap_or_else(|e| panic!("{k}: {e}"));
        assert!(before == d.spec.book);
        assert!(!delta.added.is_empty() || !delta.removed.is_empty(), "{k}");
        add(&mut d, k, v);
        let scene = &d.studio.as_ref().unwrap().scene;
        for l in delta.added {
            assert!(
                scene.lines.iter().any(|r| r.id == l.id && r.path == l.path),
                "{k}"
            );
        }
        for id in delta.lost {
            assert!(!scene.rules.iter().any(|r| r.0 == id));
        }
        rewind(&mut d, false);
        assert!(before == d.spec.book);
    }
}
#[test]
fn crossing_guides_do_not_subdivide_and_side_toggle_roundtrips() {
    for role in ["construction", "centerline", "infinite"] {
        let mut d = sketch();
        add(
            &mut d,
            "rectangle.two_point",
            json!({"p0":[0,0],"p1":[100,60]}),
        );
        let side = d.studio.as_ref().unwrap().scene.lines[0].id.clone();
        add(&mut d, "line", json!({"points":[[-10,15],[110,15]]}));
        let line = d
            .studio
            .as_ref()
            .unwrap()
            .scene
            .lines
            .last()
            .unwrap()
            .id
            .clone();
        add(&mut d, role, json!({"curves":[line],"value":true}));
        let a = d.studio.as_ref().unwrap();
        assert_eq!(a.scene.profiles.len(), 1, "{role}");
        d.spec.book.as_mut().unwrap().choices.clear();
        d.spec.book.as_mut().unwrap().region = 0;
        d.spec.depth = 1.;
        d.sync_studio();
        d.track(false);
        assert!((d.spec.make().unwrap().volume - 6000.).abs() < 1e-4);
        add(
            &mut d,
            "construction",
            json!({"curves":[side],"value":true}),
        );
        assert!(d.studio.as_ref().unwrap().scene.profiles.is_empty());
        rewind(&mut d, false);
        assert_eq!(d.studio.as_ref().unwrap().scene.profiles.len(), 1);
        rewind(&mut d, true);
        assert!(d.studio.as_ref().unwrap().scene.profiles.is_empty());
    }
}
#[test]
fn filters_and_screen_radius_are_independent_of_zoom() {
    let mut d = sketch();
    add(&mut d, "line", json!({"points":[[100,100],[500,100]]}));
    add(&mut d, "line", json!({"points":[[200,30],[200,260]]}));
    add(
        &mut d,
        "circle.center",
        json!({"center":[700,700],"radius":100}),
    );
    let a = d.studio.as_mut().unwrap();
    a.choose("line");
    a.magnet = true;
    for z in [0.25, 1., 5.] {
        for (f, p, id) in [
            (0, [100., 100.], "l1"),
            (0, [700., 700.], "c1"),
            (1, [0., 0.], "origin"),
            (2, [300., 100.], "mid:"),
            (3, [200., 100.], "x:"),
            (4, [400., 100.], "on:"),
        ] {
            a.palette.filters = [false; 6];
            let q = [p[0], p[1] + 3. / z];
            assert!(a.snap_target(q, z as f32).is_none());
            a.palette.filters[f] = true;
            let target = a
                .snap_target(q, z as f32)
                .unwrap_or_else(|| panic!("{z} {id}"));
            assert!(
                dist(p, target.0) < 1e-5 && target.1.as_ref().unwrap().starts_with(id),
                "{z} {id} {:?}",
                target.1
            );
        }
        a.palette.filters = [false; 6];
        a.palette.filters[5] = true;
        a.xy = vec![[50., 50.]];
        assert_eq!(
            a.snap_target([400., 50. + 3. / z], z as f32).unwrap().2,
            "Горизонталь"
        );
        a.xy.clear();
    }
    a.magnet = false;
    a.palette.filters = [true; 6];
    assert!(a.snap_target([0., 0.], 1.).is_none());
    a.xy = vec![[0., 0.], [1., 2.]];
    a.palette.refs = vec![Some("origin".into()), None];
    let mut v = json!({"points":a.xy});
    a.separate = true;
    a.use_refs("line", &mut v);
    assert_eq!(v["points"], json!(a.xy));
    assert_eq!(v["connect"], false);
}

#[test]
fn xyz_move_undo_redo_and_reopen() {
    let mut d = sketch();
    let a = d.studio.as_mut().unwrap();
    a.choose("point3d");
    a.point_xyz(d.spec.book.as_mut().unwrap(), [2., 4., 8.]);
    d.sync_studio();
    d.track(false);
    let before = d.studio.as_ref().unwrap().scene.xyz.clone();
    let id = before.keys().next().unwrap().clone();
    let v = d.studio.as_ref().unwrap().xyz_args(&id, [13., -5., 9.]);
    add(&mut d, "move3d", v);
    let after = d.studio.as_ref().unwrap().scene.xyz.clone();
    assert_eq!(after[&id], [13., -5., 9.]);
    rewind(&mut d, false);
    assert_eq!(d.studio.as_ref().unwrap().scene.xyz, before);
    rewind(&mut d, true);
    assert_eq!(d.studio.as_ref().unwrap().scene.xyz, after);
    let b: Book = serde_json::from_slice(&serde_json::to_vec(&d.spec.book).unwrap()).unwrap();
    assert_eq!(Scene::read(&mut b.replay().unwrap()).unwrap().xyz, after)
}

#[test]
fn single_edge_then_all_adds_only_missing_links_and_preserves_redo() {
    let mut d = sketch();
    let mut doc = Document::default();
    for model_id in 1..=2 {
        doc.parts.push(Rc::new(
            Profile {
                model_id,
                tool: Tool::Rect,
                points: vec![[2., 3.], [45., 25.]],
                ..Default::default()
            }
            .make()
            .unwrap(),
        ));
    }
    let a = d.studio.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    a.choose("@project");
    a.associative = true;
    a.project(&doc, 0, None).unwrap();
    a.insert_projection(b, vec![2]);
    d.sync_studio();
    d.track(false);
    let b = d.spec.book.as_mut().unwrap();
    let a = d.studio.as_mut().unwrap();
    let first = b.clone();
    a.insert_projection(b, vec![2]);
    assert!(a.report.contains("уже спроецированы"));
    assert!(*b == first);
    a.insert_projection(b, vec![0, 1, 2, 3, 3]);
    assert_eq!(
        b.links.iter().map(|l| l.edge).collect::<Vec<_>>(),
        [2, 0, 1, 3]
    );
    assert_eq!(a.scene.lines.len(), 4);
    d.sync_studio();
    d.track(false);
    rewind(&mut d, false);
    assert!(d.spec.book.as_ref().unwrap() == &first);
    let a = d.studio.as_mut().unwrap();
    a.project(&doc, 0, None).unwrap();
    a.insert_projection(d.spec.book.as_mut().unwrap(), vec![2]);
    rewind(&mut d, true);
    let a = d.studio.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    assert_eq!(b.links.len(), 4);
    a.reset_projection_preview();
    assert!(a.report.is_empty() && a.projected_from.is_none());
    a.source = 1;
    a.project(&doc, 0, None).unwrap();
    a.insert_projection(b, vec![2]);
    assert_eq!(b.links.len(), 5);
    assert_eq!(b.links[4].source_id, 2);
}

#[test]
fn projection_group_replace_detach_delete_and_undo() {
    use references::LinkAction::*;
    let mut d = sketch();
    let mut doc = Document::default();
    for model_id in 1..=2 {
        doc.parts.push(Rc::new(
            Profile {
                model_id,
                tool: Tool::Rect,
                points: vec![[2., 3.], [45., 25.]],
                ..Default::default()
            }
            .make()
            .unwrap(),
        ));
    }
    let a = d.studio.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    a.source = 0;
    a.project(&doc, 0, None).unwrap();
    a.insert_projection(b, (0..4).collect());
    assert_eq!(a.scene.lines.iter().filter(|l| l.projected).count(), 4);
    a.change_projection(b, None, Freeze).unwrap();
    assert!(b.links.iter().all(|l| l.frozen));
    a.change_projection(b, None, Resume).unwrap();
    assert!(b.links.iter().all(|l| !l.frozen));
    a.source = 1;
    a.project(&doc, 0, None).unwrap();
    a.projections.reverse();
    let p = a.projections[0].clone();
    a.projections.push(p);
    let unchanged = b.clone();
    assert!(a.change_projection(b, None, Replace).is_err());
    assert!(*b == unchanged);
    a.projections.pop();
    a.change_projection(b, None, Replace).unwrap();
    assert_eq!(b.links.len(), 4);
    assert!(b.links.iter().all(|l| l.source == 1 && l.source_id == 2));
    a.change_projection(b, Some(0), Detach).unwrap();
    assert_eq!(a.scene.lines.len(), 4);
    assert_eq!(b.links.len(), 3);
    assert_eq!(a.scene.lines.iter().filter(|l| l.projected).count(), 3);
    let linked_id = a
        .scene
        .lines
        .iter()
        .find(|l| l.projected)
        .unwrap()
        .id
        .clone();
    let mut partial = b.clone();
    let mut viewer = Studio2::new(Tool::Poly);
    viewer
        .run(
            &mut partial,
            vec![("delete".into(), json!({"entities":[linked_id]}))],
        )
        .unwrap();
    assert_eq!(viewer.scene.lines.iter().filter(|l| l.projected).count(), 2);
    partial.actions.clear();
    viewer.refresh(&partial).unwrap();
    assert_eq!(viewer.scene.lines.iter().filter(|l| l.projected).count(), 2);
    let before = b.clone();
    d.track(false);
    d.studio
        .as_mut()
        .unwrap()
        .change_projection(d.spec.book.as_mut().unwrap(), None, Remove)
        .unwrap();
    d.track(false);
    assert_eq!(d.studio.as_ref().unwrap().scene.lines.len(), 1);
    assert!(d.spec.book.as_ref().unwrap().links.is_empty());
    assert!(!d.studio.as_ref().unwrap().scene.lines[0].projected);
    rewind(&mut d, false);
    assert!(d.spec.book.as_ref() == Some(&before));
    assert_eq!(d.studio.as_ref().unwrap().scene.lines.len(), 4);
}
#[test]
fn base_pocket_fillet_resize_rebuild_and_lost_edge() {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    let mut f: File = serde_json::from_slice(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketch-history.sldrcad"
    )))
    .unwrap();
    f.profiles[0].features.truncate(1);
    f.profiles[0].details.clear();
    e.doc = File::restore(f).unwrap();
    let part = &e.doc.parts[0];
    let mut p = part.spec.clone();
    assert!((p.stage_at(0, 0).unwrap().volume - 25600.).abs() < 1e-4);
    assert!((part.volume - 25528.).abs() < 1e-4);
    let key = (0..part.mesh.edges.len())
        .filter_map(|i| detail::EdgeKey::from(&part.mesh, i).ok())
        .find(|key| {
            key.ends.iter().all(|[x, y, z]| {
                (17.99..24.01).contains(x) && (10.99..17.01).contains(y) && (*z - 8.).abs() < 1e-5
            })
        })
        .unwrap();
    p.details.push(detail::Detail {
        id: 0,
        disabled: false,
        after: 1,
        expressions: Default::default(),
        kind: Kind::Finish {
            options: Default::default(),
            round: true,
            size: 0.5,
            edges: vec![key],
        },
    });
    e.replace_part(0, p).unwrap();
    let v = e.doc.parts[0].volume;
    assert!((v - 25528.).abs() > 0.01);
    let mut vars = e.doc.variables.clone();
    vars[0].expression = "100 mm".into();
    e.change(e.doc.reparameterize(vars).unwrap());
    assert!((e.doc.parts[0].volume - v - 14400.).abs() < 1e-3);
    let steps = e.undo.len();
    let err = e.suppress_feature(0, 0).unwrap_err().to_string();
    assert!(err.contains("операции 1") && err.contains("ребр"), "{err}");
    assert_eq!(e.undo.len(), steps);
    assert!(e.doc.parts[0].spec.suppressed.is_empty());
    e.travel(false);
    assert!((e.doc.parts[0].volume - v).abs() < 1e-4);
    e.travel(true);
    let f = File {
        parameter_workbook: false,
            views:Default::default(),
        selected: Some(0),
        format: "solidarcad.sketch/10".into(),
        variables: e.doc.variables.clone(),
        profiles: vec![e.doc.parts[0].spec.clone()],
        sketches: e.doc.sketches.clone(),
        hidden: vec![],
        drawing: Default::default(),
        versions: vec![],
    };
    let read =
        File::restore(serde_json::from_slice(&serde_json::to_vec(&f).unwrap()).unwrap()).unwrap();
    assert!((read.parts[0].volume - v - 14400.).abs() < 1e-3);
}

#[test]
fn native_clipboard_events_only_edit_internal_sketch_geometry() {
    let ctx = Context::default();
    let mut d = sketch();
    add(&mut d, "line", json!({"points":[[12,1],[32,1]]}));
    let send = |d: &mut Draft, event: Event| {
        let _ = ctx.run(
            RawInput {
                events: vec![event],
                ..Default::default()
            },
            |ctx| d.sketch_keys(ctx),
        );
        d.sync_studio();
        d.studio.as_ref().unwrap().scene.lines.len()
    };
    d.studio.as_mut().unwrap().picks = vec!["l1".into()];
    assert_eq!(send(&mut d, Event::Copy), 1);
    assert_eq!(send(&mut d, Event::Paste("external text".into())), 2);
    d.studio.as_mut().unwrap().picks = vec!["l2".into()];
    assert_eq!(send(&mut d, Event::Cut), 1);
    assert_eq!(send(&mut d, Event::Paste(String::new())), 2);
    let release = |command| Event::Key {
        key: Key::V,
        physical_key: Some(Key::V),
        pressed: false,
        repeat: false,
        modifiers: Modifiers {
            ctrl: command,
            command,
            ..Default::default()
        },
    };
    // A native Paste delivered before key-up must not paste twice.
    assert_eq!(send(&mut d, release(true)), 2);
    assert_eq!(send(&mut d, release(false)), 2);
    // An empty OS clipboard only produces the key-up.
    assert_eq!(send(&mut d, release(true)), 3);
    let b = d.spec.book.as_ref().unwrap();
    assert!(!serde_json::to_string(b).unwrap().contains("external text"));
}

#[test]
fn save_uses_key_down_and_ignores_alt_and_release() {
    let ctx = Context::default();
    for (pressed, command, alt, accepted) in [
        (true, true, false, true),
        (true, false, false, false),
        (true, true, true, false),
        (false, true, false, false),
    ] {
        let _ = ctx.run(
            RawInput {
                events: vec![Event::Key {
                    key: Key::S,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers {
                        ctrl: command,
                        command,
                        alt,
                        ..Default::default()
                    },
                }],
                ..Default::default()
            },
            |ctx| assert_eq!(command_key(ctx, Key::S).is_some(), accepted),
        );
    }
}

#[test]
fn shortcuts_apply_to_active_history_and_respect_text_focus() {
    let ctx = Context::default();
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    e.navigate(WorkspaceMode::Model);
    let send = |e: &mut Editor, key: Key, shift: bool| {
        let modifiers = Modifiers {
            command: true,
            ctrl: true,
            shift,
            ..Default::default()
        };
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 850.))),
                // The user released Ctrl before the next rendered frame.
                modifiers: Modifiers::default(),
                events: [true, false]
                    .into_iter()
                    .map(|pressed| Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    })
                    .collect(),
                ..Default::default()
            },
            |ctx| e.workbench(ctx),
        );
    };
    let mut d = sketch();
    add(&mut d, "line", json!({"points":[[2,3],[10,11]]}));
    let mut next = e.doc.clone();
    next.sketches.push(d.spec.clone());
    e.change(next);
    send(&mut e, Key::Z, false);
    assert!(e.doc.sketches.is_empty());
    send(&mut e, Key::Y, false);
    assert_eq!(e.doc.sketches.len(), 1);
    send(&mut e, Key::Z, false);
    send(&mut e, Key::Z, true);
    assert_eq!(e.doc.sketches.len(), 1);
    e.draft = Some(d);
    let count = |e: &Editor| {
        e.draft
            .as_ref()
            .unwrap()
            .spec
            .book
            .as_ref()
            .unwrap()
            .ops
            .len()
    };
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            ui.text_edit_singleline(&mut String::new()).request_focus();
        });
    });
    assert!(ctx.wants_keyboard_input());
    send(&mut e, Key::Z, false);
    assert_eq!(count(&e), 1);
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id)
        }
    });
    send(&mut e, Key::Z, false);
    assert_eq!(count(&e), 0);
    send(&mut e, Key::Z, true);
    assert_eq!(count(&e), 1);
    send(&mut e, Key::Z, false);
    send(&mut e, Key::Y, false);
    assert_eq!(count(&e), 1);
    assert_eq!(e.doc.sketches.len(), 1);
}
#[test]
fn dimension_preview_dpi_style_and_conversion() {
    let mut d = sketch();
    add(&mut d, "circle.center", json!({"center":[3,4],"radius":6}));
    let a = d.studio.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    a.choose("dimension");
    a.kind = "diameter".into();
    a.amount = "12".into();
    a.picks = vec!["c1".into()];
    let ctx = Context::default();
    for dpi in [1., 1.5] {
        ctx.set_pixels_per_point(dpi);
        let frame = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                a.dimension_preview(ui.painter(), [20., 11.], 3., pos2(350., 200.));
            });
        });
        assert!(
            frame
                .shapes
                .iter()
                .any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text().contains("Ø12")))
        );
    }
    assert_eq!(b.ops.len(), 1);
    a.apply(b);
    let id = a.scene.dimension_ids[0].clone();
    a.run(
        b,
        vec![("toggle_diameter".into(), json!({"constraint":id}))],
    )
    .unwrap();
    let state = a.session.as_ref().unwrap();
    let binding = state.model.state();
    let s = &binding.sketch(state.active_sketch.unwrap()).unwrap().sketch;
    assert!(
        s.constraints
            .iter()
            .any(|c| display::dim_text(c).as_deref() == Some("R6 мм"))
    );
    assert!((a.scene.profiles[0].area - 36. * std::f64::consts::PI).abs() < 0.001);
}
#[test]
fn second_intersection_failure_proposes_explicit_partial_link() {
    let mut d = sketch();
    add(
        &mut d,
        "line",
        json!({"points":[[10,10],[30,10]],"ids":["bar"]}),
    );
    add(
        &mut d,
        "line",
        json!({"points":[[20,5],[20,-10]],"ids":["stem"]}),
    );
    let b = d.spec.book.as_mut().unwrap();
    let before = b.clone();
    let a = d.studio.as_mut().unwrap();
    a.choose("@select");
    a.release_point(b, "stem.start", [20., 10.], Some("x:bar+lost:20,10"));
    assert!(*b == before);
    assert_eq!(a.feedback.partial.len(), 1, "{}", a.report);
    let (name, choice) = a.feedback.partial.remove(0);
    assert_eq!(name, "bar");
    a.run(b, choice).unwrap();
    assert!(a.scene.rules.iter().any(|r| r.1 == "PointOnCurve"));
    d.track(false);
    rewind(&mut d, false);
    assert!(d.spec.book.as_ref() == Some(&before));
}

#[test]
fn explicit_support_change_preserves_local_or_world_and_undo() {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    let mut f: File = serde_json::from_slice(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketch-history.sldrcad"
    )))
    .unwrap();
    f.profiles[0].features.truncate(1);
    f.profiles[0].details.clear();
    e.doc = File::restore(f).unwrap();
    let part = &e.doc.parts[0];
    let original = part.spec.features[0].clone();
    let face = |n: f64| {
        part.local()
            .tri_face
            .iter()
            .filter_map(|&id| Support::pick(part.local(), id).ok())
            .find(|s| s.frame[2][2] * n > 0.99999)
            .unwrap()
    };
    let top = face(1.);
    let bottom = face(-1.);
    e.face = Some(top);
    e.change_support(0, 0, true).unwrap();
    assert_eq!(e.doc.parts[0].spec.features[0].frame, original.frame);
    e.face = Some(bottom);
    let prev = e.undo.len();
    assert!(e.change_support(0, 0, true).is_err());
    assert_eq!(e.undo.len(), prev);
    e.change_support(0, 0, false).unwrap();
    let op = &e.doc.parts[0].spec.features[0];
    assert!(op.frame[2][2] < -0.999);
    assert_eq!(op.points, original.points);
    assert!((e.doc.parts[0].volume - 25528.).abs() < 1e-4);
    e.travel(false);
    assert_eq!(e.doc.parts[0].spec.features[0].frame, original.frame);
    e.travel(true);
    assert!(e.doc.parts[0].spec.features[0].frame[2][2] < -0.999);
}

#[test]
fn gap_of_one_hundredth_is_visible_beside_closed_profile() {
    let mut d = sketch();
    add(
        &mut d,
        "circle.center",
        json!({"center":[100,100],"radius":10}),
    );
    add(
        &mut d,
        "line",
        json!({"points":[[2,2],[12,2],[12,12],[2,12],[2,2.01]]}),
    );
    let a = d.studio.as_ref().unwrap();
    assert_eq!(a.scene.profiles.len(), 1);
    assert_eq!(a.scene.open_ends.len(), 2);
    assert!((dist(a.scene.open_ends[0], a.scene.open_ends[1]) - 0.01).abs() < 1e-6);
}
#[test]
fn intersection_tracks_two_sources_and_one_undo_for_both() {
    let mut d = sketch();
    for (id, pts) in [
        ("horizontal", [[10, 10], [40, 10]]),
        ("vertical", [[20, -10], [20, 20]]),
        ("stem", [[18, 8], [4, -9]]),
    ] {
        add(
            &mut d,
            "line",
            json!({"points":pts,"ids":[id],"infer":false}),
        );
    }
    let b = d.spec.book.as_mut().unwrap();
    let before = b.clone();
    let a = d.studio.as_mut().unwrap();
    a.choose("@select");
    a.release_point(
        b,
        "stem.start",
        [20., 10.],
        Some("x:horizontal+vertical:20,10"),
    );
    assert_eq!(
        a.scene
            .rules
            .iter()
            .filter(|r| r.1 == "PointOnCurve")
            .count(),
        2,
        "{}",
        a.report
    );
    d.track(false);
    rewind(&mut d, false);
    assert!(d.spec.book.as_ref() == Some(&before));
    rewind(&mut d, true);
    for (id, from, to) in [
        ("horizontal", [14, 10], [14, 14]),
        ("vertical", [20, 2], [24, 2]),
    ] {
        add(&mut d, "drag", json!({"entity":id,"from":from,"to":to}));
        let scene = &d.studio.as_ref().unwrap().scene;
        let p = scene.points.iter().find(|q| q.0 == "stem.start").unwrap().1;
        for bar in ["horizontal", "vertical"] {
            let l = scene.lines.iter().find(|l| l.id == bar).unwrap();
            assert!(nearest(&l.path, p) < 1e-5, "{bar} {:?} {p:?}", l.path);
        }
    }
    let b: Book = serde_json::from_slice(&serde_json::to_vec(&d.spec.book).unwrap()).unwrap();
    let scene = Scene::read(&mut b.replay().unwrap()).unwrap();
    assert_eq!(scene.points, d.studio.unwrap().scene.points);
}

#[test]
fn legacy_upgrade_preserves_asymmetry_plane_and_dof() {
    for (tool, points, expected) in [
        (
            Tool::Poly,
            vec![[2., 2.], [20., 4.], [12., 11.], [1., 8.]],
            8,
        ),
        (Tool::Rect, vec![[0., 0.], [17., 10.]], 4),
        (Tool::Circle, vec![[0., 0.], [2., 4.]], 3),
    ] {
        let p = Profile {
            tool,
            points,
            plane: 1,
            depth: -3.,
            offset: 11.,
            ..Default::default()
        };
        let mut d = Draft::new(p.clone(), None);
        d.upgrade().unwrap();
        assert_eq!(dof(&d), expected);
        assert_eq!(d.spec.plane, p.plane);
        assert_eq!(d.spec.offset, p.offset);
        assert_eq!(d.spec.depth, p.depth);
        assert!((d.spec.make().unwrap().volume - p.make().unwrap().volume).abs() < 0.0001);
    }
}
