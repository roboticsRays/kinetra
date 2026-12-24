use super::*;

#[test]
fn linkage_drag_both_handles_and_revert() -> Result<()> {
    let size = [1600, 1000];
    let mut w=Workbench::new(1,100,size);
    w.editor.load_placed_sample()?;
    w.editor.doc=Document::crank_slider()?;
    w.editor.path="Кривошип и ползун.sldrcad".into();
    w.editor.go_home();
    w.capture=std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_|Atlas::default());
    for _ in 0..3 { w.frame(vec![]); }
    for slider in [false,true] {
        let (a,b)=w.editor.linkage_handle(slider);
        w.frame(vec![Event::PointerMoved(a)]);
        w.frame(vec![button(a,PointerButton::Primary,true)]);
        w.frame(vec![Event::PointerMoved(b)]);
        assert!(w.editor.dragging_joint());
        w.frame(vec![button(b,PointerButton::Primary,false)]);
        position_buttons(&mut w,true);
        assert!(w.editor.doc.bench_coordinates()[0].abs()>1., "{}", w.editor.message);
        assert!(w.editor.doc.parts[3].spec.component.pose.t[0] < -1.);
        w.save_frame(if slider {"linkage-slide"} else {"linkage-crank"},100,size);
        let out=w.frame(vec![]);
        w.click(w.visible(&out,REVERT));
        position_buttons(&mut w,false);
        assert_eq!(w.editor.doc.bench_coordinates()[0],0.);
    }
    Ok(())
}

#[test]
fn offset_revolute_stays_under_cursor_and_escape_restores_camera() -> Result<()> {
    let mut w = Workbench::new(1, 100, [1600, 1000]);
    w.editor.load_placed_sample()?;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w.editor.joint_action("inplace");
    w.editor.choose_member(1);
    w.editor.choose_member(0);
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Вращательная пара"));
    let r = w.editor.nav.scene_frame.unwrap().0;
    let at = |w: &Workbench, point| {
        let [x, y, _] = w.editor.scene_projection(r).unwrap().point(point);
        r.min + vec2(x, y)
    };
    w.click(at(&w, [0., 0., 5.]));
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Создать соединение"));
    // At zero angle the same plate fits either hinge. Offset it so a
    // quarter turn extends the plate well outside the ring's original bounds.
    let mut spec = w.editor.doc.parts[1].spec.clone();
    let axis = [31., 0., 5.];
    spec.component.mates[0].info.mount.as_mut().unwrap().point = axis;
    w.editor.doc.parts[1] = Rc::new(w.editor.doc.parts[1].with_local_geometry(spec)?);
    let before = w.editor.camera;
    let pivot = axis.map(|x| x as f32);
    let original = at(&w, pivot);
    let support = at(&w, [-44., 0., 5.]);
    let (a, b) = w.editor.test_joint_handle(r).unwrap();
    for cancel in [true, false] {
        w.frame(vec![Event::PointerMoved(a)]);
        w.frame(vec![button(a, PointerButton::Primary, true)]);
        w.frame(vec![Event::PointerMoved(b)]);
        assert!(w.editor.dragging_joint());
        position_buttons(&mut w, true);
        assert_ne!(before, w.editor.camera);
        assert!(at(&w, pivot).distance(original) < 0.02);
        assert!(at(&w, [-44., 0., 5.]).distance(support) < 0.02);
        if cancel {
            w.key(Key::Escape, false);
        }
        w.frame(vec![button(b, PointerButton::Primary, false)]);
        position_buttons(&mut w, !cancel);
        assert_eq!(before == w.editor.camera, cancel);
        assert!(at(&w, pivot).distance(original) < 0.02);
    }
    Ok(())
}

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}
fn toggle(w: &mut Workbench, label: &str) {
    let out = w.frame(vec![]);
    let row = w.visible(&out, "Пластина");
    w.frame(vec![Event::PointerMoved(row)]);
    for down in [true, false] {
        w.frame(vec![button(row, PointerButton::Secondary, down)]);
    }
    w.frame(vec![]);
    let out = w.frame(vec![]);
    w.click(w.visible(&out, label));
}
fn begin(w: &mut Workbench, delta: Vec2) -> Pos2 {
    let r = w.editor.nav.scene_frame.unwrap().0;
    let proj = w.editor.scene_projection(r).unwrap();
    let pose = w.editor.doc.parts[1].spec.component.pose;
    let [x, y, _] = proj.point(pose.point([-12., 0., 5.]).map(|v| v as f32));
    let at = r.min + vec2(x, y);
    w.frame(vec![Event::PointerMoved(at)]);
    w.frame(vec![button(at, PointerButton::Primary, true)]);
    w.frame(vec![Event::PointerMoved(at + delta)]);
    at + delta
}

const CAPTURE: &str = "Закрепить положение";
const REVERT: &str = "Вернуть изначальное положение";

fn position_buttons(w: &mut Workbench, shown: bool) {
    let out = w.frame(vec![]);
    for label in [CAPTURE, REVERT] {
        if shown {
            assert!(w.visible(&out, label).y < 110.);
        } else {
            assert!(!out.shapes.iter().any(|s| {
                matches!(&s.shape, Shape::Text(t) if t.galley.text() == label)
            }), "{label}");
        }
    }
}

#[test]
fn assembly_position_buttons_follow_drag_capture_revert_and_history() -> Result<()> {
    let size = [1600, 1000];
    for pct in [100, 150] {
        let mut w = Workbench::new(1, pct, size);
        w.editor.load_placed_sample()?;
        w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
        for _ in 0..3 {
            w.frame(vec![]);
        }
        position_buttons(&mut w, false);
        let pose = |w: &Workbench| w.editor.doc.parts[1].spec.component.pose;
        let original = pose(&w);
        let scene = w.editor.nav.scene_frame.unwrap().0;
        let end = begin(&mut w, vec2(48., -20.));
        position_buttons(&mut w, true);
        w.frame(vec![button(end, PointerButton::Primary, false)]);
        position_buttons(&mut w, true);
        assert_eq!(scene, w.editor.nav.scene_frame.unwrap().0);
        let captured = pose(&w);
        assert!(captured != original);
        w.save_frame("position-buttons", pct, size);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, CAPTURE));
        position_buttons(&mut w, false);
        assert!(pose(&w) == captured);
        w.editor.travel(false);
        position_buttons(&mut w, true);
        w.editor.travel(true);
        position_buttons(&mut w, false);
        let end = begin(&mut w, vec2(-32., 40.));
        w.frame(vec![button(end, PointerButton::Primary, false)]);
        position_buttons(&mut w, true);
        assert!(pose(&w) != captured);
        let out = w.frame(vec![]);
        w.click(pos2(w.screen.right() - 28., w.visible(&out, CAPTURE).y));
        position_buttons(&mut w, true);
        assert!(w.editor.nav.scene_frame.unwrap().0.top() < scene.top());
        let out = w.frame(vec![]);
        w.click(w.visible(&out, REVERT));
        position_buttons(&mut w, false);
        assert!(pose(&w) == captured);
    }
    Ok(())
}

#[test]
fn assembly_ground_menu_drag_cancel_undo_and_reopen() -> Result<()> {
    let size = [1600, 1000];
    let mut w = Workbench::new(1, 100, size);
    w.editor.load_placed_sample()?;
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let pose = |w: &Workbench| w.editor.doc.parts[1].spec.component.pose;
    let original = pose(&w);
    let camera = w.editor.camera;
    toggle(&mut w, "Закрепить");
    assert!(w.editor.doc.grounded(1), "{}", w.editor.message);
    w.save_frame("grounded", 100, size);
    let frozen = File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert!(frozen.grounded(1));
    let end = begin(&mut w, vec2(90., -40.));
    w.frame(vec![button(end, PointerButton::Primary, false)]);
    position_buttons(&mut w, false);
    assert!(pose(&w) == original);
    assert!(w.editor.camera == camera);
    toggle(&mut w, "Открепить");
    assert!(!w.editor.doc.grounded(1));
    let n = w.editor.undo.len();
    let end = begin(&mut w, vec2(95., -31.));
    assert!(w.editor.assembly.placement.component.is_some());
    assert!(pose(&w) == original);
    w.key(Key::Escape, false);
    w.frame(vec![button(end, PointerButton::Primary, false)]);
    position_buttons(&mut w, false);
    assert!(pose(&w) == original && w.editor.undo.len() == n);
    let end = begin(&mut w, vec2(76., 24.)) + vec2(60., 10.);
    w.frame(vec![Event::PointerMoved(end)]);
    w.save_frame("component-drag", 100, size);
    w.frame(vec![button(end, PointerButton::Primary, false)]);
    let moved = pose(&w);
    assert!(moved != original, "{}", w.editor.message);
    assert_eq!(w.editor.undo.len(), n + 1);
    let r = w.editor.nav.scene_frame.unwrap().0;
    let p = w.editor.scene_projection(r).unwrap();
    let [x, y, _] = p.point(moved.point([-12., 0., 5.]).map(|v| v as f32));
    assert!((r.min + vec2(x, y)).distance(end) < 0.1);
    assert!(w.editor.doc.parts[0].spec.component.pose == Default::default());
    let saved = File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert!(saved.parts[1].spec.component.pose == moved);
    w.editor.travel(false);
    assert!(pose(&w) == original);
    w.editor.travel(true);
    assert!(pose(&w) == moved);
    Ok(())
}
