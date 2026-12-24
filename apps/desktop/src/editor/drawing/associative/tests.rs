use super::*;

fn sketch(id: u64, tool: Tool, a: Pt, b: Pt) -> Result<Profile> {
    extrusion::raw_profile(Profile {
        model_id: id,
        tool,
        points: vec![a, b],
        ..Default::default()
    })
}

fn setup(name: &str) -> Result<Document> {
    let mut doc = File::load(&home::sample_path(&format!("{name}.sldrcad")))?;
    let seed_id = doc.parts.iter().find_map(|p| p.spec.array_seed()).unwrap();
    let row = doc.row_id(seed_id).unwrap();
    let id = doc.next_id();
    let outline = sketch(id, Tool::Rect, [0., 0.], [40., 20.])?;
    let cutter = sketch(id + 1, Tool::Circle, [10., 10.], [13., 10.])?;
    let mut solid = outline.clone();
    solid.model_id = seed_id;
    solid.shared = Some(id);
    solid.depth = 10.;
    solid.component = doc.parts[row].spec.component.clone();
    let mut pull = extrusion::Params::default();
    pull.source = Some(cutter.model_id);
    pull.set_configuration_length(15.)?;
    solid.features.push(Feature {
        outer_support: false,
        reserve: None,
        pull: Some(pull),
        id: 1,
        book: cutter.book.clone(),
        rules: vec![],
        frame: cutter.sketch_frame(),
        witness: None,
        cut: true,
        tool: Tool::Poly,
        points: vec![],
        depth: 15.,
    });
    doc.parts[row] = Rc::new(solid.make()?);
    doc.sketches.extend([outline, cutter]);
    doc.selected = Some(row);
    doc.drawing.all = false;
    doc.solve_edited_inputs()?;
    Ok(doc)
}

fn check_copies(d: &Document, width: f64, radius: f64) -> Result<()> {
    let expected = (width * 20. - std::f64::consts::PI * radius * radius) * 10.;
    let mut copies = 0;
    for p in &d.parts {
        if p.spec.shared.is_some() || p.spec.array_seed().is_some() {
            assert!(
                (p.volume - expected).abs() < 1e-4,
                "B{} · {} != {expected}",
                p.spec.model_id,
                p.volume
            );
            copies += 1;
        }
    }
    assert!(copies >= 2);
    Ok(())
}

#[test]
fn sketch_to_cut_to_all_pattern_kinds_and_history() -> Result<()> {
    for name in ["array-rect", "array-circular", "array-path", "array-arc"] {
        let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
        e.draft = None;
        e.doc = setup(name)?;
        check_copies(&e.doc, 40., 3.)?;
        let ids = e
            .doc
            .parts
            .iter()
            .map(|p| p.spec.model_id)
            .collect::<Vec<_>>();
        let mut draft = Draft::new(
            sketch(e.doc.sketches[0].model_id, Tool::Rect, [0., 0.], [46., 20.])?,
            None,
        );
        draft.saved = Some(0);
        e.draft = Some(draft);
        e.store_sketch();
        assert!(e.draft.is_none(), "{name} · {}", e.message);
        check_copies(&e.doc, 46., 3.)?;
        let mut draft = Draft::new(
            sketch(
                e.doc.sketches[1].model_id,
                Tool::Circle,
                [10., 10.],
                [15., 10.],
            )?,
            None,
        );
        draft.saved = Some(1);
        e.draft = Some(draft);
        e.store_sketch();
        assert!(e.draft.is_none(), "{name} · {}", e.message);
        check_copies(&e.doc, 46., 5.)?;
        e.travel(false);
        check_copies(&e.doc, 46., 3.)?;
        e.travel(true);
        check_copies(&e.doc, 46., 5.)?;
        e.rebuild_scene(None)?;
        let reopened = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        check_copies(&reopened, 46., 5.)?;
        assert_eq!(
            ids,
            reopened
                .parts
                .iter()
                .map(|p| p.spec.model_id)
                .collect::<Vec<_>>()
        );
    }
    Ok(())
}

#[test]
fn dimension_anchors_follow_sketch_after_reload_and_reject_a_missing_hole() -> Result<()> {
    let mut doc = setup("array-path")?;
    let seed = doc.selected.unwrap();
    let mut spec = doc.parts[seed].spec.clone();
    spec.component.pose = Default::default();
    doc.parts[seed] = Rc::new(spec.make()?);
    doc.solve_edited_inputs()?;
    for (metric, offset) in [
        (
            Metric::Linear {
                a: [0., 0.],
                b: [40., 0.],
                vertical: false,
            },
            [0., 12.],
        ),
        (
            Metric::Circle {
                center: [10., 10.],
                radius: 3.,
                radial: false,
            },
            [26., -14.],
        ),
    ] {
        let mut dim = Dimension {
            view: 1,
            metric,
            offset,
            links: [None; 2],
            lost: false,
        };
        dim.bind_model(&doc)?;
        assert!(dim.links[0].is_some(), "{}", dim.caption(1));
        doc.drawing.measurements.push(dim);
    }
    let mut d = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    d.sketches[0] = sketch(d.sketches[0].model_id, Tool::Rect, [0., 0.], [48., 20.])?;
    d.sketches[1] = sketch(d.sketches[1].model_id, Tool::Circle, [12., 10.], [16., 10.])?;
    d.solve_edited_inputs()?;
    check_copies(&d, 48., 4.)?;
    for (index, text) in [(0, "48"), (1, "Ø8")] {
        let dim = d.drawing.measurements[index];
        assert!(!dim.lost);
        assert_eq!(dim.offset, doc.drawing.measurements[index].offset);
        assert_eq!(dim.caption(1), text);
        let sheet = Sheet::build(&d, &d.drawing)?;
        assert!(
            sheet
                .labels
                .iter()
                .any(|label| label.tag == Tag::Manual(index) && label.text == text)
        );
    }
    let mut changed = d.parts[seed].spec.clone();
    changed.features.clear();
    d.parts[seed] = Rc::new(changed.make()?);
    d.solve_edited_inputs()?;
    assert!(d.drawing.measurements[1].lost);
    assert!(Sheet::build(&d, &d.drawing).is_err());
    Ok(())
}

#[test]
fn lost_source_keeps_last_valid_model_and_draft() -> Result<()> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.doc = setup("array-path")?;
    let previous = e.doc.bytes()?;
    let mut draft = Draft::new(
        sketch(e.doc.sketches[1].model_id, Tool::Rect, [3., 3.], [9., 9.])?,
        None,
    );
    draft.saved = Some(1);
    e.draft = Some(draft);
    e.store_sketch();
    assert!(e.draft.is_some());
    assert_eq!(e.doc.bytes()?, previous);
    assert!(e.message.contains("Тело"), "{}", e.message);
    Ok(())
}

#[test]
fn parameter_drives_sketch_depth_face_cuts_and_repeat() -> Result<()> {
    // The sample has W, W2 = W/2, two cuts on the top face and a repeat.
    let mut input: serde_json::Value =
        serde_json::from_slice(&std::fs::read(home::sample_path("sketch-history.sldrcad"))?)?;
    input["profiles"][0]["book"]["depth_expr"] = serde_json::json!("W / 10");
    let start = File::restore(serde_json::from_value(input)?)?;
    let mut vars = start.variables.clone();
    vars[0].expression = "100 mm".into();
    let grown = start.reparameterize(vars)?;
    let reloaded = File::restore(serde_json::from_slice(&grown.bytes()?)?)?;
    let shrunk = reloaded.reparameterize(start.variables.clone())?;
    for (d, depth, volume) in [
        (&start, 8., 25384.),
        (&grown, 10., 49784.),
        (&reloaded, 10., 49784.),
        (&shrunk, 8., 25384.),
    ] {
        let p = &d.parts[0];
        assert!((p.volume - volume).abs() < 1e-4, "{}", p.volume);
        for f in &p.spec.features {
            assert!((f.frame[3][2] - depth).abs() < 1e-6);
        }
    }
    Ok(())
}

#[test]
fn replaced_source_does_not_keep_stale_dependencies_from_cached_journals() -> Result<()> {
    let mut d = setup("array-rect")?;
    let row = d.selected.unwrap();
    let mut snapshot = serde_json::to_value(&d.parts[row].spec)?;
    let previous = serde_json::json!({"id": 999999, "frozen": false});
    snapshot["book"]["source"] = previous.clone();
    snapshot["features"][0]["book"]["source"] = previous;
    d.parts[row] = Rc::new(d.parts[row].with_local_geometry(serde_json::from_value(snapshot)?)?);
    d.sketches[0] = Profile {
        model_id: d.sketches[0].model_id,
        tool: Tool::Rect,
        points: vec![[0., 0.], [52., 20.]],
        ..Default::default()
    };
    d.solve_edited_inputs()?;
    check_copies(&d, 52., 3.)?;
    let reopened = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
    check_copies(&reopened, 52., 3.)
}

#[test]
fn coincident_views_do_not_switch_dimension_owners() -> Result<()> {
    let block = |id, depth| {
        Profile {
            model_id: id,
            tool: Tool::Rect,
            points: vec![[0., 0.], [40., 20.]],
            depth,
            ..Default::default()
        }
        .make()
        .map(Rc::new)
    };
    let mut doc = Document::default();
    doc.parts = vec![block(1, 2.)?, block(2, 8.)?];
    doc.selected = Some(1);
    doc.drawing.all = true;
    let mut dim = Dimension {
        view: 1,
        metric: Metric::Linear {
            a: [0., 0.],
            b: [40., 0.],
            vertical: false,
        },
        offset: [0., 12.],
        links: [None; 2],
        lost: false,
    };
    assert!(dim.bind_model(&doc).is_err());
    doc.drawing.all = false;
    dim.bind_model(&doc)?;
    doc.drawing.measurements.push(dim);
    doc.selected = Some(0);
    assert!(!dim.visible_on(&doc, &doc.drawing));
    doc.parts.swap(0, 1);
    assert!(dim.visible_on(&doc, &doc.drawing));
    let before = doc.clone();
    doc.parts.remove(0);
    doc.refresh_dimensions(Some(&before));
    assert!(doc.drawing.measurements[0].lost);
    assert!(doc.next_id() > 2);
    Ok(())
}

#[test]
fn legacy_linear_size_follows_the_original_body_and_keeps_free_point() -> Result<()> {
    let mut d = setup("array-rect")?;
    let row = d.selected.unwrap();
    let mut spec = d.parts[row].spec.clone();
    spec.component.pose = Default::default();
    d.parts[row] = Rc::new(spec.make()?);
    d.solve_edited_inputs()?;
    d.drawing.measurements.push(Dimension {
        view: 1,
        metric: Metric::Linear {
            a: [1., 2.],
            b: [40., 0.],
            vertical: false,
        },
        offset: [0., 15.],
        links: [None; 2],
        lost: false,
    });
    let mut d = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
    d.sketches[0] = sketch(d.sketches[0].model_id, Tool::Rect, [0., 0.], [43., 20.])?;
    d.solve_edited_inputs()?;
    let dim = d.drawing.measurements[0];
    assert!(dim.links[0].is_none() && dim.links[1].is_some());
    assert_eq!(dim.caption(1), "42");
    Ok(())
}

#[test]
fn shared_bore_attaches_to_the_front_flange_even_after_reordering() -> Result<()> {
    let mut doc = File::load(&home::sample_path("flange.sldrcad"))?;
    doc.drawing.all = true;
    let hub = doc.parts[2].spec.model_id;
    for _ in 0..2 {
        let link = Index::default().bind(&doc, 1, [0., 0.], Some(15.)).unwrap();
        assert_eq!(link.body, Some(hub));
        doc.parts.reverse();
    }
    Ok(())
}

fn section_part() -> Result<Document> {
    let mut d = setup("array-rect")?;
    let row = d.selected.unwrap();
    let mut spec = d.parts[row].spec.clone();
    spec.component.pose = Default::default();
    d.parts[row] = Rc::new(spec.make()?);
    d.solve_edited_inputs()?;
    d.drawing.dims = false;
    d.drawing.diameters = false;
    d.drawing.a4 = false;
    // Keep room for the section arrows and both shelves on A3.
    d.drawing.scale = SCALES.iter().position(|&(_,s)|s==2.5).unwrap();
    Ok(d)
}

fn section_edit(d: &mut Document) -> Result<()> {
    d.sketches[0] = sketch(d.sketches[0].model_id, Tool::Rect, [0., 0.], [48., 20.])?;
    d.sketches[1] = sketch(d.sketches[1].model_id, Tool::Circle, [12., 10.], [16., 10.])?;
    d.solve_edited_inputs()
}

#[test]
fn topology_main_sections_update_width_bore_and_leader_after_reload() -> Result<()> {
    for mode in [1, 2] {
        let mut d = section_part()?;
        d.drawing.cut = section::Cut {
            mode,
            view: 1,
            level: 5.,
            gap: 2.5,
        };
        let sheet = Sheet::build(&d, &d.drawing)?;
        assert!(
            sheet
                .snaps
                .iter()
                .any(|&(i, p)| i == 1 && dimensions::distance(p, [40., 0.]) < 0.001)
        );
        let mut c = d.drawing.clone();
        c.place_leader(&d, None, 1, [10., 10.])?;
        c.leaders[0].2 = [-67., -20.];
        for metric in [
            Metric::Linear {
                a: [0., 0.],
                b: [40., 0.],
                vertical: false,
            },
            Metric::Circle {
                center: [10., 10.],
                radius: 3.,
                radial: false,
            },
        ] {
            let mut dim = Dimension {
                view: 1,
                metric,
                offset: if matches!(metric, Metric::Linear { .. }) {
                    [0., 12.]
                } else {
                    [-68., 16.]
                },
                links: [None; 2],
                lost: false,
            };
            dim.bind_model(&d)?;
            assert!(dim.links[0].is_some(), "mode {mode}");
            c.measurements.push(dim);
        }
        d.drawing = c;
        let mut doc = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
        section_edit(&mut doc)?;
        assert!(dimensions::distance(doc.drawing.leaders[0].1, [12., 10.]) < EPS);
        assert_eq!(doc.drawing.leaders[0].2, [-67., -20.]);
        let updated = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
        let sheet = Sheet::build(&updated, &updated.drawing)?;
        for (i, text) in [(0, "48"), (1, "Ø8")] {
            assert!(
                sheet
                    .labels
                    .iter()
                    .any(|l| l.tag == Tag::Manual(i) && l.text == text),
                "{mode} / {text}"
            );
        }
        if let Some(dir) = std::env::var_os("KINETRA_TOPOLOGY_SAMPLE") {
            let dir = std::path::PathBuf::from(dir);
            for (name, doc) in [("before", &d), ("after", &updated)] {
                std::fs::write(
                    dir.join(format!("section-{mode}-{name}.sldrcad")),
                    doc.bytes()?,
                )?;
                std::fs::write(
                    dir.join(format!("section-{mode}-{name}.svg")),
                    Sheet::build(doc, &doc.drawing)?.svg(),
                )?;
            }
        }
    }
    Ok(())
}

#[test]
fn topology_placed_section_has_an_independent_paper_frame() -> Result<()> {
    let mut d = section_part()?;
    d.drawing.cuts.push(placed::PlacedCut {
        view: 1,
        a: [0., 5.],
        b: [40., 5.],
        at: [315., 145.],
        slice: true,
        gap: 2.5,
        scale: SCALES.iter().position(|&(_,s)|s==2.).unwrap(),
        ..Default::default()
    });
    let sheet = Sheet::build(&d, &d.drawing)?;
    let f = sheet.frame_for(sheet.frame.unwrap(), 3).unwrap();
    let probe = [40., 0.];
    assert!(dimensions::distance(f.model(3, f.point(3, probe)), probe) < EPS);
    assert!(
        sheet
            .snaps
            .iter()
            .any(|&(i, q)| i == 3 && dimensions::distance(probe, q) < EPS)
    );
    let mut dim = Dimension {
        view: 3,
        metric: Metric::Linear {
            a: [0., 0.],
            b: probe,
            vertical: false,
        },
        offset: [0., 10.],
        links: [None; 2],
        lost: false,
    };
    dim.bind_model(&d)?;
    assert!(dim.links.iter().all(Option::is_some));
    let mut c = d.drawing.clone();
    c.place_leader(&d, None, 3, probe)?;
    c.measurements.push(dim);
    d.drawing = c;
    section_edit(&mut d)?;
    let mut d = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
    assert_eq!(d.drawing.measurements[0].caption(1), "48");
    assert!(dimensions::distance(d.drawing.leaders[0].1, [48., 0.]) < EPS);
    d.drawing.cuts[0].at[0] -= 15.;
    let sheet = Sheet::build(&d, &d.drawing)?;
    assert!(
        sheet
            .labels
            .iter()
            .any(|l| l.tag == Tag::Manual(0) && l.text == "48")
    );
    let frame = sheet.frame_for(sheet.frame.unwrap(), 3).unwrap();
    assert!(dimensions::distance(frame.point(3, [24., 5.]), [300., 145.]) < EPS);
    d.drawing.remove_section(0);
    assert!(
        d.drawing.measurements.is_empty()
            && d.drawing.leaders.is_empty()
            && d.drawing.leader_anchors.is_empty()
    );
    Ok(())
}

#[test]
fn topology_new_hole_and_concentric_counterbore_do_not_steal_dimension() {
    let mut m = Landmarks::default();
    m.edge([0., 0.], [40., 10.], false);
    m.circles.push(([20., 5.], 3.));
    let link = m.bind(7, [20., 5.], Some(3.)).unwrap();
    m.circles.insert(0, ([20., 5.], 2.));
    m.circles.push(([4., 3.], 1.));
    assert_eq!(m.resolve(link), Some(([20., 5.], 3.)));
    m.circles.remove(1);
    assert!(m.resolve(link).is_none());
}

#[test]
fn topology_mark_and_leader_keep_feature_when_a_new_hole_occupies_the_old_center() -> Result<()> {
    let mut doc = section_part()?;
    doc.drawing.cut = section::Cut {
        mode: 2,
        view: 1,
        level: 5.,
        gap: 2.5,
    };
    let mut mark = marks::Mark::default();
    mark.point = [10., 10.];
    mark.nom = 6.;
    mark.attach(&doc, &mut Index::default());
    let mut c = doc.drawing.clone();
    c.place_leader(&doc, None, 1, mark.point)?;
    assert!(
        c.leader_anchors[0]
            .link
            .unwrap()
            .hint
            .unwrap()
            .feature
            .is_some()
    );
    c.marks.push(mark);
    doc.drawing = c;
    let before = doc.clone();
    let row = doc.selected.unwrap();
    let mut spec = doc.parts[row].spec.clone();
    let mut extra = spec.features[0].clone();
    extra.id = 99;
    extra.pull.as_mut().unwrap().source = None;
    spec.features[0].book = sketch(100, Tool::Circle, [26., 10.], [30., 10.])?.book;
    spec.features.push(extra);
    doc.parts[row] = Rc::new(spec.clone().make()?);
    doc.refresh_dimensions(Some(&before));
    assert!(dimensions::distance(doc.drawing.leaders[0].1, [26., 10.]) < 0.001);
    assert!((doc.drawing.marks[0].nom - 8.).abs() < 0.001);
    assert!(!doc.drawing.marks[0].lost);
    spec.features.remove(0);
    doc.parts[row] = Rc::new(spec.make()?);
    doc.refresh_dimensions(None);
    assert!(doc.drawing.leader_anchors[0].lost && doc.drawing.marks[0].lost);
    assert!(Sheet::build(&doc, &doc.drawing).is_err());
    Ok(())
}

#[test]
fn topology_interior_edge_and_oblique_radius_track_new_shape() {
    let mut m = Landmarks::default();
    m.edge([0., 0.], [40., 0.], true);
    m.edge([40., 0.], [40., 20.], true);
    m.circles.push(([10., 10.], 5.));
    let segment = m.bind(1, [40., 5.], None).unwrap();
    let rim = m.bind(1, [13., 14.], None).unwrap();
    let mut next = Landmarks::default();
    next.edge([50., 30.], [50., 0.], true);
    next.edge([0., 0.], [50., 0.], true);
    next.circles.push(([10., 10.], 10.));
    assert_eq!(next.resolve(segment).unwrap().0, [50., 7.5]);
    assert_eq!(next.resolve(rim).unwrap().0, [16., 18.]);
}
