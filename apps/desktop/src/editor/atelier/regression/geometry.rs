use super::*;
fn texts(d: &Draft) -> Vec<String> {
    let s = d.studio.as_ref().unwrap().session.as_ref().unwrap();
    s.model
        .state()
        .sketch(s.active_sketch.unwrap())
        .unwrap()
        .sketch
        .constraints
        .iter()
        .filter_map(display::dim_text)
        .collect()
}
#[test]
fn measured_dimension_and_tolerance_are_drawn() {
    let mut d = sketch();
    add(
        &mut d,
        "circle.center",
        json!({"center":[10,10],"radius":5}),
    );
    add(
        &mut d,
        "dimension",
        json!({"entities":["c1"],"type":"diameter","driven":true}),
    );
    assert_eq!(texts(&d), ["(Ø10 мм)"]);
    let a = d.studio.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    let ctx = Context::default();
    let frame = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            let p = ui.painter().clone();
            assert_eq!(a.dimensions(ui, &p, b, 4., pos2(350., 200.)).len(), 1)
        });
    });
    assert!(
        frame
            .shapes
            .iter()
            .any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text().contains("Ø10")))
    );
    d.spec.book = Some(
        b.revise_action(0, Some(json!({"center":[10,10],"radius":6})), 0)
            .unwrap(),
    );
    d.sync_studio();
    assert_eq!(texts(&d), ["(Ø12 мм)"]);
    let mut d = sketch();
    add(
        &mut d,
        "parameters.add",
        json!({"name":"Bore","expression":"12 mm"}),
    );
    add(&mut d, "circle.center", json!({"center":[3,4],"radius":6}));
    add(
        &mut d,
        "dimension",
        json!({"entities":["c1"],"type":"diameter","value":"Bore"}),
    );
    let id = d.studio.as_ref().unwrap().scene.dimension_ids[0].clone();
    add(
        &mut d,
        "dimension_tolerance",
        json!({"dimension":id,"tolerance":{"plus":0.2,"minus":0.1}}),
    );
    assert_eq!(texts(&d), ["Ø12 +0,2 / −0,1 мм"]);
}
#[test]
fn projection_insert_remove_split_and_merge() {
    let edge = |y| vec![[0., y], [10., y]];
    let mut op = Studio2::project_op(&edge(0.), false);
    let mut l = Link {
        sketch_curve: None,
        model_edge: false,
        source_id: 1,
        source: 0,
        level: None,
        edge: 1,
        count: 2,
        op: 0,
        frozen: false,
    };
    let mut m = references::Matches::default();
    assert!(
        m.rebind(&mut l, &mut op, &[edge(5.), edge(6.), edge(0.)])
            .unwrap()
    );
    assert_eq!((l.edge, l.count), (2, 3));
    let mut m = references::Matches::default();
    assert!(m.rebind(&mut l, &mut op, &[edge(0.)]).unwrap());
    assert_eq!((l.edge, l.count), (0, 1));
    let split = vec![vec![[0., 0.], [8., 0.]], vec![[8., 0.], [10., 0.]]];
    assert!(references::match_edge(&op, &split, 1).is_err());
    let mut m = references::Matches::default();
    l.count = 2;
    let paths = [edge(0.), edge(30.)];
    assert!(!m.rebind(&mut l, &mut op, &paths).unwrap());
    let mut near = Studio2::project_op(&edge(1.), false);
    l.edge = 1;
    assert!(m.rebind(&mut l, &mut near, &paths).is_err());
    assert_eq!(l.edge, 1);
    assert_eq!(near, Studio2::project_op(&edge(1.), false));
}
#[test]
fn projection_order_duplicates_and_plane_sign() {
    let p = vec![[1., 2.], [21., 2.]];
    let op = Studio2::project_op(&p, false);
    let paths = vec![vec![[1., 9.], [21., 9.]], vec![[21., 2.], [1., 2.]]];
    let (i, rebound) = references::match_edge(&op, &paths, 2).unwrap();
    assert_eq!(i, 1);
    assert_eq!(rebound, op);
    assert!(references::match_edge(&op, &[p.clone(), p], 2).is_err());
    let mut d = sketch();
    add(
        &mut d,
        "rectangle.two_point",
        json!({"p0":[1,2],"p1":[21,32]}),
    );
    for (plane, bounds) in [
        [[1., 21.], [2., 32.], [5., 12.]],
        [[1., 21.], [-12., -5.], [2., 32.]],
        [[5., 12.], [1., 21.], [2., 32.]],
    ]
    .into_iter()
    .enumerate()
    {
        let s = Profile {
            book: d.spec.book.clone(),
            plane,
            offset: 5.,
            depth: 7.,
            ..Default::default()
        };
        let part = s.make().unwrap();
        for i in 0..3 {
            assert!(
                dist(part.bounds(i), bounds[i]) < 1e-5,
                "{plane} {i} {:?}",
                part.bounds(i)
            )
        }
    }
}
#[test]
fn asymmetric_arc_and_hole_extrude_in_both_directions() {
    let mut d = sketch();
    add(
        &mut d,
        "line",
        json!({"points":[[21,22],[1,22],[1,2],[21,2]]}),
    );
    add(
        &mut d,
        "arc.three_point",
        json!({"start":[21,2],"through":[31,12],"end":[21,22]}),
    );
    add(&mut d, "circle.center", json!({"center":[8,7],"radius":2}));
    for plane in 0..3 {
        for depth in [-7., 7.] {
            let p = Profile {
                book: d.spec.book.clone(),
                plane,
                offset: 5.,
                depth,
                ..Default::default()
            }
            .make()
            .unwrap();
            let cap = 5. + depth;
            let xyz = |x: f64, y: f64, d: f64| match plane {
                0 => [x, y, d],
                1 => [x, -d, y],
                _ => [d, x, y],
            };
            assert!((p.volume - 7. * (400. + 46. * std::f64::consts::PI)).abs() < 0.001);
            for h in [5., cap] {
                for q in [xyz(1., 2., h), xyz(21., 22., h)] {
                    assert!(
                        p.mesh.positions.iter().any(|v| (v.x - q[0]).abs()
                            + (v.y - q[1]).abs()
                            + (v.z - q[2]).abs()
                            < 1e-5),
                        "{plane} {depth} {q:?}"
                    );
                }
                let center = xyz(8., 7., h);
                let mut count = 0;
                for v in &p.mesh.positions {
                    if ([v.x, v.y, v.z][[2, 1, 0][plane]] - center[[2, 1, 0][plane]]).abs() < 1e-6
                        && ((v.x - center[0]).powi(2)
                            + (v.y - center[1]).powi(2)
                            + (v.z - center[2]).powi(2)
                            - 4.)
                            .abs()
                            < 1e-5
                    {
                        count += 1;
                    }
                }
                assert!(count >= 3, "{plane} {depth} {center:?}");
            }
        }
    }
}
#[test]
fn preview_waits_for_distinct_points_without_accepting_degenerate_geometry() {
    for tool in [
        "circle.center",
        "circle.two_point",
        "line",
        "rectangle.two_point",
    ] {
        let mut d = sketch();
        let b = d.spec.book.as_mut().unwrap();
        let a = d.studio.as_mut().unwrap();
        a.choose(tool);
        let center = [3., 4.];
        a.point(b, center);
        assert!(
            a.trial_geometry(center, None, None, false)
                .unwrap()
                .is_empty()
        );
        assert_eq!(a.xy, [center]);
        assert!(
            !a.trial_geometry([8., 10.], None, None, false)
                .unwrap()
                .is_empty()
        );
        assert!(b.ops.is_empty());
        a.point(b, center);
        assert!(b.ops.is_empty());
        assert!(!a.report.is_empty());
    }
}

#[test]
fn rounded_preview_and_incomplete_arc() {
    let mut d = sketch();
    let b = d.spec.book.as_mut().unwrap();
    let a = d.studio.as_mut().unwrap();
    a.choose("rectangle.rounded");
    a.amount = "3".into();
    a.point(b, [1., 1.]);
    let paths = a.trial_geometry([41., 21.], None, None, false).unwrap();
    assert_eq!(paths.iter().filter(|l| l.len() > 2).count(), 4);
    assert!(b.ops.is_empty());
    a.point(b, [41., 21.]);
    assert_eq!(
        paths,
        a.scene
            .lines
            .iter()
            .map(|l| l.path.clone())
            .collect::<Vec<_>>()
    );
    a.choose("arc.three_point");
    a.point(b, [0., 3.]);
    a.point(b, [4., 8.]);
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    e.draft = Some(d);
    e.finish_sketch();
    let d = e.draft.as_mut().unwrap();
    assert!(d.unfinished());
    let a = d.studio.as_mut().unwrap();
    a.step_back();
    assert_eq!(a.palette.refs.len(), 1);
    assert_eq!(a.z_values.len(), 1);
    a.choose("@select");
    e.finish_sketch();
    assert_eq!(e.doc.sketches.len(), 1)
}
#[test]
fn world_coordinates_and_depth_candidates() {
    let mut d = sketch();
    let b = d.spec.book.as_mut().unwrap();
    let a = d.studio.as_mut().unwrap();
    let xyz = [3., 4., 10.];
    let p = placement::project(xyz);
    for plane in 0..3 {
        let q = placement::intersect(p, plane, xyz[[2, 1, 0][plane]]);
        assert!(xyz.into_iter().zip(q).all(|(a, b)| (a - b).abs() < 1e-8));
    }
    a.choose("point3d");
    a.point_xyz(b, xyz);
    a.point_xyz(b, [p[0], p[1], 0.]);
    assert_eq!(a.scene.xyz.len(), 2, "{}", a.report);
    a.magnet = true;
    let first = a.spatial_target(p, 0.1, false).unwrap();
    a.cycle += 1;
    assert_ne!(a.spatial_target(p, 0.1, false).unwrap().1, first.1);
    assert!(a.spatial_target(p, 0.1, true).is_none());
    let mut s = b.replay().unwrap();
    assert_eq!(a.scene.xyz, Scene::read(&mut s).unwrap().xyz)
}
#[test]
fn alt_and_filtered_snap() {
    let ctx = Context::default();
    let mut d = sketch();
    d.studio.as_mut().unwrap().choose("line");
    let mods = Modifiers {
        alt: true,
        ..Default::default()
    };
    let step = |d: &mut Draft, events: Vec<Event>| {
        let mut o = Pos2::ZERO;
        let _ = ctx.run(
            RawInput {
                modifiers: mods,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(780., 570.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    o = ui.available_rect_before_wrap().center();
                    d.canvas(ui);
                    d.sync_studio();
                });
            },
        );
        o
    };
    let center = step(&mut d, vec![]);
    for pos in [center + vec2(-140., -60.), center + vec2(100., -60.)] {
        for pressed in [true, false] {
            step(
                &mut d,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: mods,
                    },
                ],
            );
        }
    }
    let a = d.studio.as_mut().unwrap();
    assert_eq!(a.scene.lines.len(), 1);
    assert!(a.scene.rules.is_empty());
    a.choose("line");
    let p = a.scene.lines[0].path[0];
    for z in [0.25, 1., 5.] {
        a.magnet = true;
        a.palette.filters = [true, false, false, false, false, false];
        assert!(a.snap_target(p, z).is_some());
        a.palette.filters[0] = false;
        assert!(a.snap_target(p, z).is_none());
        a.magnet = false;
        a.palette.filters = [true; 6];
        assert!(a.snap_target(p, z).is_none());
    }
}
#[test]
fn gap_and_divided_profile() {
    let mut d = sketch();
    add(
        &mut d,
        "line",
        json!({"points":[[2,2],[8,2],[8,7],[2,7],[2,2.01]],"connect":false}),
    );
    assert!(!d.closed);
    assert!(d.studio.unwrap().scene.open_ends.len() >= 2);
    let mut d = sketch();
    add(&mut d, "circle.center", json!({"center":[2,2],"radius":10}));
    add(&mut d, "line", json!({"points":[[-12,2],[16,2]]}));
    let a = d.studio.as_ref().unwrap();
    assert_eq!(a.scene.areas.len(), 2);
    let b = d.spec.book.as_mut().unwrap();
    b.select_region(&a.scene, 0);
    assert_eq!(b.selected(&a.scene), Some(0));
    b.select_region(&a.scene, 1);
    assert_eq!(b.selected(&a.scene), Some(1));
    assert!((d.spec.make().unwrap().volume - 600. * std::f64::consts::PI).abs() < 0.01);
}
#[test]
fn probe_keeps_document_and_incremental_sessions_match_replay() {
    let mut d = sketch();
    add(&mut d, "line", json!({"points":[[12,1],[32,5]]}));
    let a = d.studio.as_ref().unwrap();
    let id = &a
        .scene
        .points
        .iter()
        .find(|(_, pt, _)| *pt == [12., 1.])
        .unwrap()
        .0;
    let moves = a.probe_point(id).unwrap();
    assert_eq!(moves.len(), 4);
    for i in 1..=35 {
        add(&mut d, "line", json!({"points":[[5*i,10],[5*i+2,20]]}));
    }
    let mut s = d.spec.book.as_ref().unwrap().replay().unwrap();
    let orig = Scene::read(&mut s).unwrap();
    for _ in 0..8 {
        rewind(&mut d, false)
    }
    for _ in 0..8 {
        rewind(&mut d, true)
    }
    assert_eq!(d.studio.as_ref().unwrap().scene.points, orig.points);
}
#[test]
fn limit_refuses_extra_command() {
    let mut d = sketch();
    let a = d.studio.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    let many = vec![("line".into(), json!({"points":[[1,2],[5,4]]})); 2001];
    assert!(a.run(b, many).is_err());
    assert!(b.ops.is_empty());
    assert!(a.scene.lines.is_empty());
}
#[test]
#[ignore = "Отдельный замер в release"]
fn drag_scaling() {
    for series in ["separate", "connected", "mixed"] {
        let connected = series == "connected";
        for size in [10, 100, 400, 1000, 2000] {
            let mut b = Book::default();
            let mixed = series == "mixed";
            let end = if mixed { size - 5 } else { size };
            for i in 0..end {
                let params = if connected {
                    json!({"points":[[4*i+1,2+2*(i%2)],[4*i+5,4-2*(i%2)]],"connect":true})
                } else {
                    json!({"points":[[4*i+1,2],[4*i+3,4]],"connect":false})
                };
                b.ops.push(("line".into(), params))
            }
            if mixed {
                let mut doc = Document::default();
                doc.parts.push(Rc::new(
                    Profile {
                        model_id: 1,
                        tool: Tool::Rect,
                        points: vec![[2., 50.], [45., 75.]],
                        ..Default::default()
                    }
                    .make()
                    .unwrap(),
                ));
                let mut editor = Studio2::new(Tool::Poly);
                editor.project(&doc, 0, None).unwrap();
                assert_eq!(editor.projections.len(), 4);
                for (edge, path) in editor.projections.iter().enumerate() {
                    b.links.push(Link {
                        sketch_curve: None,
                        model_edge: false,
                        source_id: 1,
                        source: 0,
                        edge,
                        count: 4,
                        op: b.ops.len(),
                        level: None,
                        frozen: false,
                    });
                    b.ops.push(Studio2::project_op(path, true));
                }
                let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n100\n11\n6\n21\n112\n0\nENDSEC\n0\nEOF\n";
                b.ops.push(("insert_dxf".into(), json!({"text":dxf})));
            }
            let start = std::time::Instant::now();
            let mut s = b.replay().unwrap();
            let replay = start.elapsed().as_millis();
            let mut times = vec![];
            let mut drags = vec![];
            let mut snaps = vec![];
            let mut solves = vec![];
            let mut frames = vec![];
            let ctx = Context::default();
            let mut a = Studio2::new(Tool::Poly);
            a.scene = Scene::read(&mut s).unwrap();
            a.session = Some(Box::new(s.scratch()));
            a.choose("line");
            for i in 0..21 {
                let start = std::time::Instant::now();
                let mut p = forms::Preview::new(&s, [1., 2.]);
                times.push(start.elapsed().as_micros());
                let start = std::time::Instant::now();
                p.update("l1", [1. + i as f64 / 100., 3.]);
                drags.push(start.elapsed().as_micros());
                assert!(!p.failed());
                let start = std::time::Instant::now();
                std::hint::black_box(a.snap_target([1.2, 2.2], 4.));
                snaps.push(start.elapsed().as_micros());
                let mut sk = s.doc.sketch(s.active_sketch.unwrap()).unwrap().clone();
                let start = std::time::Instant::now();
                std::hint::black_box(sketch::solve(&mut sk));
                solves.push(start.elapsed().as_micros());
                let start = std::time::Instant::now();
                let frame = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 850.))),
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default().show(ctx, |ui| {
                            let (res, paint) =
                                ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
                            a.canvas(
                                ui,
                                &paint,
                                &res,
                                &mut b,
                                pos2(15., 520.),
                                (280. / size as f32).min(4.),
                                1.,
                                false,
                            );
                        });
                    },
                );
                std::hint::black_box(ctx.tessellate(frame.shapes, frame.pixels_per_point));
                frames.push(start.elapsed().as_micros());
            }
            assert_eq!(Scene::read(&mut s).unwrap().lines.len(), size);
            // Undo and redo across the batch boundary must preserve IDs and
            // solved positions, including shared ends on the last segment.
            let mut prefix = Book::default();
            prefix.ops.append_range(&b.ops, 0..size - 1);
            prefix.links = b.links.clone();
            a.cache = Some(b.clone());
            a.refresh(&prefix).unwrap();
            assert_eq!(a.scene.lines.len(), size - 1);
            a.refresh(&b).unwrap();
            let id = s.active_sketch.unwrap();
            assert_eq!(
                a.session.as_ref().unwrap().doc.sketch(id).unwrap(),
                s.doc.sketch(id).unwrap()
            );
            let mut incremental = prefix.replay().unwrap();
            b.play_from(&mut incremental, size - 1, size).unwrap();
            assert_eq!(
                incremental.doc.sketch(id).unwrap(),
                s.doc.sketch(id).unwrap()
            );
            let first = times[0] + drags[0];
            times.sort();
            drags.sort();
            snaps.sort();
            solves.sort();
            frames.sort();
            println!(
                "series={series} N={size} first_us={first} replay_ms={replay} scratch_us={}/{} drag_us={}/{} snap_us={}/{} solve_us={}/{} canvas_us={}/{}",
                times[10],
                times[19],
                drags[10],
                drags[19],
                snaps[10],
                snaps[19],
                solves[10],
                solves[19],
                frames[10],
                frames[19]
            );
        }
    }
}

#[test]
fn topology_unique_extended_projected_edge_preserves_direction(){
    let op=Studio2::project_op(&[[0.,0.],[10.,0.]],false);
    let paths=vec![vec![[1.,5.],[4.,5.]],vec![[23.,0.],[0.,0.]]];
    let (i,next)=references::match_edge(&op,&paths,1).unwrap();
    assert_eq!(i,1);
    assert_eq!(next,Studio2::project_op(&[[0.,0.],[23.,0.]],false));
}
