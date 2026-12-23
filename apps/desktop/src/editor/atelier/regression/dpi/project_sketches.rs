//! Project through the workbench, including documents with no solid at all.
use super::project_geometry::{block, clicks, ctrl_click, project};
use super::*;
const SIZE: [u32; 2] = [1440, 900];

fn source(id: u64, origin: Pt) -> Profile {
    let mut d = sketch();
    add(
        &mut d,
        "line",
        json!({"points":[[-16.,-12.],[16.,-12.],[16.,12.],[-16.,12.]],"closed":true}),
    );
    add(
        &mut d,
        "circle.center",
        json!({"center":[0.,0.],"radius":6.,"connect":false}),
    );
    add(&mut d, "line", json!({"points":[[16.,12.],[21.,19.]]}));
    d.spec.model_id = id;
    d.spec.offset = 5. * id as f64;
    let [x, y] = origin;
    d.spec.book.as_mut().unwrap().frame = Some([origin, [x + 1., y], [x, y + 1.]]);
    d.spec
}

fn setup() -> Workbench {
    let mut w = empty_sketch_panel();
    w.editor.doc.sketches = vec![source(1, [-23., 7.]), source(2, [23., -6.])];
    w.editor.draft.as_mut().unwrap().zoom = 7.;
    w.frame(vec![]);
    project(&mut w);
    w
}

#[test]
fn single_replaces_and_ctrl_toggles_across_sketches() {
    let mut w = setup();
    let first = w.point(-23., 19.);
    let second = w.point(23., 6.);
    w.click(w.point(-23., -5.));
    w.click(first);
    w.save_frame("sketch-projection-edge", 100, SIZE);
    ctrl_click(&mut w, second);
    ctrl_click(&mut w, first);
    w.key(Key::Enter, false);
    assert_eq!(w.b().ops.len(), 1, "{}", w.a().report);
    let line = &w.a().scene.lines[0].path;
    assert_eq!(line, &[[39., 6.], [7., 6.]]);
    assert_eq!(w.b().links.len(), 1);
    assert_eq!(w.b().links[0].source_id, 2);
    assert!(w.a().scene.lines[0].projected);
    assert_eq!(w.a().tool, "@select");
}

#[test]
fn double_click_ring_ctrl_adds_circle_and_second_ring_one_history_step() -> Result<()> {
    let mut w = setup();
    let original = w.editor.doc.sketches.clone();
    let first = w.point(-23., 19.);
    let second = w.point(23., 6.);
    let circle = w.point(29., -6.);
    clicks(&mut w, first, false, 2);
    w.save_frame("sketch-projection-ring", 100, SIZE);
    ctrl_click(&mut w, circle);
    clicks(&mut w, second, true, 2);
    w.save_frame("sketch-projection-multi", 100, SIZE);
    assert!(w.b().ops.is_empty());
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "@select", "{}", w.a().report);
    assert_eq!(w.b().ops.len(), 9);
    assert_eq!(w.b().ops.iter().filter(|o| o.0 == "line").count(), 8);
    let c = &w.b().ops.iter().find(|o| o.0 == "circle.center").unwrap().1;
    let center: Pt = serde_json::from_value(c["center"].clone())?;
    assert!(dist(center, [23., -6.]) < 1e-7);
    assert!((c["radius"].as_f64().unwrap() - 6.).abs() < 1e-7);
    assert_eq!(w.b().actions.len(), 1);
    assert_eq!(w.b().links.len(), 9);
    assert!(w.b().links.iter().all(|l| l.sketch_curve.is_some()));
    w.key(Key::Z, true);
    assert!(w.b().ops.is_empty() && w.b().links.is_empty());
    w.key(Key::Y, true);
    assert_eq!(w.a().scene.lines.len(), 9);
    assert!(w.a().scene.lines.iter().all(|l| l.projected));
    w.save_frame("sketch-projection-result", 100, SIZE);
    w.editor.finish_sketch();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
    assert!(w.editor.doc.sketches[..2] == original);
    let bytes = w.editor.doc.bytes()?;
    let restored = File::restore(serde_json::from_slice(&bytes)?)?;
    assert_eq!(restored.sketches[2].book.as_ref().unwrap().ops.len(), 9);
    if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&base).join("project-sketches.sldrcad"), bytes)?;
    }
    Ok(())
}

#[test]
fn open_branch_and_double_click_on_inner_circle_stay_single() {
    let mut w = setup();
    let branch = w.point(-4.5, 22.5);
    let circle = w.point(-17., 7.);
    clicks(&mut w, branch, false, 2);
    clicks(&mut w, circle, true, 2);
    w.key(Key::Enter, false);
    assert_eq!(w.b().ops.len(), 2, "{}", w.a().report);
    assert_eq!(w.a().scene.lines.len(), 2);
    assert!(w.b().ops.iter().any(|o| o.0 == "circle.center"));
}

#[test]
fn hidden_and_current_sketch_not_available_and_visibility_updates_during_selection() {
    let mut w = empty_sketch_panel();
    w.editor.doc.sketches = vec![
        source(1, [-23., 7.]),
        source(2, [23., -6.]),
        source(3, [0., 0.]),
    ];
    w.editor
        .doc
        .views
        .tree
        .shown
        .insert("sketch-2".into(), false);
    w.editor.edit_saved_sketch(2);
    w.editor.draft.as_mut().unwrap().zoom = 7.;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    project(&mut w);
    assert_eq!(w.a().projections.len(), 6);
    let first = w.point(-23., 19.);
    w.click(first);
    w.editor
        .draft
        .as_mut()
        .unwrap()
        .sketch_visibility
        .insert(2, true);
    w.frame(vec![]);
    assert_eq!(w.a().projections.len(), 12);
    let second = w.point(23., 6.);
    ctrl_click(&mut w, second);
    w.editor
        .draft
        .as_mut()
        .unwrap()
        .sketch_visibility
        .insert(2, false);
    w.frame(vec![]);
    w.key(Key::Enter, false);
    assert_eq!(w.b().ops.len(), 4, "{}", w.a().report);
    assert_eq!(
        w.a().scene.lines.last().unwrap().path,
        [[-7., 19.], [-39., 19.]]
    );
}

#[test]
fn sketch_over_a_face_can_be_mixed_with_the_face_and_cancelled() -> Result<()> {
    let mut w = empty_sketch_panel();
    w.editor.doc.sketches = vec![source(2, [-23., 0.])];
    w.editor.doc.parts = vec![Rc::new(block().make()?)];
    w.editor.doc.selected = Some(0);
    w.editor.draft.as_mut().unwrap().zoom = 7.;
    w.frame(vec![]);
    for key in [Key::Escape, Key::Enter] {
        project(&mut w);
        w.click(w.point(-23., 0.));
        let p = w.point(-17., 0.);
        ctrl_click(&mut w, p);
        w.key(key, false);
        assert_eq!(w.a().tool, "@select", "{}", w.a().report);
        if key == Key::Escape {
            assert!(w.b().ops.is_empty());
        }
    }
    assert_eq!(w.b().ops.len(), 5);
    assert_eq!(w.b().links.len(), 5);
    assert_eq!(w.b().ops[4].0, "circle.center");
    assert!(
        w.b().links[..4]
            .iter()
            .all(|l| l.source_id == 1 && l.op < 4 && l.sketch_curve.is_none())
    );
    assert_eq!(w.b().links[4].source_id, 2);
    assert!(w.b().links[4].sketch_curve.is_some());
    w.editor.finish_sketch();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
    let mut profile = w.editor.doc.sketches[1].clone();
    profile.shift_links(1)?;
    assert_eq!(profile.book.as_ref().unwrap().links.len(), 5);
    Ok(())
}

#[test]
fn oblique_source_circle_preserves_an_ellipse() {
    let mut w = empty_sketch_panel();
    let mut tilted = source(1, [0., 0.]);
    let (s, c) = 0.6_f64.sin_cos();
    tilted.mount = Some([[1., 0., 0.], [0., c, s], [0., -s, c], [10., 5. * s, 4.]]);
    w.editor.doc.sketches = vec![tilted];
    w.editor.draft.as_mut().unwrap().zoom = 7.;
    w.frame(vec![]);
    project(&mut w);
    w.click(w.point(16., 0.));
    w.key(Key::Enter, false);
    assert_eq!(w.b().ops.len(), 1, "{}", w.a().report);
    assert_eq!(w.b().ops[0].0, "ellipse");
}

fn finish(w: &mut Workbench) {
    w.editor.finish_sketch();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
}

fn edit_source(w: &mut Workbench, index: usize, edit: usize, args: V) -> Result<()> {
    w.editor.edit_saved_sketch(index);
    let d = w.editor.draft.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    let next = b.revise_action(edit, Some(args), 0)?;
    d.studio.as_mut().unwrap().accept_revision(b, next)?;
    finish(w);
    Ok(())
}

fn check_circle(op: &Op, at: Pt, r: f64) {
    assert_eq!(op.0, "circle.center");
    let center: Pt = serde_json::from_value(op.1["center"].clone()).unwrap();
    assert!(dist(center, at) < 1e-7, "{center:?}, expected {at:?}");
    assert!(
        (op.1["radius"].as_f64().unwrap() - r).abs() < 1e-7,
        "{op:?}"
    );
}

#[test]
fn linked_and_independent_after_source_edits_reopen_and_undo() -> Result<()> {
    let mut w = setup();
    let first = w.point(-23., 19.);
    let second = w.point(23., 6.);
    let circle = w.point(-17., 7.);
    clicks(&mut w, first, false, 2);
    clicks(&mut w, second, true, 2);
    ctrl_click(&mut w, circle);
    assert!(w.a().associative);
    w.save_frame("projection-linked", 100, SIZE);
    w.key(Key::Enter, false);
    assert_eq!(w.b().links.len(), 9);
    project(&mut w);
    let out = w.frame(vec![]);
    let check = w.visible(&out, projection::LINK_LABEL);
    w.click(check);
    assert!(!w.a().associative);
    w.click(w.point(29., -6.));
    w.save_frame("projection-copy", 100, SIZE);
    w.key(Key::Enter, false);
    assert_eq!(w.b().ops.len(), 10, "{}", w.a().report);
    assert_eq!(w.b().links.len(), 9);
    finish(&mut w);
    let bytes = w.editor.doc.bytes()?;
    w.editor.doc = File::restore(serde_json::from_slice(&bytes)?)?;
    for i in [1, 2] {
        w.editor
            .doc
            .views
            .tree
            .shown
            .insert(format!("sketch-{i}"), false);
    }
    let capture = |w: &mut Workbench, name: &str| -> Result<()> {
        if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
            std::fs::write(
                Path::new(&base).join(format!("{name}.sldrcad")),
                w.editor.doc.bytes()?,
            )?;
        }
        w.editor.edit_saved_sketch(2);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.editor.draft.as_mut().unwrap().zoom = 7.;
        w.editor.draft.as_mut().unwrap().pan = Vec2::ZERO;
        w.frame(vec![]);
        assert_eq!(w.a().scene.lines.iter().filter(|l| l.projected).count(), 9);
        w.save_frame(name, 100, SIZE);
        finish(w);
        Ok(())
    };
    capture(&mut w, "projection-before")?;
    let circle_arg = json!({"center":[2.,-1.],"radius":9.,"connect":false});
    edit_source(&mut w, 0, 1, circle_arg.clone())?;
    let target = |w: &Workbench| w.editor.doc.sketches[2].book.clone().unwrap();
    check_circle(&target(&w).ops[4], [-21., 6.], 9.);
    w.editor.travel(false);
    check_circle(&target(&w).ops[4], [-23., 7.], 6.);
    w.editor.travel(true);
    check_circle(&target(&w).ops[4], [-21., 6.], 9.);
    edit_source(&mut w, 1, 1, circle_arg)?;
    edit_source(
        &mut w,
        1,
        0,
        json!({"points":[[-21.,-12.],[16.,-12.],[16.,12.],[-21.,12.]],"closed":true}),
    )?;
    let b = target(&w);
    check_circle(&b.ops[9], [23., -6.], 6.);
    assert_eq!(b.pull_regions()?.len(), 4);
    assert_eq!(b.ops[5].1["points"], json!([[2., -18.], [39., -18.]]));
    w.editor.doc = File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert!(target(&w) == b);
    capture(&mut w, "projection-after")?;
    Ok(())
}

#[test]
fn sketch_link_chain_reorder_cycle_missing_edge_and_detach() -> Result<()> {
    let mut w = setup();
    w.click(w.point(-17., 7.));
    w.key(Key::Enter, false);
    let mut target = w.d().spec.clone();
    target.model_id = 3;
    let mut downstream = target.clone();
    downstream.model_id = 4;
    downstream.book.as_mut().unwrap().links[0].source_id = 3;
    let mut doc = Document::default();
    doc.sketches = vec![downstream, target, source(1, [10., 15.])];
    doc.solve()?;
    check_circle(
        &doc.sketches[0].book.as_ref().unwrap().ops[0],
        [10., 15.],
        6.,
    );
    assert!(doc.sketches[1].uses_sketch(1));
    let original = doc.sketches[0].clone();
    doc.sketches[1].book.as_mut().unwrap().links[0].source_id = 4;
    assert!(doc.solve().unwrap_err().to_string().contains("Цикл"));
    doc.sketches[1].book.as_mut().unwrap().links[0].source_id = 1;
    doc.sketches[1].book.as_mut().unwrap().links[0].sketch_curve = Some("missing".into());
    assert!(doc.solve().unwrap_err().to_string().contains("missing"));
    assert!(doc.sketches[0] == original);
    let d = w.editor.draft.as_mut().unwrap();
    let a = d.studio.as_mut().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    a.change_projection(b, None, references::LinkAction::Freeze)?;
    let mut frozen = d.spec.clone();
    assert!(!frozen.uses_sketch(1));
    assert!(!frozen.update_links(&doc)?);
    let b = d.spec.book.as_mut().unwrap();
    a.change_projection(b, None, references::LinkAction::Resume)?;
    let mut resumed = d.spec.clone();
    assert!(resumed.update_links(&doc)?);
    check_circle(&resumed.book.as_ref().unwrap().ops[0], [10., 15.], 6.);
    let b = d.spec.book.as_mut().unwrap();
    a.change_projection(b, None, references::LinkAction::Detach)?;
    assert!(b.links.is_empty());
    assert!(!a.scene.lines[0].projected);
    Ok(())
}

#[test]
fn linked_edge_moves_off_target_origin_without_dragging_existing_points() -> Result<()> {
    let mut w = empty_sketch_panel();
    add(
        w.editor.draft.as_mut().unwrap(),
        "line",
        json!({"points":[[0.,0.],[0.,-15.]]}),
    );
    let mut src = sketch();
    add(&mut src, "line", json!({"points":[[0.,0.],[16.,0.]]}));
    src.spec.model_id = 1;
    w.editor.doc.sketches = vec![src.spec];
    w.frame(vec![]);
    project(&mut w);
    w.click(w.point(10., 0.));
    w.key(Key::Enter, false);
    assert_eq!(w.b().links.len(), 1);
    finish(&mut w);
    w.editor.doc.sketches[0].book.as_mut().unwrap().frame = Some([[4., 3.], [4., 4.], [3., 3.]]);
    w.editor.doc.solve()?;
    let mut target = Draft::new(w.editor.doc.sketches[1].clone(), None);
    target.studio_start();
    let lines = &target.studio.as_ref().unwrap().scene.lines;
    assert_eq!(lines[0].path, [[0., 0.], [0., -15.]]);
    assert_eq!(lines[1].path, [[4., 3.], [4., 19.]]);
    Ok(())
}

#[test]
fn linked_spline_rebuild_keeps_the_journal_and_new_endpoints() -> Result<()> {
    let mut src = sketch();
    add(
        &mut src,
        "spline.fit_point",
        json!({"points":[[2,3],[10,15],[30,4],[45,22]]}),
    );
    src.spec.model_id = 1;
    let mut w = empty_sketch_panel();
    w.editor.doc.sketches = vec![src.spec];
    w.frame(vec![]);
    project(&mut w);
    w.click(w.point(2., 3.));
    w.key(Key::Enter, false);
    assert_eq!(w.b().links.len(), 1, "{}", w.a().report);
    let n = w.b().ops[0].1["points"].as_array().unwrap().len();
    finish(&mut w);
    edit_source(
        &mut w,
        0,
        0,
        json!({"points":[[1,2],[13,7],[30,6],[48,12]]}),
    )?;
    let b = w.editor.doc.sketches[1].book.as_ref().unwrap();
    let pts = b.ops[0].1["points"].as_array().unwrap();
    assert_eq!(pts.len(), n);
    let endpoints: [Pt; 2] = [0, n - 1].map(|i| serde_json::from_value(pts[i].clone()).unwrap());
    assert!(dist(endpoints[0], [1., 2.]) < 1e-6 && dist(endpoints[1], [48., 12.]) < 1e-6);
    let mut same = w.editor.doc.sketches[1].clone();
    assert!(!same.update_links(&w.editor.doc)?);
    Ok(())
}
