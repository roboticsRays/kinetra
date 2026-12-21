//! Opt-in timings for interactive editor frames, without screenshot capture or vsync.
use super::*;

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}
fn measure(
    w: &mut Workbench,
    label: &str,
    mut input: impl FnMut(&mut Workbench, f32) -> Vec<Event>,
) {
    let mut times = Vec::new();
    for i in 1..=22 {
        let events = input(w, i as f32);
        w.time -= 0.1 - 1. / 60.;
        let t = std::time::Instant::now();
        std::hint::black_box(w.frame(events));
        if i > 2 {
            times.push(t.elapsed().as_secs_f64() * 1000.);
        }
    }
    times.sort_by(f64::total_cmp);
    println!(
        "PERF {label} median={:.2} p95={:.2} max={:.2} ms",
        times[10], times[18], times[19]
    );
}
fn drag(w: &mut Workbench, label: &str, at: Pos2, step: Vec2) {
    w.frame(vec![Event::PointerMoved(at)]);
    w.frame(vec![button(at, true)]);
    measure(w, label, |_, i| vec![Event::PointerMoved(at + step * i)]);
    let t = std::time::Instant::now();
    w.frame(vec![button(at + step * 22., false)]);
    for _ in 0..3 {
        w.frame(vec![]);
    }
    println!(
        "PERF {label} release+3={:.2} ms",
        t.elapsed().as_secs_f64() * 1000.
    );
}
#[test]
#[ignore = "manual release timing"]
fn operations_frame_benchmark() -> Result<()> {
    let mut w = Workbench::new(3, 100, [1920, 1080]);
    let tap = |w: &mut Workbench, label: &str| {
        w.frame(vec![]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, label));
    };
    tap(&mut w, "Завершить эскиз");
    let r = w.editor.nav.scene_frame.unwrap().0;
    measure(&mut w, "idle", |_, _| vec![]);
    measure(&mut w, "hover", |_, i| {
        vec![Event::PointerMoved(r.center() + vec2(i * 2., 0.))]
    });
    let camera = w.editor.camera;
    measure(&mut w, "orbit", |w, _| {
        w.editor.camera.rotate(3., 1.);
        vec![]
    });
    w.editor.camera = camera;
    tap(&mut w, "Выдавливание");
    tap(&mut w, "Все");
    let at = w.editor.pull.as_ref().unwrap().handle_positions[0].unwrap();
    let [x, y, _] = camera.project_axes()[2];
    let dir = vec2(x, y).normalized();
    drag(&mut w, "extrude", at, -dir * 10.);
    assert_eq!(w.editor.doc.parts.len(), 1);
    w.editor.cancel_model_tool();
    w.editor.solid_action("move");
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let r = w.editor.nav.scene_frame.unwrap().0;
    let proj = w.editor.scene_projection(r).unwrap();
    let (a, b) = w.editor.doc.parts[0].world_box().unwrap();
    let [x, y, _] = proj.point(std::array::from_fn(|i| ((a[i] + b[i]) * 0.5) as f32));
    let at = r.min + vec2(x, y) + dir * 55.;
    drag(&mut w, "move", at, dir * 4.);
    tap(&mut w, "Применить");
    assert!(w.editor.model_tool.is_none());
    assert!(w.editor.doc.parts[0].world_box().unwrap().0[2] > a[2] + 0.1);
    w.editor.travel(false);
    w.editor.solid_action("shell");
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let at = w.editor.nav.scene_frame.unwrap().0.center();
    w.click(at);
    if let Some(hit) = w.editor.current_hit() {
        let r = w.editor.nav.scene_frame.unwrap().0;
        let [x, y, _] = w
            .editor
            .scene_projection(r)
            .unwrap()
            .point(hit.point.map(|q| q as f32));
        drag(&mut w, "shell", r.min + vec2(x, y - 54.), vec2(0., -2.));
    }
    w.editor.stop_direct();
    w.editor.doc = Editor::test_manipulator()?;
    w.editor.texture = None;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    measure(&mut w, "robot_idle", |_, _| vec![]);
    measure(&mut w, "robot_orbit", |w, _| {
        w.editor.camera.rotate(3., 1.);
        vec![]
    });
    Ok(())
}
