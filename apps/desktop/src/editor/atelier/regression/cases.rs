use super::*;
#[test]
fn ring_loss_and_multiple_regions() {
    let mut d = sketch();
    add(
        &mut d,
        "circle.center",
        json!({"center":[10,10],"radius":20}),
    );
    add(
        &mut d,
        "circle.center",
        json!({"center":[10,10],"radius":5}),
    );
    assert!(
        (d.spec.make().unwrap().volume - 375. * std::f64::consts::PI * d.spec.depth).abs() < 0.001
    );
    add(&mut d, "delete", json!({"entities":["c2"]}));
    assert!(d.spec.make().is_err());
    let b = d.spec.book.as_mut().unwrap();
    b.select_region(&d.studio.as_ref().unwrap().scene, 0);
    add(
        &mut d,
        "circle.center",
        json!({"center":[50,10],"radius":5}),
    );
    let a = d.studio.as_ref().unwrap();
    let b = d.spec.book.as_mut().unwrap();
    let other = 1 - b.selected(&a.scene).unwrap();
    b.toggle_region(&a.scene, other);
    assert!(
        (d.spec.make().unwrap().volume - 425. * std::f64::consts::PI * d.spec.depth).abs() < 0.001
    );
}
#[test]
fn duplicate_constraint_and_copy_are_not_edits() {
    let mut d = sketch();
    add(
        &mut d,
        "line",
        json!({"points":[[12,1],[32,1]],"infer":true}),
    );
    add(
        &mut d,
        "circle.center",
        json!({"center":[10,10],"radius":5}),
    );
    rewind(&mut d, false);
    add(&mut d, "copy", json!({"entities":["l1"]}));
    assert_eq!(d.future.len(), 1);
    let a = d.studio.as_mut().unwrap();
    a.picks = vec!["l1".into()];
    a.choose("constraint.horizontal");
    a.check_constraint(d.spec.book.as_mut().unwrap());
    assert!(a.report.contains("Уже задано"), "{}", a.report);
    a.apply(d.spec.book.as_mut().unwrap());
    assert!(a.feedback.duplicate);
    a.toggle("l1".into());
    assert_eq!(a.picks, ["l1"]);
    a.check_constraint(d.spec.book.as_mut().unwrap());
    assert!(a.feedback.duplicate, "{}", a.report);
    assert_eq!(a.scene.rules.len(), 1);
    assert_eq!(d.spec.book.as_ref().unwrap().ops.len(), 1);
    rewind(&mut d, true);
    add(&mut d, "paste", json!({"at":[100,10]}));
    let b = d.spec.book.as_ref().unwrap();
    let mut s = b.replay().unwrap();
    assert_eq!(Scene::read(&mut s).unwrap().lines.len(), 3);
    rewind(&mut d, false);
    assert_eq!(d.studio.as_ref().unwrap().scene.lines.len(), 2);
}
#[test]
fn axis_constraint_accepts_a_line_after_a_selected_point() {
    let mut d = sketch();
    add(
        &mut d,
        "line",
        json!({"points":[[12,1],[32,1]],"infer":true}),
    );
    let a = d.studio.as_mut().unwrap();
    for tool in [
        "constraint.horizontal",
        "constraint.vertical",
        "constraint.horizontal_vertical",
    ] {
        a.picks = vec!["l1.start".into()];
        a.choose(tool);
        a.toggle("l1".into());
        assert_eq!(a.args().unwrap(), json!({"line":"l1"}));
        a.toggle("l1.start".into());
        assert!(a.args().is_err());
        a.toggle("l1.end".into());
        assert_eq!(a.args().unwrap(), json!({"points":["l1.start","l1.end"]}));
    }
    a.picks = vec!["l1.start".into()];
    a.choose("constraint.horizontal");
    a.toggle("l1".into());
    a.check_constraint(d.spec.book.as_mut().unwrap());
    assert!(a.feedback.duplicate, "{}", a.report);
    assert_eq!(a.scene.rules.len(), 1);
}
#[test]
fn clipboard_survives_undo_rebranch_and_round_trip() {
    let mut d = sketch();
    add(
        &mut d,
        "line",
        json!({"points":[[12,2],[32,2]],"infer":true}),
    );
    add(&mut d, "copy", json!({"entities":["l1"]}));
    rewind(&mut d, false);
    assert!(d.studio.as_ref().unwrap().scene.lines.is_empty());
    add(&mut d, "paste", json!({}));
    add(&mut d, "paste", json!({}));
    let original = d.studio.as_ref().unwrap().scene.points.clone();
    let b = d.spec.book.as_ref().unwrap();
    assert_eq!(b.ops.len(), 2);
    assert_eq!(b.clips.len(), 2);
    assert_eq!(b.clips[1].pastes, 1);
    let restored: Book = serde_json::from_slice(&serde_json::to_vec(b).unwrap()).unwrap();
    let mut s = restored.replay().unwrap();
    let scene = Scene::read(&mut s).unwrap();
    assert_eq!(scene.lines.len(), 2);
    assert_ne!(scene.lines[0].path, scene.lines[1].path);
    assert_eq!(scene.rules.len(), 2);
    assert_eq!(scene.points, original);
    rewind(&mut d, false);
    rewind(&mut d, true);
    assert_eq!(d.studio.as_ref().unwrap().scene.points, original);
}
#[test]
fn pasted_line_is_independent_and_cut_survives_undo() {
    let mut d = sketch();
    add(&mut d, "line", json!({"points":[[12,1],[32,1]]}));
    add(&mut d, "copy", json!({"entities":["l1"]}));
    add(&mut d, "paste", json!({"translate":[0,10]}));
    let b = d.spec.book.as_ref().unwrap();
    let next = b
        .revise_action(0, Some(json!({"points":[[12,1],[52,1]]})), 0)
        .unwrap();
    let mut s = next.replay().unwrap();
    let scene = Scene::read(&mut s).unwrap();
    assert_eq!(scene.lines[0].path.last(), Some(&[52., 1.]));
    assert_eq!(scene.lines[1].path.last(), Some(&[32., 11.]));
    add(&mut d, "cut", json!({"entities":["l2"]}));
    rewind(&mut d, false);
    add(&mut d, "paste", json!({"translate":[0,5]}));
    let mut s = d.spec.book.as_ref().unwrap().replay().unwrap();
    assert_eq!(
        Scene::read(&mut s).unwrap().lines[2].path.last(),
        Some(&[32., 16.])
    );
}
#[test]
fn old_clipboard_replays_and_invalid_references_fail() {
    let mut b = Book::default();
    b.ops
        .push(("line".into(), json!({"points":[[11,2],[20,5]]})));
    b.ops.push(("paste".into(), json!({"translate":[0,10]})));
    let old = json!({"at":1,"paste":1,"params":{"entities":["l1"]}});
    b.clips.push(serde_json::from_value(old).unwrap());
    assert_eq!(
        Scene::read(&mut b.replay().unwrap()).unwrap().lines.len(),
        2
    );
    let copy = b
        .revise_action(1, Some(json!({"translate":[0,15]})), 0)
        .unwrap();
    let mut revised = copy.replay().unwrap();
    assert_eq!(
        Scene::read(&mut revised).unwrap().lines[1].path.last(),
        Some(&[20., 20.])
    );
    b.clips.push(b.clips[0].clone());
    assert!(b.replay().is_err());
}
#[test]
fn timeline_edits_validate_descendants() {
    let mut d = sketch();
    add(&mut d, "line", json!({"points":[[10,1],[20,5]]}));
    add(&mut d, "constraint.horizontal", json!({"line":"l1"}));
    let b = d.spec.book.as_ref().unwrap();
    assert!(b.revise_action(0, None, 0).is_err());
    assert!(b.revise_action(1, None, -1).is_err());
    let mut s = b.at(1).unwrap();
    assert!(Scene::read(&mut s).unwrap().rules.is_empty());
    let off = b.revise_action(1, None, 0).unwrap();
    let mut s = off.replay().unwrap();
    assert!(Scene::read(&mut s).unwrap().rules.is_empty());
    let edited = b
        .revise_action(0, Some(json!({"points":[[10,1],[40,1]]})), 0)
        .unwrap();
    let mut s = edited.replay().unwrap();
    assert_eq!(Scene::read(&mut s).unwrap().lines[0].path[1][0], 40.);
}
#[test]
fn unchanged_sketch_not_dirty() {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    e.open_project(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketch-locked.sldrcad"
    ));
    e.open_first_sketch();
    e.draft.as_mut().unwrap().studio_start();
    e.finish_sketch();
    assert!(e.undo.is_empty() && !e.project.dirty);
}
