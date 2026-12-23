use super::*;

const SIZE: [u32; 2] = [1440, 900];

pub(super) fn block() -> Profile {
    Profile {
        tool: Tool::Rect,
        model_id: 1,
        depth: 10.,
        points: vec![[-42., -20.], [0., 20.]],
        ..Default::default()
    }
}
fn cylinder() -> Profile {
    Profile {
        tool: Tool::Circle,
        model_id: 2,
        depth: 12.,
        points: vec![[24., 6.], [35., 6.]],
        ..Default::default()
    }
}
fn setup_parts(parts: Vec<Profile>) -> Result<Workbench> {
    let mut w = empty_sketch_panel();
    w.editor.doc.parts = parts
        .into_iter()
        .map(|p| p.make().map(Rc::new))
        .collect::<Result<_>>()?;
    w.editor.doc.selected = Some(0);
    w.editor.draft.as_mut().unwrap().zoom = 8.;
    w.frame(vec![]);
    Ok(w)
}
pub(super) fn project(w: &mut Workbench) {
    w.key(Key::P, false);
    w.frame(vec![]);
    assert_eq!(w.a().tool, "@project");
    assert!(!w.a().projections.is_empty(), "{}", w.a().report);
}
pub(super) fn ctrl_click(w: &mut Workbench, pos: Pos2) {
    clicks(w, pos, true, 1);
}
pub(super) fn clicks(w: &mut Workbench, pos: Pos2, ctrl: bool, times: usize) {
    let modifiers = Modifiers {
        ctrl,
        command: ctrl,
        ..Default::default()
    };
    w.frame(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false].into_iter().cycle().take(times * 2) {
        w.frame(vec![
            Event::Key {
                key: Key::F12,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            },
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            },
        ]);
    }
    w.frame(vec![]);
}

#[test]
fn edge_then_face_ctrl_toggle_and_one_undo() -> Result<()> {
    let mut w = setup_parts(vec![block(), cylinder()])?;
    project(&mut w);
    w.click(w.point(-23., 20.));
    w.save_frame("projection-edge", 100, SIZE);
    w.key(Key::Enter, false);
    assert_eq!(w.b().ops.len(), 1, "{}", w.a().report);
    assert_eq!(w.b().ops[0].0, "line");
    w.key(Key::Z, true);
    assert!(w.b().ops.is_empty());
    project(&mut w);
    w.click(w.point(-23., 5.));
    let circle = w.point(35., 6.);
    ctrl_click(&mut w, circle);
    ctrl_click(&mut w, circle);
    ctrl_click(&mut w, circle);
    w.save_frame("projection-multi", 100, SIZE);
    assert!(w.b().ops.is_empty());
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "@select", "{}", w.a().report);
    assert_eq!(
        w.b().ops.len(),
        5,
        "{:?}",
        w.b().ops.iter().map(|x| &x.0).collect::<Vec<_>>()
    );
    assert_eq!(w.b().links.len(), 5);
    assert_eq!(w.b().links.iter().filter(|l| l.source_id == 2).count(), 1);
    assert_eq!(w.b().actions.len(), 1);
    w.key(Key::Z, true);
    assert!(w.b().ops.is_empty() && w.b().links.is_empty());
    w.key(Key::Y, true);
    assert_eq!(w.b().links.len(), 5);
    w.save_frame("projection-result", 100, SIZE);
    w.editor.finish_sketch();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
    let bytes = w.editor.doc.bytes()?;
    let restored = File::restore(serde_json::from_slice(&bytes)?)?;
    assert_eq!(restored.sketches[0].book.as_ref().unwrap().links.len(), 5);
    if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&base).join("projection-example.sldrcad"), bytes)?;
    }
    Ok(())
}

#[test]
fn circle_creates_one_center_and_follows_radius() -> Result<()> {
    let mut w = setup_parts(vec![cylinder()])?;
    project(&mut w);
    w.click(w.point(24., 6.));
    w.key(Key::Enter, false);
    assert_eq!(
        w.a().scene.lines.len(),
        1,
        "{} {:?}",
        w.a().report,
        w.b().ops.iter().map(|x| &x.0).collect::<Vec<_>>()
    );
    assert_eq!(w.b().ops[0].0, "circle.center");
    let centers: Vec<_> = w
        .a()
        .scene
        .points
        .iter()
        .filter(|p| p.0 != "origin")
        .collect();
    assert_eq!(centers.len(), 1, "{centers:?}");
    assert!(dist(centers[0].1, [24., 6.]) < 1e-6);
    w.save_frame("projection-circle", 100, SIZE);
    let mut profile = w.d().spec.clone();
    let mut other = cylinder();
    other.points[1][0] = 38.;
    w.editor.doc.parts[0] = Rc::new(other.make()?);
    assert!(profile.update_links(&w.editor.doc)?);
    let b = profile.book.unwrap();
    assert!((b.ops[0].1["radius"].as_f64().unwrap() - 14.).abs() < 1e-6);
    Ok(())
}

#[test]
fn face_includes_hole_and_replaces_previous_selection() -> Result<()> {
    let mut w = setup_parts(vec![block(), cylinder()])?;
    w.editor.draft = None;
    let top = |p: &Part| {
        p.local()
            .tri_face
            .iter()
            .find_map(|&id| {
                Support::pick(p.local(), id)
                    .ok()
                    .filter(|f| f.frame[2][2] > 0.999)
            })
            .unwrap()
    };
    w.editor.face = Some(top(&w.editor.doc.parts[0]));
    w.editor.start_face(true, Tool::Circle);
    let d = w.editor.draft.as_mut().unwrap();
    d.spec.depth = 15.;
    d.add([0., 0.]);
    d.add([8., 0.]);
    w.editor.commit();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
    w.editor.face = Some(top(&w.editor.doc.parts[0]));
    w.editor.create_sketch();
    for _ in 0..3 {
        w.frame(vec![]);
    }
    project(&mut w);
    let center = w.a().canvas_origin;
    w.click(center);
    w.click(w.point(13., 6.));
    w.save_frame("projection-hole", 100, SIZE);
    w.key(Key::Enter, false);
    assert_eq!(
        w.b().ops.len(),
        5,
        "{} {:?}",
        w.a().report,
        w.b().ops.iter().map(|x| &x.0).collect::<Vec<_>>()
    );
    assert_eq!(
        w.b().ops.iter().filter(|x| x.0 == "circle.center").count(),
        1
    );
    assert!(w.b().links.is_empty());
    assert_eq!(w.a().scene.lines.len(), 5);
    Ok(())
}

#[test]
fn tilted_cylinder_projects_a_single_native_ellipse() -> Result<()> {
    let mut part = cylinder();
    let angle = 0.55_f64;
    part.component.pose.rotate([1., 0., 0.], angle, [0.; 3]);
    let center = part.component.pose.point([24., 6., 12.]);
    let mut w = setup_parts(vec![part])?;
    project(&mut w);
    w.click(w.point(center[0] as f32, center[1] as f32));
    let panel = w.frame(vec![]);
    w.click(w.visible(&panel, "ОК"));
    assert_eq!(w.a().tool, "@select", "{}", w.a().report);
    assert_eq!(w.b().ops.len(), 1);
    assert_eq!(w.b().ops[0].0, "ellipse");
    let mut profile = w.d().spec.clone();
    profile.update_links(&w.editor.doc)?;
    w.editor.finish_sketch();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
    let doc = File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert_eq!(doc.sketches[0].book.as_ref().unwrap().ops[0].0, "ellipse");
    Ok(())
}

#[test]
fn cancel_or_deselect_does_not_commit_all() -> Result<()> {
    let mut w = setup_parts(vec![block()])?;
    project(&mut w);
    let p = w.point(-23., 5.);
    w.click(p);
    ctrl_click(&mut w, p);
    w.key(Key::Enter, false);
    assert!(w.b().ops.is_empty());
    w.click(p);
    w.key(Key::Escape, false);
    assert_eq!(w.a().tool, "@select");
    assert!(w.b().ops.is_empty());
    Ok(())
}

#[test]
fn non_uniform_circle_arc_and_oblique_projection() {
    let sample = |s: f64, angle: f64| {
        (0..=45)
            .map(|i| {
                let t = angle * (i as f64 / 45.).powf(1.7);
                [7. + 11. * t.cos(), -4. + 11. * s * t.sin()]
            })
            .collect::<Vec<_>>()
    };
    let op = Studio2::project_op(&sample(1., std::f64::consts::TAU), false);
    assert_eq!(op.0, "circle.center");
    assert!((op.1["radius"].as_f64().unwrap() - 11.).abs() < 1e-7);
    assert_eq!(
        Studio2::project_op(&sample(1., 3.7), false).0,
        "arc.three_point"
    );
    assert_eq!(
        Studio2::project_op(&sample(0.65, std::f64::consts::TAU), false).0,
        "ellipse"
    );
}
