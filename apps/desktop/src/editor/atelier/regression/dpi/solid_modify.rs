use super::construction::{apply, at, drag_handle};
use super::*;
use crate::editor::{Document, Kind, Profile, model3};
const SIZE: [u32; 2] = [1600, 960];
fn scene(key: &'static str, boxes: usize) -> Result<Workbench> {
    let mut w = Workbench::new(1, 100, SIZE);
    w.editor.draft = None;
    w.editor.picking_plane = false;
    w.editor.navigate(WorkspaceMode::Model);
    let mut doc = Document::default();
    for j in 0..boxes.max(1) {
        let mut spec = Profile {
            base: Some(model3::Op::new(
                if boxes == 0 { "cylinder" } else { "box" },
                None,
            )),
            model_id: (j + 1) as u64,
            ..Default::default()
        };
        let spacing = if key == "combine" { 32. } else { 54. };
        spec.component.pose.t[0] = j as f64 * spacing;
        doc.parts.push(std::rc::Rc::new(spec.make()?));
    }
    w.editor.doc = doc;
    w.editor.path = "Проверка операций.kinetra".into();
    w.editor.go_home();
    w.editor.clear_model_selection();
    w.editor.solid_action(key);
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    Ok(w)
}
fn tap(w: &mut Workbench, text: &str) {
    let out = w.frame(vec![]);
    w.click(w.visible(&out, text));
}
fn click(w: &mut Workbench, q: [f32; 3]) {
    let pos = at(w, q);
    w.click(pos);
}
fn finish(w: &mut Workbench) {
    apply(w);
    if w.editor.model_tool.is_some() || w.editor.controls.current.is_some() {
        let out = w.frame(vec![]);
        let labels = out
            .shapes
            .iter()
            .filter_map(|s| {
                if let Shape::Text(t) = &s.shape {
                    (t.pos.x > 1200.).then(|| t.galley.text())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        panic!("Не завершена операция {:?} {}", labels, w.editor.message);
    }
}
#[test]
fn round_and_bevel_by_edge_and_face() -> Result<()> {
    for key in ["fillet", "chamfer"] {
        let mut w = scene(key, 2)?;
        click(&mut w, [74., 0.3, 10.]);
        assert_eq!(w.editor.doc.selected, Some(1));
        assert_eq!(w.editor.controls.picked.len(), 1);
        let a = at(&w, [74., 0., 10.]);
        let d = at(&w, [74., 10., 5.]) - a;
        drag_handle(
            &mut w,
            a + d.normalized() * 42.,
            a + d.normalized() * 42. + d * 0.1,
        );
        let Some(Kind::Finish { size, .. }) = w.editor.controls.current.as_ref() else {
            panic!()
        };
        assert!(*size > 2.1, "{size}");
        assert!(w.editor.trial_body(1).is_some());
        assert_eq!(w.editor.doc.parts[1].spec.details.len(), 0);
        w.save_frame(key, 100, SIZE);
        finish(&mut w);
        assert!(w.editor.doc.parts[1].volume < 7999.);
        assert!((w.editor.doc.parts[0].volume - 8000.).abs() < 1e-4);
    }
    let mut w = scene("fillet", 1)?;
    click(&mut w, [22., 10., 10.]);
    assert_eq!(w.editor.controls.picked.len(), 4);
    w.save_frame("face-loop", 100, SIZE);
    click(&mut w, [22., 10., 10.]);
    assert!(w.editor.controls.picked.is_empty());
    Ok(())
}
#[test]
fn neutral_face_then_angle_and_undo() -> Result<()> {
    let mut w = scene("draft", 1)?;
    click(&mut w, [18., 10., 10.]);
    click(&mut w, [20., 0., 5.]);
    let center = at(&w, [20., 0., 5.]);
    drag_handle(&mut w, center + vec2(61., -4.), center + vec2(60., -15.));
    w.save_frame("draft", 100, SIZE);
    finish(&mut w);
    let d = &w.editor.doc.parts[0].spec.details[0];
    let Kind::Model(op) = &d.kind else { panic!() };
    assert!(op.args["angle"].as_f64().unwrap() > 8., "{}", op.args);
    assert!((w.editor.doc.parts[0].volume - 8000.).abs() > 10.);
    w.editor.travel(false);
    assert!(w.editor.doc.parts[0].spec.details.is_empty());
    Ok(())
}
#[test]
fn split_drag_rebuilds_both_outputs() -> Result<()> {
    let mut w = scene("split_body", 1)?;
    let center = at(&w, [20., 10., 5.]);
    let d = at(&w, [20., 10., 7.]) - center;
    let a = center + d.normalized() * 42.;
    drag_handle(&mut w, a, a + d);
    w.save_frame("split", 100, SIZE);
    finish(&mut w);
    assert_eq!(w.editor.doc.parts.len(), 2);
    let v = w.editor.doc.parts[0].volume;
    assert!((v - 5600.).abs() < 60., "{v}");
    assert!((v + w.editor.doc.parts[1].volume - 8000.).abs() < 1e-4);
    Ok(())
}
#[test]
fn planar_alignment_and_rotation() -> Result<()> {
    let mut w = scene("align", 2)?;
    tap(&mut w, "По граням");
    click(&mut w, [20., 10., 10.]);
    click(&mut w, [74., 10., 10.]);
    w.save_frame("align", 100, SIZE);
    finish(&mut w);
    assert_eq!(w.editor.doc.parts[0].spec.details.len(), 1);
    assert_eq!(w.editor.doc.parts[1].spec.details.len(), 0);
    let mut w = scene("move", 1)?;
    tap(&mut w, "Поворот вокруг оси");
    let a = at(&w, [20., 10., 5.]);
    drag_handle(&mut w, a + vec2(61., 0.), a + vec2(0., -61.));
    w.save_frame("rotate", 100, SIZE);
    finish(&mut w);
    let (a, b) = w.editor.doc.parts[0].world_box().unwrap();
    assert!((b[0] - a[0] - 20.).abs() < 0.1, "{a:?} {b:?}");
    Ok(())
}
#[test]
fn split_and_replace_by_two_picks() -> Result<()> {
    for (key, plane) in [("split_face", "YZ"), ("replace_face", "XY")] {
        let mut w = scene(key, 1)?;
        click(&mut w, [20., 10., 10.]);
        tap(&mut w, plane);
        let (origin, dest) = if key == "split_face" {
            ([0., 10., 10.], [15., 10., 10.])
        } else {
            ([20., 10., 0.], [20., 10., 7.])
        };
        let pos = at(&w, origin);
        let d = at(&w, dest) - pos;
        let a = pos + d.normalized() * 38.;
        drag_handle(&mut w, a, a + d);
        w.save_frame(key, 100, SIZE);
        finish(&mut w);
        if key == "replace_face" {
            assert!((w.editor.doc.parts[0].volume - 5600.).abs() < 80.);
        } else {
            assert!(
                w.editor.doc.parts[0]
                    .mesh
                    .tri_face
                    .iter()
                    .copied()
                    .max()
                    .unwrap()
                    >= 6
            );
        }
    }
    Ok(())
}
#[test]
fn cylinder_after_starting_silhouette() -> Result<()> {
    let mut w = scene("silhouette", 0)?;
    click(&mut w, [0., -10., 10.]);
    w.save_frame("silhouette", 100, SIZE);
    finish(&mut w);
    assert!((w.editor.doc.parts[0].volume - 2000. * std::f64::consts::PI).abs() < 0.001);
    Ok(())
}

#[test]
fn arrange_material_exclude_and_delete_are_explicit() -> Result<()> {
    let mut w = scene("arrange", 2)?;
    click(&mut w, [20., 10., 10.]);
    click(&mut w, [74., 10., 10.]);
    assert_eq!(w.editor.selected_bodies(), vec![0, 1]);
    let a = at(&w, [45., 10., 5.]);
    let d = at(&w, [50., 10., 5.]) - a;
    let pos = a + d.normalized() * 36.;
    drag_handle(&mut w, pos, pos + d);
    w.save_frame("arrange", 100, SIZE);
    apply(&mut w);
    assert!(!w.editor.body_command(), "{}", w.editor.message);
    let s = w.editor.doc.parts[1].world_box().unwrap().0;
    assert!((s[0] - 50.).abs() < 0.5, "{s:?}");
    w.editor.clear_model_selection();
    w.editor.solid_action("material");
    w.frame(vec![]);
    click(&mut w, [20., 10., 10.]);
    apply(&mut w);
    assert!(!w.editor.body_command());
    assert_eq!(w.editor.doc.views.materials.len(), 1);
    w.editor.clear_model_selection();
    w.editor.solid_action("exclude");
    w.frame(vec![]);
    click(&mut w, [20., 10., 10.]);
    assert!(w.editor.doc.hidden.is_empty());
    apply(&mut w);
    assert_eq!(w.editor.doc.hidden, vec![0]);
    w.editor.travel(false);
    assert!(w.editor.doc.hidden.is_empty());
    w.editor.clear_model_selection();
    w.editor.solid_action("delete");
    w.frame(vec![]);
    click(&mut w, [20., 10., 10.]);
    assert_eq!(w.editor.doc.parts.len(), 2);
    tap(&mut w, "Отмена");
    assert_eq!(w.editor.doc.parts.len(), 2);
    Ok(())
}
#[test]
fn silhouette_solid_division_and_reopen() -> Result<()> {
    let mut w = scene("silhouette", 0)?;
    click(&mut w, [0., -10., 10.]);
    tap(&mut w, "Разделить грани");
    tap(&mut w, "Разделить тело");
    finish(&mut w);
    let d = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert_eq!(d.parts.len(), 2);
    for p in &d.parts {
        assert!((p.volume - 1000. * std::f64::consts::PI).abs() < 0.01);
    }
    Ok(())
}

#[test]
fn press_pull_routes_edge_and_combine_keeps_target() -> Result<()> {
    let mut w = scene("press_pull", 1)?;
    click(&mut w, [20., 0.3, 10.]);
    assert!(matches!(
        w.editor.controls.current,
        Some(Kind::Finish { round: true, .. })
    ));
    assert_eq!(w.editor.controls.picked.len(), 1);
    finish(&mut w);
    assert!(w.editor.doc.parts[0].volume < 8000.);

    let mut w = scene("combine", 2)?;
    click(&mut w, [12., 10., 10.]);
    click(&mut w, [58., 10., 10.]);
    assert!(w.editor.doc.hidden.is_empty());
    finish(&mut w);
    assert!((w.editor.doc.parts[0].volume - 14400.).abs() < 1e-4);
    assert_eq!(w.editor.doc.hidden, vec![1]);
    Ok(())
}

#[test]
fn scale_grip_and_rotate_around_picked_edge() -> Result<()> {
    let mut w = scene("scale", 1)?;
    tap(&mut w, "Центр тела");
    let mid = at(&w, [20., 10., 5.]);
    let dir = (at(&w, [30., 10., 5.]) - mid).normalized();
    drag_handle(&mut w, mid + dir * 60., mid + dir * 92.5);
    finish(&mut w);
    let (a, b) = w.editor.doc.parts[0].world_box().unwrap();
    assert!(
        (a[0] + 10.).abs() < 0.2 && (b[0] - 50.).abs() < 0.2,
        "{a:?} {b:?}"
    );

    let mut w = scene("move", 1)?;
    tap(&mut w, "Поворот вокруг оси");
    tap(&mut w, "Ось по ребру");
    click(&mut w, [20., 0.3, 10.]);
    // The operation is anchored to the edge start, whose orientation is set
    // by the kernel. Use the panel to verify the edge selection independently
    // of which endpoint came first.
    let out = w.frame(vec![]);
    let row = w.visible(&out, "Угол");
    w.click(pos2(w.screen.right() - 150., row.y));
    w.key(Key::A, true);
    w.frame(vec![Event::Text("90".into())]);
    w.frame(vec![]);
    finish(&mut w);
    let (a, b) = w.editor.doc.parts[0].world_box().unwrap();
    assert!((b[2] - a[2] - 20.).abs() < 0.01, "{a:?} {b:?}");
    Ok(())
}
