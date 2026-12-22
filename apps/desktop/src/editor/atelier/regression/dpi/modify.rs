//! Run the actual dialogs and drag their screen handles through egui.
use super::*;

pub(super) fn studio(w: &mut Workbench) -> &mut Studio2 {
    w.editor
        .draft
        .as_mut()
        .unwrap()
        .studio
        .as_deref_mut()
        .unwrap()
}
fn rectangle(k: &str) -> Workbench {
    let mut w = empty_sketch_panel();
    add(
        w.editor.draft.as_mut().unwrap(),
        "rectangle.two_point",
        json!({"p0":[-78.,-44.],"p1":[17.,30.]}),
    );
    studio(&mut w).choose(k);
    for _ in 0..4 {
        w.frame(vec![]);
    }
    w
}
pub(super) fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}
pub(super) fn tap(w: &mut Workbench, s: &str) {
    let out = w.frame(vec![]);
    w.click(w.visible(&out, s));
}
pub(super) fn drag(w: &mut Workbench, i: usize, delta: f64) {
    w.frame(vec![]);
    let key = w.a().fields()[i];
    let h = w.a().size_handles()[i];
    let (axis, step, embedded) = w.a().size_drag(i);
    let initial = w.a().initial_size(key);
    assert!(
        !embedded && !w.a().entry.boxes.iter().any(|r| r.contains(h)),
        "{} {key} {h:?} {:?}",
        w.a().tool,
        w.a().entry.boxes
    );
    let end = h + axis * (delta / step) as f32;
    w.frame(vec![Event::PointerMoved(h), button(h, true)]);
    w.frame(vec![Event::PointerMoved(end)]);
    let expected = initial + delta;
    let value = w.a().initial_size(key);
    assert!(
        (value - expected).abs() < 0.01,
        "{} {key} {h:?} -> {end:?} value {value} expected {expected}",
        w.a().tool
    );
    assert!(
        matches!(w.a().change_preview, Some((_, Ok(_)))),
        "{} {key} {:?}",
        w.a().tool,
        w.a()
            .change_preview
            .as_ref()
            .and_then(|p| p.1.as_ref().err())
    );
    assert_eq!(w.b().ops.len(), 1);
    w.frame(vec![button(end, false)]);
}
fn confirm(w: &mut Workbench, k: &str) -> V {
    let preview = w.a().change_preview.as_ref().unwrap().0.clone();
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "@select", "{k}: {}", w.a().report);
    assert_eq!(w.b().ops.len(), 2);
    assert_eq!(&preview, w.b().ops.last().unwrap());
    assert_eq!(preview.0, k);
    if k != "offset" {
        assert_eq!(
            w.b().resolve(&w.a().scene.profiles).unwrap(),
            [0],
            "corner selection {k}"
        );
    }
    w.b().validate().unwrap();
    w.key(Key::Z, true);
    assert_eq!(w.b().ops.len(), 1);
    w.key(Key::Y, true);
    assert_eq!(w.b().ops.last(), Some(&preview));
    preview.1
}
#[test]
fn every_corner_method_has_live_grips() {
    for k in [
        "fillet",
        "chamfer.equal_distance",
        "chamfer.two_distance",
        "chamfer.distance_angle",
    ] {
        let mut w = rectangle(k);
        w.click(w.point(-30., 30.));
        assert_eq!(w.a().picks.len(), 1, "{k}");
        assert!(w.a().fields().is_empty());
        w.click(w.point(-78., -6.));
        assert_eq!(w.a().picks.len(), 2, "{k}");
        let out = w.frame(vec![]);
        w.visible(
            &out,
            if k == "fillet" {
                "Скругление"
            } else {
                "Фаска"
            },
        );
        w.visible(&out, "Отмена");
        drag(&mut w, 0, if k == "fillet" { 26. } else { 18. });
        if w.a().fields().len() > 1 {
            drag(&mut w, 1, 7.);
        }
        w.save_frame(&format!("edit-{k}"), 100, [1440, 900]);
        confirm(&mut w, k);
        assert_eq!(w.a().scene.lines.len(), 5);
    }
}
#[test]
fn offset_flip_and_distance() {
    let mut w = rectangle("offset");
    w.click(w.point(-30., 30.));
    tap(&mut w, "Выбор цепочки");
    assert!(w.a().offset_chain);
    drag(&mut w, 0, 12.);
    tap(&mut w, "Сменить сторону");
    assert!(w.a().offset_options.flip);
    drag(&mut w, 0, 1.27);
    w.save_frame("offset-flip", 100, [1440, 900]);
    let v = confirm(&mut w, "offset");
    assert_eq!(v["flip"], true);
    assert_eq!(v["chain"], true);
    assert!((v["distance"].as_f64().unwrap() - 15.27).abs() < 0.001);
    assert_eq!(w.a().scene.areas.len(), 2);
}
#[test]
fn offset_both_sides_and_symmetry() {
    for option in ["Две стороны", "Симметрично"] {
        let mut w = rectangle("offset");
        w.click(w.point(-30., 30.));
        tap(&mut w, "Одна сторона");
        tap(&mut w, option);
        drag(&mut w, 0, 6.);
        if option == "Две стороны" {
            assert_eq!(w.a().fields().len(), 2);
            drag(&mut w, 1, 5.);
            w.save_frame("offset-two", 100, [1440, 900]);
        } else {
            assert!(w.a().symmetric_offset());
        }
        let v = confirm(&mut w, "offset");
        if option == "Две стороны" {
            assert_eq!(v["distance2"].as_f64(), Some(15.));
        } else {
            assert_eq!(v["direction"], "symmetric");
        }
        assert_eq!(w.a().scene.lines.len(), 6);
    }
}
#[test]
fn whole_loop_and_vertex() {
    for k in ["offset", "fillet", "chamfer.equal_distance"] {
        let mut w = rectangle(k);
        let at = w.point(-30., 30.);
        w.frame(vec![Event::PointerMoved(at)]);
        for _ in 0..2 {
            w.frame(vec![button(at, true)]);
            w.frame(vec![button(at, false)]);
        }
        w.frame(vec![]);
        assert_eq!(w.a().picks.len(), 4, "{k}");
        drag(&mut w, 0, 9.);
        w.save_frame(&format!("loop-{k}"), 100, [1440, 900]);
        confirm(&mut w, k);
        assert_eq!(w.a().scene.lines.len(), 8, "{k}");
    }
    let mut w = rectangle("fillet");
    w.click(w.point(-78., 30.));
    drag(&mut w, 0, 15.);
    tap(&mut w, "Отмена");
    assert_eq!(w.a().tool, "@select");
    assert_eq!(w.b().ops.len(), 1);
}
#[test]
fn edit_dialog_keyboard() {
    let mut w = rectangle("fillet");
    w.click(w.point(-78., 30.));
    let out = w.frame(vec![]);
    let panel = w
        .ctx
        .memory(|m| m.area_rect(Id::new(("sketch-modify", "Скругление"))))
        .unwrap();
    let label = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if panel.contains(t.pos) && t.galley.text() == "Радиус, мм" => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).center())
            }
            _ => None,
        })
        .unwrap();
    w.click(label + vec2(110., 0.));
    assert!(w.ctx.wants_keyboard_input());
    w.frame(vec![Event::Text("20".into())]);
    assert_eq!(w.a().expression("radius"), "20");
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "@select", "{}", w.a().report);
    assert_eq!(w.b().ops.len(), 2);
    assert_eq!(w.b().ops.last().unwrap().1["radius"].as_f64(), Some(20.));
}
#[test]
fn legacy_tools_replay_only() {
    for k in ["scale", "break", "extend"] {
        assert!(allowed(k));
        assert!(GROUPS.iter().all(|g| g.1.iter().all(|entry| entry.0 != k)));
    }
}
#[test]
fn rounding_an_inner_ring_preserves_the_surrounding_area() {
    let mut w = rectangle("@select");
    add(
        w.editor.draft.as_mut().unwrap(),
        "rectangle.two_point",
        json!({"p0":[-45.,-30.],"p1":[-15.,14.]}),
    );
    let outer = w
        .a()
        .scene
        .profiles
        .iter()
        .position(|p| p.hole_curves.len() == 1)
        .unwrap();
    {
        let d = w.editor.draft.as_mut().unwrap();
        let a = d.studio.as_deref_mut().unwrap();
        d.spec.book.as_mut().unwrap().select_region(&a.scene, outer);
        a.choose("fillet");
    }
    w.frame(vec![]);
    w.click(w.point(-45., 14.));
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "@select", "{}", w.a().report);
    let indices = w.b().resolve(&w.a().scene.profiles).unwrap();
    let ps = &w.a().scene.profiles;
    assert_eq!(indices.len(), 1);
    assert_eq!(ps[indices[0]].hole_curves.len(), 1);
    assert_eq!(ps[indices[0]].hole_curves[0].len(), 5);
}
#[test]
fn bad_offset_stays_editable() {
    let mut w = rectangle("offset");
    w.click(w.point(-30., 30.));
    w.frame(vec![Event::Text("0".into())]);
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "offset");
    assert_eq!(w.b().ops.len(), 1);
    w.key(Key::A, true);
    w.frame(vec![Event::Text("-5".into())]);
    w.frame(vec![]);
    let v = confirm(&mut w, "offset");
    assert_eq!(v["distance"].as_f64(), Some(-5.));
}
