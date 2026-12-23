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
    w.save_frame("exclude", 100, SIZE);
    apply(&mut w);
    assert_eq!(w.editor.doc.hidden, vec![0]);
    assert_eq!(w.editor.doc.finished_parts().count(), 1);
    let restored = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert_eq!(restored.finished_parts().count(), 1);
    assert_eq!(restored.hidden, vec![0]);
    let (step, off) = w
        .editor
        .ribbon_events()
        .into_iter()
        .find_map(|r| r.3)
        .unwrap();
    assert!(!off);
    assert!(w.editor.toggle_history_step(step)?);
    assert!(w.editor.doc.hidden.is_empty());
    assert_eq!(w.editor.doc.finished_parts().count(), 2);
    w.editor.travel(false);
    assert_eq!(w.editor.doc.hidden, vec![0]);
    w.editor.travel(false);
    assert!(w.editor.doc.hidden.is_empty());
    w.editor.clear_model_selection();
    w.editor.solid_action("delete");
    w.frame(vec![]);
    click(&mut w, [20., 10., 10.]);
    assert_eq!(w.editor.doc.parts.len(), 2);
    w.save_frame("delete", 100, SIZE);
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
    w.save_frame("combine", 100, SIZE);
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

#[test]
fn planar_face_source_clicked_then_dragged() -> Result<()> {
    let mut w = scene("extrude", 1)?;
    assert!(w.editor.pull.is_some(), "{}", w.editor.message);
    click(&mut w, [20., 10., 10.]);
    w.frame(vec![]);
    let start =
        w.editor.pull.as_ref().unwrap().handle_positions[0].expect("Стрелка выдавливания грани");
    let [x, y, _] = w.editor.camera.project_axes()[2];
    drag_handle(&mut w, start, start + vec2(x, y).normalized() * 35.);
    w.save_frame("extrude-face", 100, SIZE);
    apply(&mut w);
    assert!(w.editor.pull.is_none(), "{}", w.editor.message);
    assert_eq!(w.editor.doc.parts.len(), 1);
    assert!(w.editor.doc.parts[0].volume > 16000.);
    w.editor.travel(false);
    assert!((w.editor.doc.parts[0].volume - 8000.).abs() < 1e-4);
    Ok(())
}

#[test]
fn edge_options_two_sizes_angle_and_variable_radius() -> Result<()> {
    for (key, current, mode, shot) in [
        ("chamfer", "Равные отступы", "Два отступа", "two-distances"),
        (
            "chamfer",
            "Равные отступы",
            "Отступ и угол",
            "distance-angle",
        ),
        (
            "fillet",
            "Постоянный радиус",
            "Переменный радиус",
            "variable-radius",
        ),
    ] {
        let mut w = scene(key, 1)?;
        click(&mut w, [20., 0.3, 10.]);
        tap(&mut w, current);
        tap(&mut w, mode);
        w.frame(vec![]);
        w.save_frame(shot, 100, SIZE);
        finish(&mut w);
        let reopened =
            crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
        let volume = reopened.parts[0].volume;
        assert!(volume < 8000. && volume > 7800., "{mode}: {volume}");
        if shot == "two-distances" {
            assert!((volume - 7960.).abs() < 1e-4, "{volume}");
        }
        if shot == "distance-angle" {
            assert!((volume - 7920.).abs() < 1e-4, "{volume}");
        }
    }
    Ok(())
}
#[test]
fn offset_two_faces_and_closed_shell_by_mouse() -> Result<()> {
    let mut w = scene("offset_face", 1)?;
    click(&mut w, [20., 10., 10.]);
    click(&mut w, [20., 0., 5.]);
    w.frame(vec![]);
    w.save_frame("offset-pair", 100, SIZE);
    apply(&mut w);
    assert!(!w.editor.direct_shape(), "{}", w.editor.test_error());
    assert!(
        (w.editor.doc.parts[0].volume - 48000.).abs() < 0.01,
        "{}",
        w.editor.doc.parts[0].volume
    );
    let mut w = scene("shell", 1)?;
    tap(&mut w, "Замкнутая оболочка");
    click(&mut w, [20., 10., 10.]);
    let out = w.frame(vec![]);
    let row = w.visible(&out, "Толщина");
    w.click(pos2(w.screen.right() - 145., row.y));
    w.key(Key::A, true);
    w.frame(vec![Event::Text("2".into())]);
    w.frame(vec![]);
    w.save_frame("shell-closed", 100, SIZE);
    apply(&mut w);
    assert!(!w.editor.direct_shape(), "{}", w.editor.test_error());
    assert!((w.editor.doc.parts[0].volume - (8000. - 36. * 16. * 6.)).abs() < 0.01);
    Ok(())
}

#[test]
fn move_snap_on_second_body_and_drag_face() -> Result<()> {
    let mut w = scene("move", 2)?;
    click(&mut w, [20., 10., 10.]);
    tap(&mut w, "По двум точкам");
    click(&mut w, [20., 10., 10.]);
    click(&mut w, [74., 10., 10.]);
    finish(&mut w);
    let (a, _) = w.editor.doc.parts[0].world_box().unwrap();
    assert!((a[0] - 54.).abs() < 0.01, "{a:?}");

    let mut w = scene("move", 1)?;
    tap(&mut w, "Грань");
    click(&mut w, [20., 10., 10.]);
    let start = at(&w, [20., 10., 10.]);
    let dz = at(&w, [20., 10., 14.]) - start;
    let tip = start + dz.normalized() * 59.;
    drag_handle(&mut w, tip, tip + dz);
    w.save_frame("move-face", 100, SIZE);
    finish(&mut w);
    let (a, b) = w.editor.doc.parts[0].world_box().unwrap();
    assert!(a[2].abs() < 0.01 && (b[2] - 14.).abs() < 0.1, "{a:?} {b:?}");
    Ok(())
}

#[test]
fn material_library_assign_and_reopen() -> Result<()> {
    let mut w = scene("library", 1)?;
    assert!(w.editor.body_command());
    w.save_frame("materials", 100, SIZE);
    apply(&mut w);
    assert!(
        w.editor
            .doc
            .views
            .material_library
            .contains_key("Новый материал"),
        "{}",
        w.editor.message
    );
    w.editor.clear_model_selection();
    w.editor.solid_action("material");
    w.frame(vec![]);
    click(&mut w, [20., 10., 10.]);
    tap(&mut w, "Сталь");
    tap(&mut w, "Новый материал");
    w.save_frame("physical", 100, SIZE);
    apply(&mut w);
    let restored = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert_eq!(
        restored.views.materials[&1],
        ("Новый материал".to_string(), 7850.)
    );
    assert_eq!(restored.views.material_library["Новый материал"].0, 7850.);
    Ok(())
}

#[test]
fn modify_document_commands_and_simplification() -> Result<()> {
    for (key, label) in [
        ("paint", "Внешний вид и цвет"),
        ("params", "Параметры документа"),
        ("bom", "Компоненты и размещение"),
        ("simplify", "Объём, мм³"),
    ] {
        let mut w = scene(key, 2)?;
        let out = w.frame(vec![]);
        w.visible(&out, label);
        w.save_frame(key, 100, SIZE);
        assert_eq!(w.editor.doc.parts.len(), 2);
    }
    let w = scene("rebuild", 2)?;
    assert_eq!(w.editor.doc.finished_parts().count(), 2);
    assert_eq!(w.editor.doc.parts[0].volume.round(), 8000.);
    let mut w = scene("bounding_solid", 2)?;
    assert!(w.editor.model_tool.is_some());
    click(&mut w, [20., 10., 10.]);
    click(&mut w, [74., 10., 10.]);
    w.save_frame("bounds", 100, SIZE);
    assert_eq!(w.editor.doc.parts.len(), 2);
    Ok(())
}

// Keep the editable result beside each preview when generating the visual guide.
fn save_modify_sample(w: &Workbench, label: &str) -> Result<()> {
    if let Some(dir) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        let path = Path::new(&dir).join(format!("{label}.sldrcad"));
        std::fs::write(path, w.editor.doc.bytes()?)?;
    }
    Ok(())
}

#[test]
fn advanced_fillet_options_in_canvas() -> Result<()> {
    for mode in ["full-round", "station-fillet", "g2-fillet", "chord"] {
        let mut w = scene("fillet", 1)?;
        if mode == "full-round" {
            tap(&mut w, "Полное скругление");
            click(&mut w, [18., 0., 5.]);
            assert_eq!(w.editor.controls.picked.len(), 2);
        } else {
            click(&mut w, [20., 0.3, 10.]);
            if mode == "station-fillet" {
                tap(&mut w, "Постоянный радиус");
                tap(&mut w, "Переменный радиус");
                tap(&mut w, "+ Радиус на ребре");
            } else {
                tap(&mut w, "Касательность G1");
                tap(
                    &mut w,
                    if mode == "g2-fillet" {
                        "Кривизна G2"
                    } else {
                        "По длине хорды"
                    },
                );
            }
        }
        w.frame(vec![]);
        w.save_frame(mode, 100, SIZE);
        finish(&mut w);
        save_modify_sample(&w, mode)?;
        let d = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
        assert!(d.parts[0].volume < 7999., "{mode}");
    }
    Ok(())
}
#[test]
fn advanced_lattice_panel_and_reopen() -> Result<()> {
    let mut w = scene("volumetric", 1)?;
    click(&mut w, [21., 0., 5.]);
    w.frame(vec![]);
    let count = w
        .editor
        .lattice_preview(0)
        .expect("lattice preview")
        .triangles
        .len();
    assert!(count > 200);
    tap(&mut w, "Равномерно");
    tap(&mut w, "Градиент");
    w.frame(vec![]);
    w.save_frame("lattice", 100, SIZE);
    apply(&mut w);
    save_modify_sample(&w, "lattice")?;
    assert_eq!(w.editor.doc.views.meshes.len(), 1, "{}", w.editor.message);
    let doc = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert_eq!(doc.visible_stls().count(), 1);
    assert!(doc.hidden.contains(&0));
    assert_ne!(
        doc.views.meshes[0]
            .display()
            .next()
            .unwrap()
            .triangles
            .len(),
        count
    );
    w.editor.solid_action("volumetric");
    w.frame(vec![]);
    tap(&mut w, "Новая решётка");
    tap(&mut w, "Решётка 1 · Гироид");
    w.frame(vec![]);
    assert!(w.editor.lattice_preview(0).is_some());
    tap(&mut w, "Гироид");
    tap(&mut w, "Крест");
    w.frame(vec![]);
    w.save_frame("cross", 100, SIZE);
    apply(&mut w);
    save_modify_sample(&w, "cross")?;
    assert_eq!(w.editor.doc.views.meshes.len(), 1);
    assert_ne!(
        w.editor.doc.views.meshes[0]
            .display()
            .next()
            .unwrap()
            .triangles
            .len(),
        doc.views.meshes[0]
            .display()
            .next()
            .unwrap()
            .triangles
            .len()
    );
    let prior = w.editor.doc.views.meshes[0].clone();
    let mut changed = w.editor.doc.clone();
    let mut spec = changed.parts[0].spec.clone();
    spec.base.as_mut().unwrap().args["length"] = serde_json::json!(28.);
    spec.component.pose.rotate([0., 0., 1.], 0.22, [0.; 3]);
    changed.parts[0] = std::rc::Rc::new(spec.make()?);
    // This direct model edit bypasses the command that clears the previous toast.
    w.editor.message.clear();
    w.editor.change(changed);
    assert!(
        prior != w.editor.doc.views.meshes[0],
        "{}",
        w.editor.message
    );
    w.editor.go_home();
    w.frame(vec![]);
    w.save_frame("rebuilt-lattice", 100, SIZE);
    save_modify_sample(&w, "rebuilt-lattice")?;
    w.editor.travel(false);
    assert!(prior == w.editor.doc.views.meshes[0]);
    w.editor.travel(false);
    w.editor.travel(false);
    assert!(w.editor.doc.views.meshes.is_empty());
    assert!(w.editor.doc.hidden.is_empty());
    Ok(())
}
#[test]
fn advanced_parting_draft_in_view() -> Result<()> {
    let mut w = scene("draft", 1)?;
    tap(&mut w, "XY");
    click(&mut w, [18., 0., 6.]);
    tap(&mut w, "Без разъёма");
    tap(&mut w, "Две стороны");
    let pt = at(&w, [20., 10., 0.]);
    let v = at(&w, [20., 10., 5.]) - pt;
    let a = pt + v.normalized() * 38.;
    drag_handle(&mut w, a, a + v);
    w.save_frame("parting", 100, SIZE);
    finish(&mut w);
    save_modify_sample(&w, "parting")?;
    assert!(w.editor.doc.parts[0].volume < 7999.);
    Ok(())
}

#[test]
fn advanced_curved_face_mouse_and_reopen() -> Result<()> {
    for key in ["split_face", "replace_face"] {
        let mut w = scene(key, 1)?;
        let mut cyl = model3::Op::new("cylinder", None);
        cyl.args = serde_json::json!({"radius":8.,"height":18.,"base":[20.,10.,0.]});
        let p = Profile {
            base: Some(cyl),
            model_id: 2,
            ..Default::default()
        }
        .make()?;
        w.editor.doc.parts.push(std::rc::Rc::new(p));
        w.editor.go_home();
        w.frame(vec![]);
        click(
            &mut w,
            if key == "split_face" {
                [35., 5., 10.]
            } else {
                [40., 10., 4.]
            },
        );
        click(&mut w, [20., 2., 14.]);
        w.frame(vec![]);
        w.save_frame(
            if key == "split_face" {
                "curved-split"
            } else {
                "curved-replace"
            },
            100,
            SIZE,
        );
        finish(&mut w);
        save_modify_sample(
            &w,
            if key == "split_face" {
                "curved-split"
            } else {
                "curved-replace"
            },
        )?;
        let doc = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
        let expected = if key == "split_face" {
            8000.
        } else {
            640. * std::f64::consts::PI
        };
        assert!((doc.parts[0].volume - expected).abs() < 0.001);
        assert!(doc.parts[1].volume > 3000.);
        let Kind::Model(op) = &doc.parts[0].spec.details[0].kind else {
            panic!()
        };
        assert_eq!(op.args["plane"], "face");
    }
    Ok(())
}

#[test]
fn spatial_draft_mouse() -> Result<()> {
    let mut w = scene("draft", 1)?;
    tap(&mut w, "XY");
    click(&mut w, [18., 0., 6.]);
    click(&mut w, [40., 11., 4.]);
    tap(&mut w, "Без разъёма");
    tap(&mut w, "Две стороны");
    tap(&mut w, "Линия разъёма в 3D");
    tap(&mut w, "По точкам");
    for p in [[2., 0., 3.], [40., 0., 5.], [40., 18., 7.]] {
        click(&mut w, p);
    }
    tap(&mut w, "Готово");
    w.frame(vec![]);
    w.save_frame("spatial-draft", 100, SIZE);
    finish(&mut w);
    save_modify_sample(&w, "spatial-draft")?;
    let doc = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert!(doc.parts[0].volume < 7999.);
    Ok(())
}

#[test]
fn bounded_patch_mouse() -> Result<()> {
    let mut w = scene("replace_face", 1)?;
    let mut tool = model3::Op::new("box", None);
    tool.args = serde_json::json!({"corner":[-8.,10.,-5.],"length":28.,"width":23.,"height":25.});
    let mut spec = Profile {
        base: Some(tool),
        model_id: 2,
        ..Default::default()
    };
    let base = spec.make()?;
    let edge = (0..base.local().edges.len())
        .filter_map(|i| crate::editor::detail::EdgeKey::from(base.local(), i).ok())
        .find(|e| {
            e.ends
                .iter()
                .all(|p| (p[0] - 20.).abs() < 1e-6 && (p[1] - 10.).abs() < 1e-6)
        })
        .unwrap();
    spec.details.push(crate::editor::Detail {
        id: 1,
        after: 0,
        disabled: false,
        expressions: Default::default(),
        kind: crate::editor::detail::Kind::Finish {
            round: true,
            size: 3.,
            edges: vec![edge],
            options: Default::default(),
        },
    });
    let p = spec.make()?;
    w.editor.doc.parts.push(std::rc::Rc::new(p));
    w.editor.go_home();
    w.frame(vec![]);
    click(&mut w, [33., 0., 5.]);
    tap(&mut w, "Составная поверхность");
    click(&mut w, [6., 10., 16.]);
    tap(&mut w, "Добавить грани");
    click(&mut w, [19.12132, 10.87868, 15.]);
    click(&mut w, [20., 17., 15.]);
    tap(&mut w, "Готово");
    w.frame(vec![]);
    w.save_frame("patches", 100, SIZE);
    finish(&mut w);
    save_modify_sample(&w, "patches")?;
    let doc = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert!((doc.parts[0].volume - 2000. + 90. * (1. - std::f64::consts::PI / 4.)).abs() < 0.001);
    assert!(doc.parts[0].step()?.contains("CYLINDRICAL_SURFACE"));
    Ok(())
}

#[test]
fn tapered_cap_mouse() -> Result<()> {
    let mut w = scene("fillet", 1)?;
    let mut base = model3::Op::new("box", None);
    base.args["height"] = serde_json::json!(25.);
    let mut draft = model3::Op::new("draft", None);
    draft.args = serde_json::json!({"neutral":"YZ","angle":6.,"faces":[[20,0,9]]});
    let mut p = Profile {
        base: Some(base),
        model_id: 1,
        ..Default::default()
    };
    p.details.push(crate::editor::Detail {
        id: 1,
        after: 0,
        disabled: false,
        expressions: Default::default(),
        kind: Kind::Model(draft),
    });
    w.editor.doc.parts[0] = std::rc::Rc::new(p.make()?);
    w.editor.go_home();
    w.frame(vec![]);
    tap(&mut w, "Полное скругление");
    click(&mut w, [20., 10., 25.]);
    w.frame(vec![]);
    w.save_frame("tapered-cap", 100, SIZE);
    finish(&mut w);
    save_modify_sample(&w, "tapered-cap")?;
    let doc = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert!(doc.parts[0].step()?.contains("CONICAL_SURFACE"));
    Ok(())
}

mod patterns;
