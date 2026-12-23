use super::*;
fn editor() -> Result<Editor> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.draft = None;
    e.doc = File::load(&home::sample_path("kinematic-pairs.sldrcad"))?;
    Ok(e)
}
fn restore(d: &Document) -> Result<Document> {
    File::restore(serde_json::from_slice(&d.bytes()?)?)
}
fn cubes() -> Result<Document> {
    let mut d = Document::default();
    for i in 0..3 {
        let x = i as f64 * 20.;
        let spec = Profile {
            model_id: i + 1,
            tool: Tool::Rect,
            points: vec![[x, 0.], [x + 10., 10.]],
            depth: 10.,
            ..Default::default()
        };
        d.parts.push(Rc::new(spec.make()?));
    }
    Ok(d)
}
#[test]
fn assembly_position_linked_revert_capture_reload_and_undo() -> Result<()> {
    let mut e = editor()?;
    let arm = (1, 0, 0);
    let slide = (2, 0, 0);
    e.doc.add_motion_link(arm, slide, -0.05)?;
    let start = e.doc.coordinate(arm);
    let stroke = e.doc.coordinate(slide);
    for angle in [start - 15., start - 60.] {
        e.change(e.doc.with_joint_angle(arm, angle)?);
    }
    assert!((e.doc.coordinate(slide) - stroke - 3.).abs() < 1e-7);
    assert_eq!(e.doc.views.mechanism.position.len(), 2);
    e.solid_action("revert_position");
    assert!((e.doc.coordinate(arm) - start).abs() < 1e-7, "{}", e.message);
    assert!((e.doc.coordinate(slide) - stroke).abs() < 1e-7);
    e.travel(false);
    e.solid_action("capture_position");
    assert!(e.doc.views.mechanism.position.is_empty());
    e.travel(false);
    assert_eq!(e.doc.views.mechanism.position.len(), 2);
    e.travel(true);
    e.change(e.doc.with_joint_angle(arm, start - 30.)?);
    e.doc = restore(&e.doc)?;
    e.solid_action("revert_position");
    assert!((e.doc.coordinate(arm) - start + 60.).abs() < 1e-7, "{}", e.message);
    assert!((e.doc.coordinate(slide) - stroke - 3.).abs() < 1e-7);
    assert_eq!(e.doc.views.mechanism.links.len(), 1);
    assert!(e.doc.views.mechanism.position.is_empty());
    let rev = e.doc.revision;
    e.solid_action("revert_position");
    assert_eq!(e.doc.revision, rev);
    Ok(())
}

#[test]
fn assembly_position_free_body_keeps_edits_and_respects_ground() -> Result<()> {
    let mut e = editor()?;
    e.doc = cubes()?;
    for x in [7., 12.] {
        let mut d = e.doc.clone();
        let mut s = d.parts[2].spec.clone();
        s.component.pose.t[0] = x;
        s.component.name = "Вал".into();
        d.parts[2] = Rc::new(d.parts[2].with_local_geometry(s)?);
        e.change(d);
    }
    for fixed in [true, false] {
        let mut d = e.doc.clone();
        d.set_grounded(model_tree::Scope::Root, Some(2), fixed)?;
        e.change(d);
        e.solid_action("revert_position");
        let c = &e.doc.parts[2].spec.component;
        assert_eq!(c.pose.t[0], if fixed { 12. } else { 0. }, "{}", e.message);
        assert_eq!(c.name, "Вал");
        assert_eq!(c.fixed, fixed);
    }
    Ok(())
}

#[test]
fn assembly_flow_link_study_drives_both_ways_and_undoes() -> Result<()> {
    let mut e = editor()?;
    e.pick_group(vec![1, 2]);
    let pose = |e: &Editor, i: usize| e.doc.parts[i].spec.component.pose;
    let (arm, slider) = (pose(&e, 1), pose(&e, 2));
    let initial = e.doc.coordinate((1, 0, 0));
    let mut study = Tools::new("study", &e);
    study.tracks = vec![(
        (1, 0, 0),
        vec![(0, initial), (50, initial - 60.), (100, initial)],
    )];
    study.step = 25.;
    let mid = study.sample(&e.doc, 0.)?;
    assert!((mid.coordinate((1, 0, 0)) - (initial - 30.)).abs() < 1e-7);
    assert!(pose(&e, 1) == arm);
    let next = study.result(&e.doc)?;
    e.change(next);
    e.pick_group(vec![1, 2]);
    let mut link = Tools::new("link", &e);
    link.values = [60., 3.];
    link.reverse = true;
    let next = link.result(&e.doc)?;
    e.change(next);
    assert!(pose(&e, 1) == arm && pose(&e, 2) == slider);
    e.doc = restore(&e.doc)?;
    assert_eq!(e.doc.views.mechanism.links.len(), 1);
    assert_eq!(e.doc.views.mechanism.studies.len(), 1);
    if let Some(dir) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(
            std::path::Path::new(&dir).join("linked-motion.sldrcad"),
            e.doc.bytes()?,
        )?;
    }
    e.pick_group(vec![1]);
    e.solid_action("drive");
    e.test_drive_increment(-60.)?;
    assert!((pose(&e, 2).t[2] - slider.t[2] - 3.).abs() < 1e-6);
    assert!(pose(&e, 1) != arm);
    let other = restore(&e.doc)?;
    let v = other.coordinate((2, 0, 0));
    let back = other.sample_axes(&[((2, 0, 0), v - 3.)])?;
    assert!((back.coordinate((1, 0, 0)) - initial).abs() < 1e-6);
    assert!(e.doc.add_motion_link((2, 0, 0), (1, 0, 0), 2.).is_err());
    e.travel(false);
    assert!(pose(&e, 2) == slider);
    Ok(())
}
#[test]
fn assembly_flow_contact_stops_traversal_and_ignores_outside_set() -> Result<()> {
    let mut d = cubes()?;
    let mut s = d.parts[2].spec.clone();
    s.component.mates.push(Mate {
        kind: Prismatic,
        target: 0,
        relative: Pose::default(),
        a: 0,
        b: 0,
        disabled: false,
        info: placed::JointInfo {
            mount: Some(placed::Mount {
                point: [0.; 3],
                normal: BASIS[0],
            }),
            ..Default::default()
        },
        value: 0.,
        flip: false,
        before: None,
        supports: None,
    });
    d.parts[2] = Rc::new(d.parts[2].with_joint_spec(s)?);
    d.solve()?;
    d.views.mechanism.enabled = true;
    d.views.mechanism.sets = vec![vec![1, 3]];
    let id = (2, 0, 0);
    let clear = d.sample_axes(&[(id, -30.)])?;
    assert!(clear.parts[2].bounds(0)[0] > 9.999);
    d.views.mechanism.all = true;
    assert!(d.sample_axes(&[(id, -30.)]).is_err());
    assert!(d.sample_axes(&[(id, -10.)]).is_ok());
    // A long pointer jump can end beyond the entire middle cube. Reject
    // repeated attempts from the last safe position and allow reversal.
    let safe = d.sample_segment(&d, &[(id, -9.)])?;
    for destination in [-30., -34.] {
        assert!(d.sample_segment(&safe, &[(id, destination)]).is_err());
    }
    let back = d.sample_segment(&safe, &[(id, -2.)])?;
    assert_eq!(back.coordinate(id), -2.);
    assert_eq!(safe.coordinate(id), -9.);
    assert_eq!(d.coordinate(id), 0.);
    Ok(())
}

#[test]
fn contacts_find_movers_on_either_side_and_respect_sets() -> Result<()> {
    let mut before = cubes()?;
    before.views.mechanism.all = true;
    for (row, x) in [(0, 15.), (2, -15.)] {
        let mut after = before.clone();
        let mut spec = before.parts[row].spec.clone();
        spec.component.pose.t[0] = x;
        after.parts[row] = Rc::new(before.parts[row].with_local_geometry(spec)?);
        assert!(after.check_contacts(&before).is_err());
        after.views.mechanism.all = false;
        after.views.mechanism.enabled = true;
        after.views.mechanism.sets = vec![vec![1, 3], vec![2]];
        assert!(after.check_contacts(&before).is_ok());
        after.views.mechanism.sets.push(vec![1, 2, 3]);
        assert!(after.check_contacts(&before).is_err());
    }
    Ok(())
}

#[test]
fn assembly_flow_rigid_group_tracks_anchor_and_insertion_preserves_pose() -> Result<()> {
    let mut e = editor()?;
    e.doc = cubes()?;
    e.pick_group(vec![0, 1, 2]);
    let mut tool = Tools::new("rigid", &e);
    let mut d = tool.result(&e.doc)?;
    let mut s = d.parts[0].spec.clone();
    s.component.pose.t[2] = 12.;
    d.parts[0] = Rc::new(d.parts[0].with_joint_spec(s)?);
    d.solve()?;
    for p in &d.parts {
        assert!((p.spec.component.pose.t[2] - 12.).abs() < 1e-7)
    }
    let mut ins = Tools::new("insert", &e);
    ins.picker.path = home::sample_path("cylinder.sldrcad");
    ins.distance = [50., 10., 0.];
    ins.angles[2] = 90.;
    let inserted = ins.result(&e.doc)?;
    assert_eq!(inserted.parts.len(), 4);
    assert_eq!(inserted.parts[3].spec.component.pose.t, ins.distance);
    Ok(())
}
#[test]
fn assembly_flow_new_component_has_no_placeholder_and_owns_new_geometry() -> Result<()> {
    let mut e = editor()?;
    e.doc = Document::default();
    let mut t = Tools::new("new", &e);
    t.name = "Корпус".into();
    let created = t.result(&e.doc)?;
    e.change(created);
    assert!(e.doc.parts.is_empty());
    let id = e.doc.views.tree.active.unwrap();
    let mut d = e.doc.clone();
    d.set_grounded(Scope::Component(id), None, true)?;
    d.parts.push(cubes()?.parts[0].clone());
    e.change(d);
    let d = restore(&e.doc)?;
    assert_eq!(d.scope_title(d.body_scope(0)), "Корпус");
    assert_eq!(d.body_scope(0), Scope::Component(id));
    assert!(d.grounded(0));
    Ok(())
}
