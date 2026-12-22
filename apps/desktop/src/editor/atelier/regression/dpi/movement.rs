//! Real pointer gestures on the sketch Move/Copy panel and its canvas grips.
use super::modify::{button, drag, tap};
use super::*;

const TITLE: &str = "Переместить / копировать";

fn panel(w: &Workbench) -> Rect {
    w.ctx
        .memory(|m| m.area_rect(Id::new(("sketch-modify", TITLE))))
        .unwrap()
}

fn sketch(pct: u32, size: [u32; 2]) -> Workbench {
    let mut w = empty_sketch_panel();
    w.pp = pct as f32 / 100.;
    w.screen = Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32) / w.pp);
    add(
        w.editor.draft.as_mut().unwrap(),
        "rectangle.two_point",
        json!({"p0":[-78.,-31.],"p1":[-24.,5.]}),
    );
    w.editor.draft.as_mut().unwrap().zoom = 4.;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w
}

fn start(w: &mut Workbench) {
    w.key(Key::M, false);
    for _ in 0..3 {
        w.frame(vec![]);
    }
    assert_eq!(w.a().tool, "move");
    let out = w.frame(vec![]);
    for label in [TITLE, "Объекты", "Центр", "Создать копию", "Отмена"]
    {
        w.visible(&out, label);
    }
}

fn double(w: &mut Workbench, p: Pos2) {
    w.frame(vec![Event::PointerMoved(p)]);
    for _ in 0..2 {
        w.frame(vec![button(p, true)]);
        w.frame(vec![button(p, false)]);
    }
    w.frame(vec![]);
}

fn ring(w: &mut Workbench) {
    double(w, w.point(-48., 5.));
    assert_eq!(w.a().picks.len(), 4, "{}x {:?}", w.pp, w.a().picks);
    assert_eq!(w.a().move_center(), Some([-51., -13.]));
}

fn turn(w: &mut Workbench, degrees: f32, capture: bool) {
    let h = w.a().size_handles()[2];
    let center = w.a().size_handles()[0] - vec2(80., 0.);
    // Start on the band itself, well away from its midpoint knob.
    let radius = h.distance(center);
    let at = |a: f32| center + Vec2::angled(-(22. + a).to_radians()) * radius;
    let p = at(0.);
    let before = w.a().initial_size("turn");
    w.frame(vec![Event::PointerMoved(p), button(p, true)]);
    for j in 1..=12 {
        w.frame(vec![Event::PointerMoved(at(degrees * j as f32 / 12.))]);
    }
    if capture {
        w.save_frame("rotation", 100, [1440, 900]);
    }
    w.frame(vec![button(at(degrees), false)]);
    assert!(
        (w.a().initial_size("turn") - before - degrees as f64).abs() < 0.01,
        "angle {} instead of {} at {p:?}",
        w.a().initial_size("turn"),
        degrees
    );
    assert_eq!(w.b().ops.len(), 1);
}

fn commit(w: &mut Workbench, copy: bool) {
    let (op, preview) = w.a().change_preview.as_ref().unwrap();
    let op = op.clone();
    let lines = preview
        .as_ref()
        .unwrap()
        .added
        .iter()
        .map(|l| (l.id.clone(), l.path.clone()))
        .collect::<Vec<_>>();
    assert_eq!(op.1["copy"], copy);
    assert_eq!(lines.len(), 4);
    if copy {
        tap(w, "ОК")
    } else {
        w.key(Key::Enter, false)
    }
    assert_eq!(w.a().tool, "@select", "{}", w.a().report);
    assert_eq!(w.b().ops.len(), 2);
    assert_eq!(w.b().ops.last(), Some(&op));
    for (id, path) in lines {
        assert_eq!(
            w.a().scene.lines.iter().find(|l| l.id == id).unwrap().path,
            path
        );
    }
    assert_eq!(w.a().scene.lines.len(), if copy { 8 } else { 4 });
    w.b().validate().unwrap();
    w.key(Key::Z, true);
    assert_eq!(w.b().ops.len(), 1);
    assert_eq!(w.a().scene.lines.len(), 4);
    w.key(Key::Y, true);
    assert_eq!(w.b().ops.last(), Some(&op));
    w.b().validate().unwrap();
}

#[test]
fn signed_axes_arc_and_undo() {
    let mut w = sketch(100, [1440, 900]);
    start(&mut w);
    ring(&mut w);
    assert!(w.a().change_preview.is_none());
    w.save_frame("selection", 100, [1440, 900]);
    drag(&mut w, 0, 23.);
    assert_eq!(w.a().initial_size("dy"), 0.);
    drag(&mut w, 1, 29.);
    assert_eq!(w.a().initial_size("dx"), 23.);
    turn(&mut w, 35., true);
    let v = w.a().args().unwrap();
    assert_eq!(v["center"], json!([-51., -13.]));
    assert_eq!(v["translate"], json!([23., 29.]));
    w.save_frame("translated", 100, [1440, 900]);
    commit(&mut w, false);
    let expected = [
        -28. - 27. * 35_f64.to_radians().cos() + 18. * 35_f64.to_radians().sin(),
        16. - 27. * 35_f64.to_radians().sin() - 18. * 35_f64.to_radians().cos(),
    ];
    assert!(
        w.a()
            .scene
            .points
            .iter()
            .any(|p| dist(p.1, expected) < 1e-5)
    );
}

#[test]
fn preselection_and_copy_about_corner() {
    let mut w = sketch(100, [1440, 900]);
    w.editor.draft.as_mut().unwrap().zoom = 3.;
    w.frame(vec![]);
    ring(&mut w);
    start(&mut w);
    assert_eq!(w.a().picks.len(), 4);
    tap(&mut w, "Центр");
    assert!(w.a().picking_pivot);
    w.click(w.point(-78., 5.));
    assert_eq!(w.a().move_center(), Some([-78., 5.]));
    assert_eq!(w.a().picks.len(), 4);
    tap(&mut w, "Создать копию");
    assert!(w.a().copy);
    drag(&mut w, 0, 12.);
    drag(&mut w, 1, 66.);
    turn(&mut w, -30., false);
    w.save_frame("copy", 100, [1440, 900]);
    commit(&mut w, true);
    assert!(
        w.a()
            .scene
            .points
            .iter()
            .any(|p| dist(p.1, [-78., 5.]) < 1e-5)
    );
    assert!(
        w.a()
            .scene
            .points
            .iter()
            .any(|p| dist(p.1, [-66., 71.]) < 1e-5)
    );
}

#[test]
fn continuous_arc_clear_and_cancel() {
    let mut w = sketch(100, [1440, 900]);
    start(&mut w);
    w.click(w.point(-52., 5.));
    assert_eq!(w.a().picks.len(), 1);
    ring(&mut w);
    turn(&mut w, -240., false);
    turn(&mut w, 280., false);
    drag(&mut w, 0, -12.);
    drag(&mut w, 1, -8.);
    let out = w.frame(vec![]);
    let row = w.visible(&out, "Объекты");
    w.click(pos2(panel(&w).right() - 20., row.y));
    assert!(w.a().picks.is_empty());
    assert!(w.a().size_handles().is_empty());
    assert!(w.a().change_preview.is_none());
    ring(&mut w);
    tap(&mut w, "Отмена");
    assert_eq!(w.a().tool, "@select");
    assert_eq!(w.b().ops.len(), 1);
}

#[test]
fn move_on_scaled_canvas() {
    for (pct, size) in SCALES {
        let mut w = sketch(pct, size);
        w.editor.draft.as_mut().unwrap().zoom = if pct == 100 { 4. } else { 2.25 };
        w.frame(vec![]);
        start(&mut w);
        ring(&mut w);
        drag(&mut w, 0, 8.);
        drag(&mut w, 1, 12.);
        turn(&mut w, 15., false);
        w.save_frame("scale", pct, size);
        let window = panel(&w);
        for r in &w.a().entry.boxes {
            assert!(
                w.screen.contains_rect(*r) && !window.intersects(*r),
                "{pct}: {r:?} {window:?}"
            );
        }
        for h in w.a().size_handles() {
            assert!(
                w.screen.contains(h) && !window.contains(h),
                "{pct}: {h:?} {window:?}"
            );
            assert!(w.a().entry.boxes.iter().all(|r| !r.contains(h)));
        }
        w.key(Key::Escape, false);
        assert_eq!(w.a().tool, "@select");
        assert_eq!(w.b().ops.len(), 1);
    }
}

#[test]
fn double_click_through_new_arrow_and_no_empty_copy() {
    let mut w = sketch(100, [1440, 900]);
    start(&mut w);
    // At 4 px/mm the second click is directly on the freshly drawn X arrow.
    let p = w.point(-31., 5.);
    double(&mut w, p);
    assert_eq!(w.a().picks.len(), 4);
    tap(&mut w, "Создать копию");
    w.key(Key::Enter, false);
    assert_eq!(w.b().ops.len(), 1);
    assert_eq!(w.a().tool, "move");
    tap(&mut w, "Центр");
    w.click(w.point(-78., 5.));
    assert!(w.a().move_pivot.is_some());
    let out = w.frame(vec![]);
    let row = w.visible(&out, "Центр");
    w.click(pos2(panel(&w).right() - 20., row.y));
    assert_eq!(w.a().move_center(), Some([-51., -13.]));
    assert_eq!(w.a().picks.len(), 4);
    w.key(Key::Escape, false);
    assert_eq!(w.b().ops.len(), 1);
}

#[test]
fn moving_a_point_shows_the_solved_position() {
    let mut w = empty_sketch_panel();
    add(
        w.editor.draft.as_mut().unwrap(),
        "point",
        json!({"point":[-45.,15.]}),
    );
    start(&mut w);
    w.click(w.point(-45., 15.));
    assert_eq!(w.a().picks.len(), 1);
    drag(&mut w, 0, 9.);
    let delta = w.a().change_preview.as_ref().unwrap().1.as_ref().unwrap();
    assert!(
        delta
            .moved_points
            .iter()
            .any(|&p| dist(p, [-36., 15.]) < 1e-5)
    );
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "@select");
    assert!(
        w.a()
            .scene
            .points
            .iter()
            .any(|p| dist(p.1, [-36., 15.]) < 1e-5)
    );
}

#[test]
fn dialog_edit_tab_enter_and_bad_expression() {
    let mut w = sketch(100, [1440, 900]);
    start(&mut w);
    ring(&mut w);
    let out = w.frame(vec![]);
    let window = panel(&w);
    let label = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if window.contains(t.pos) && t.galley.text() == "Сдвиг X, мм" => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).center())
            }
            _ => None,
        })
        .unwrap();
    w.click(label + vec2(110., 0.));
    assert!(w.ctx.wants_keyboard_input());
    w.frame(vec![Event::Text("18+2".into())]);
    w.key(Key::Tab, false);
    assert_eq!(w.a().entry.active, 1);
    w.frame(vec![Event::Text("-5,5".into())]);
    w.key(Key::Tab, false);
    w.frame(vec![Event::Text("3+".into())]);
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "move");
    assert_eq!(w.b().ops.len(), 1);
    w.key(Key::A, true);
    w.frame(vec![Event::Text("20".into())]);
    assert_eq!(w.a().args().unwrap()["translate"], json!([20., -5.5]));
    commit(&mut w, false);
}
