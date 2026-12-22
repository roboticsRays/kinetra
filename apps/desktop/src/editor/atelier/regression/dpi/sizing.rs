//! Exercise actual pointer, keyboard, palette and history code with a real solver.
use super::*;

fn studio(w: &mut Workbench) -> &mut Studio2 {
    w.editor
        .draft
        .as_mut()
        .unwrap()
        .studio
        .as_deref_mut()
        .unwrap()
}

fn step(w: &mut Workbench, k: &str, at: Pt, values: &[&str], capture: bool) {
    w.frame(vec![Event::PointerMoved(
        w.point(at[0] as f32, at[1] as f32),
    )]);
    w.frame(vec![]);
    let fields = w.a().fields();
    assert!(
        !fields.is_empty(),
        "{k} stage {:?}: {}",
        w.a().xy,
        w.a().report
    );
    assert_eq!(w.a().entry.boxes.len(), fields.len(), "{k}");
    assert_eq!(w.a().size_handles().len(), fields.len(), "{k}");
    for (i, r) in w.a().entry.boxes.iter().enumerate() {
        assert!(w.screen.contains_rect(*r), "{k} {r:?}");
        assert!(
            w.a().entry.boxes[..i]
                .iter()
                .all(|other| !other.intersects(*r)),
            "{k} {:?}",
            w.a().entry.boxes
        );
    }
    for (i, &v) in values.iter().enumerate() {
        if i > 0 {
            w.key(Key::Tab, false);
        }
        assert_eq!(w.a().entry.active, i, "{k} {fields:?}");
        if !v.is_empty() {
            w.frame(vec![Event::Text(v.into())]);
            assert_eq!(w.a().expression(fields[i]), v, "{k}");
        }
    }
    if capture {
        w.save_frame(&format!("{k}-{}", w.a().xy.len()), 100, [1440, 900]);
    }
    w.key(Key::Enter, false);
    assert!(
        w.a().entry.error.is_empty(),
        "{k} {:?} {} {}",
        w.a().xy,
        w.a().entry.error,
        w.a().report
    );
}

fn replay(w: &mut Workbench, k: &str, from: usize) {
    assert_eq!(w.a().tool, "@select", "{k} · {}", w.a().report);
    let count = w.b().ops.len();
    assert!(
        count > from,
        "{k} · {} {:?} {:?} {}",
        w.a().report,
        w.a().picks,
        w.a().xy,
        w.a().entry.error
    );
    let bytes = serde_json::to_vec(w.b()).unwrap();
    let restored: Book = serde_json::from_slice(&bytes).unwrap();
    restored.validate().unwrap_or_else(|e| panic!("{k}: {e}"));
    w.key(Key::Z, true);
    assert_eq!(w.b().ops.len(), from, "{k} undo");
    w.key(Key::Y, true);
    assert_eq!(w.b().ops.len(), count, "{k} redo");
    assert_eq!(w.b().ops, restored.ops, "{k} replay");
}

fn draw(k: &str, guide: bool, steps: &[(Pt, &[&str])]) {
    let mut w = empty_sketch_panel();
    w.editor.draft.as_mut().unwrap().snap = false;
    studio(&mut w).magnet = false;
    studio(&mut w).chain = false;
    studio(&mut w).choose(k);
    if guide {
        w.key(Key::X, false);
        assert!(w.a().guide, "{k}");
    }
    if w.a().fields().is_empty() {
        w.click(w.point(-23., -11.));
    }
    for &(p, values) in steps {
        step(&mut w, k, p, values, !guide);
    }
    if needed(k) == usize::MAX {
        w.key(Key::Enter, false);
    }
    assert!(
        !w.b().ops.is_empty(),
        "{k} {} {}",
        w.a().entry.error,
        w.a().report
    );
    if guide && k != "point" {
        assert!(
            !w.a().scene.lines.is_empty() && w.a().scene.lines.iter().all(|l| l.guide),
            "{k} does not draw construction geometry"
        );
        assert!(
            w.a().scene.areas.is_empty(),
            "{k} construction produced a profile"
        );
    }
    if !guide && k != "point" {
        assert!(
            w.a().scene.lines.iter().any(|l| !l.guide),
            "{k} missing normal geometry"
        );
    }
    replay(&mut w, k, 0);
}

macro_rules! tools {
    ($($id:ident: $key:literal, $steps:expr;)+) => {$(
        #[test] fn $id(){
            for guide in [false,true] {draw($key,guide,$steps);}
        }
    )+};
}
tools! {
    line: "line", &[([18.,14.],&["44","28"])];
    midpoint: "line.midpoint", &[([15.,12.],&["48","30"])];
    rect: "rectangle.two_point", &[([28.,19.],&["54","31"])];
    center_rect: "rectangle.center", &[([12.,16.],&["42","24"])];
    round_rect: "rectangle.rounded", &[([16.,13.],&["45","26","3"])];
    angled_rect: "rectangle.three_point", &[([15.,5.],&["38","18"]),([9.,22.],&["13"])];
    edge_rect: "rectangle.edge_center", &[([6.,5.],&["36"]),([0.,21.],&["15"])];
    circle: "circle.center", &[([2.,3.],&["38"])];
    diameter: "circle.two_point", &[([13.,-2.],&["45"])];
    three_point_circle: "circle.three_point", &[([5.,-11.],&["30","0"]),([-8.,11.],&["38"])];
    arc: "arc.center_point", &[([8.,-11.],&["27"]),([-17.,13.],&["75"])];
    three_point_arc: "arc.three_point", &[([7.,-11.],&["30","0"]),([-8.,4.],&["","180"])];
    polygon: "polygon.inscribed", &[([4.,3.],&["18","5"])];
    outside_polygon: "polygon.circumscribed", &[([4.,3.],&["17","6"])];
    edge_polygon: "polygon.edge", &[([13.,-10.],&["17","4"])];
    ellipse: "ellipse", &[([5.,-11.],&["28"]),([-23.,3.],&["14"])];
    slot: "slot.center_to_center", &[([14.,-11.],&["36"]),([1.,-5.],&["8"])];
    center_slot: "slot.center_point", &[([2.,-11.],&["32"]),([1.,-5.],&["8"])];
    overall_slot: "slot.overall", &[([13.,-11.],&["36"]),([1.,-5.],&["8"])];
    arc_slot: "slot.arc_center", &[([9.,-11.],&["32"]),([-23.,21.],&["90"]),([-23.,24.],&["6"])];
    three_point_slot: "slot.arc_three_point", &[([7.,-11.],&["30","0"]),([-8.,4.],&["","180"]),([-8.,8.],&["6"])];
    conic: "conic", &[([-7.,10.],&["24","50"]),([18.,-9.],&["0.6","16","-7"])];
    point: "point", &[([6.,11.],&["-12","9"])];
    text: "text", &[([-15.,14.],&["6","20","-16","10"])];
    fit: "spline.fit_point", &[([-3.,6.],&["24","45"]),([17.,0.],&["25","-30"])];
    controls: "spline.control_point", &[([-3.,6.],&["24","45"]),([17.,0.],&["25","-30"])];
    degree5: "spline.control_point_5", &[([-3.,6.],&["24","45"]),([17.,0.],&["25","-30"])];
    knots: "spline.control_knots", &[([-3.,6.],&["24","45"]),([17.,0.],&["25","-30"]),([30.,15.],&["22","26"])];
    tolerance: "spline.fit_tolerance", &[([-3.,6.],&["24","45"]),([17.,0.],&["25","-30"]),([30.,15.],&["22","26"])];
}

#[test]
fn tangent_inputs() {
    for k in ["arc.tangent", "circle.two_tangent", "circle.three_tangent"] {
        for guide in [false, true] {
            let mut w = empty_sketch_panel();
            let d = w.editor.draft.as_mut().unwrap();
            add(
                d,
                "line",
                json!({"points":[[-30.,-20.],[30.,-20.]],"ids":["a"]}),
            );
            add(
                d,
                "line",
                json!({"points":[[30.,-20.],[0.,32.]],"ids":["b"]}),
            );
            add(
                d,
                "line",
                json!({"points":[[0.,32.],[-30.,-20.]],"ids":["c"]}),
            );
            studio(&mut w).choose(k);
            if guide {
                w.key(Key::X, false);
            }
            w.frame(vec![]);
            if k == "arc.tangent" {
                w.click(w.point(-30., -20.));
                step(&mut w, k, [-41., 3.], &["21", "125"], !guide);
            } else {
                w.click(w.point(4., -20.));
                w.click(w.point(15., 6.));
                if k == "circle.three_tangent" {
                    w.click(w.point(-15., 6.));
                    step(&mut w, k, [0., -3.], &["0", "-3"], !guide);
                } else {
                    step(&mut w, k, [14., -10.], &["8"], !guide);
                }
            }
            assert_eq!(w.a().scene.lines.len(), 4, "{k} {}", w.a().report);
            assert_eq!(w.a().scene.lines.last().unwrap().guide, guide, "{k}");
            replay(&mut w, k, 3);
        }
    }
}

#[test]
fn modify_and_arrays() {
    for (k, v) in [
        ("fillet", &["3"][..]),
        ("chamfer.equal_distance", &["4"]),
        ("chamfer.two_distance", &["4", "3"]),
        ("chamfer.distance_angle", &["4", "45"]),
        ("offset", &["3"]),
        ("scale", &["1.2", "0", "0"]),
        ("move", &["3", "-2", "5"]),
        ("pattern.circular", &["4"]),
        ("pattern.rectangular", &["22", "16", "3", "2"]),
        ("dimension", &["31"]),
        ("point.divide", &["4"]),
        ("mirror", &[]),
    ] {
        let mut w = empty_sketch_panel();
        add(
            w.editor.draft.as_mut().unwrap(),
            "rectangle.two_point",
            json!({"p0":[8.,7.],"p1":[38.,27.]}),
        );
        studio(&mut w).choose(k);
        let ids = w
            .a()
            .scene
            .lines
            .iter()
            .map(|l| l.id.clone())
            .collect::<Vec<_>>();
        let mut picks = vec![ids[0].clone()];
        if k.starts_with("chamfer") || k == "fillet" {
            picks.push(ids[1].clone());
        }
        if k == "mirror" {
            studio(&mut w).pick_axis("x");
        } else if k == "pattern.circular" {
            studio(&mut w).pick_center(Some("origin"), [0.; 2]);
        }
        studio(&mut w).picks = picks;
        if v.is_empty() {
            w.key(Key::Enter, false);
        } else {
            step(&mut w, k, [23., 14.], v, true);
        }
        replay(&mut w, k, 1);
    }
}

#[test]
fn drag_dimensions_and_keyboard_select() {
    let mut w = empty_sketch_panel();
    w.key(Key::R, false);
    w.click(w.point(-30., -20.));
    w.frame(vec![Event::PointerMoved(w.point(30., 20.))]);
    let h = w.a().size_handles()[0];
    let end = h + vec2(w.d().zoom * 8., 0.);
    w.frame(vec![Event::PointerMoved(h)]);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    w.frame(vec![button(h, true)]);
    w.frame(vec![Event::PointerMoved(end)]);
    w.frame(vec![button(end, false)]);
    assert!(w.b().ops.is_empty());
    assert_eq!(w.a().expression("width"), "68");
    w.key(Key::Tab, false);
    w.frame(vec![Event::Text("22".into())]);
    w.key(Key::Enter, false);
    assert!((w.a().scene.areas[0] - 68. * 22.).abs() < 1e-4);
    w.key(Key::Escape, false);
    w.key(Key::A, true);
    assert!(
        w.a()
            .scene
            .lines
            .iter()
            .all(|l| w.a().picks.contains(&l.id))
    );
    w.key(Key::X, false);
    assert!(w.a().scene.lines.iter().all(|l| l.guide));
    replay(&mut w, "X", 1);
}

#[test]
fn spatial_steps() {
    for k in [
        "point3d",
        "line3d",
        "arc3d",
        "spline3d",
        "spline3d.control_point",
        "brush_3d",
    ] {
        let mut w = empty_sketch_panel();
        studio(&mut w).choose(k);
        let points = [["10", "10", "3"], ["20", "23", "5"], ["30", "10", "9"]];
        for xyz in points.iter().take(needed(k).min(3)) {
            step(&mut w, k, [0., 0.], xyz, false);
        }
        if needed(k) == usize::MAX {
            w.key(Key::Enter, false);
        }
        assert!(!w.b().ops.is_empty(), "{k} {}", w.a().report);
        let (_, v) = w.b().ops.last().unwrap();
        let start = match k {
            "point3d" => &v["point"],
            "arc3d" => &v["start"],
            _ => &v["points"][0],
        };
        assert_eq!(start, &json!([10., 10., 3.]), "{k} {v}");
        replay(&mut w, k, 0);
    }
}

#[test]
fn construction_methods() {
    for (k, ids) in [
        ("construction_line", &[][..]),
        ("construction_line.horizontal", &[]),
        ("construction_line.vertical", &[]),
        ("construction_line.angle", &[]),
        ("construction_line.parallel", &["side"]),
        ("construction_line.perpendicular", &["side"]),
        ("construction_line.bisector", &["side", "wall"]),
        ("construction_line.tangent_at", &["rim"]),
        ("construction_line.tangent_external", &["rim"]),
        ("construction_line.tangent_two", &["rim", "other"]),
    ] {
        let mut w = empty_sketch_panel();
        let d = w.editor.draft.as_mut().unwrap();
        d.snap = false;
        add(
            d,
            "line",
            json!({"points":[[2,3],[32,3],[32,22]],"ids":["side","wall"]}),
        );
        add(
            d,
            "circle.center",
            json!({"center":[4,12],"radius":4,"id":"rim"}),
        );
        add(
            d,
            "circle.center",
            json!({"center":[22,16],"radius":6,"id":"other"}),
        );
        studio(&mut w).choose(k);
        studio(&mut w).picks = ids.iter().map(|s| s.to_string()).collect();
        studio(&mut w).magnet = false;
        w.frame(vec![]);
        if k == "construction_line" {
            w.click(w.point(6., 8.));
        }
        let at = if k == "construction_line.tangent_at" {
            [8., 12.]
        } else {
            [14., 6.]
        };
        let x = if w.a().fields().contains(&"x") {
            if at[0] == 8. { "8" } else { "14" }
        } else {
            "20"
        };
        step(&mut w, k, at, &[x], false);
        assert!(
            w.a().scene.lines.iter().any(|l| l.guide),
            "{k} {}",
            w.a().report
        );
        replay(&mut w, k, 3);
    }
}

#[test]
fn shortcut_and_select() {
    let mut w = empty_sketch_panel();
    for (key, cmd) in [
        (Key::R, "rectangle.two_point"),
        (Key::L, "line"),
        (Key::C, "circle.center"),
        (Key::F, "fillet"),
        (Key::T, "trim"),
        (Key::M, "move"),
        (Key::O, "offset"),
        (Key::D, "dimension"),
        (Key::P, "@project"),
        (Key::I, "@measure"),
    ] {
        w.frame(vec![
            Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                modifiers: Default::default(),
                repeat: false,
            },
            Event::Text(key.name().to_lowercase()),
            Event::Key {
                key,
                physical_key: Some(key),
                pressed: false,
                modifiers: Default::default(),
                repeat: false,
            },
        ]);
        assert_eq!(w.a().tool, cmd);
        w.key(Key::Escape, false);
        assert_eq!(w.a().tool, "@select");
    }
    w.key(Key::L, false);
    assert_eq!(w.a().tool, "line");
    w.click(w.point(-23., -10.));
    assert_eq!(w.a().xy.len(), 1);
    w.frame(vec![
        Event::Key {
            key: Key::X,
            physical_key: Some(Key::X),
            pressed: true,
            modifiers: Default::default(),
            repeat: false,
        },
        Event::Text("x".into()),
        Event::Key {
            key: Key::X,
            physical_key: Some(Key::X),
            pressed: false,
            modifiers: Default::default(),
            repeat: false,
        },
    ]);
    assert!(w.a().guide);
    assert_eq!(w.a().expression("length"), "");
    w.click(w.point(27., -10.));
    assert_eq!(
        w.a().scene.lines.len(),
        1,
        "{:?} {} {:?} {:?}",
        w.a().xy,
        w.a().report,
        w.a().entry.boxes,
        w.a().entry.raw
    );
    w.key(Key::Escape, false);
    assert_eq!(w.a().tool, "@select");
    let path = w.a().scene.lines[0].path.clone();
    let mid = [
        (path[0][0] + path[1][0]) * 0.5,
        (path[0][1] + path[1][1]) * 0.5,
    ];
    w.click(w.point(mid[0] as f32, mid[1] as f32));
    assert_eq!(w.a().picks.len(), 1, "{path:?} {}", w.a().report);
    w.key(Key::X, false);
    assert!(!w.a().scene.lines[0].guide);
    w.key(Key::Delete, false);
    assert!(w.a().scene.lines.is_empty());
    w.key(Key::Z, true);
    assert_eq!(w.a().scene.lines.len(), 1);
}

#[test]
fn drag_on_a_selected_line_updates_the_live_result_before_enter() {
    for (key, field, expected) in [(Key::D, "size", 36.), (Key::O, "distance", 8.)] {
        let mut w = empty_sketch_panel();
        add(
            w.editor.draft.as_mut().unwrap(),
            "line",
            json!({"points":[[8.,7.],[38.,7.]],"ids":["side"]}),
        );
        w.key(key, false);
        w.click(w.point(22., 7.));
        assert_eq!(w.a().picks, ["side"]);
        w.frame(vec![Event::PointerMoved(w.point(23., 26.))]);
        w.frame(vec![]);
        let h = w.a().size_handles()[0];
        let direction = if key == Key::D {
            let tips = &w.a().entry.dimension_tips;
            assert_eq!(tips.len(), 2);
            assert_eq!(h, tips[1]);
            (tips[1] - tips[0]).normalized()
        } else {
            // A positive offset is left of the horizontal edge, up on screen.
            -Vec2::Y
        };
        let end = h + direction * (w.d().zoom * 6.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        w.frame(vec![Event::PointerMoved(h), button(h, true)]);
        w.frame(vec![Event::PointerMoved(end)]);
        let current = if key == Key::D {
            w.a().entry.dimension_value.unwrap().0
        } else {
            w.a().change_preview.as_ref().unwrap().0.1["distance"]
                .as_f64()
                .unwrap()
        };
        assert!((current - expected).abs() < 0.001, "{field}: {current}");
        assert_eq!(w.b().ops.len(), 1);
        w.frame(vec![button(end, false)]);
        w.key(Key::Enter, false);
        replay(&mut w, field, 1);
    }
}

#[test]
fn rejected_size_and_backspace_keep_the_previous_edge() {
    let mut w = empty_sketch_panel();
    let k = "rectangle.three_point";
    studio(&mut w).choose(k);
    w.click(w.point(-23., -9.));
    step(&mut w, k, [15., 7.], &["38", "25"], false);
    w.key(Key::Backspace, false);
    assert_eq!(w.a().xy.len(), 1);
    assert_eq!(w.a().expression("length"), "38");
    assert_eq!(w.a().expression("angle"), "25");
    w.key(Key::Enter, false);
    w.frame(vec![Event::Text("-5".into())]);
    w.key(Key::Enter, false);
    assert!(w.b().ops.is_empty() && !w.a().entry.error.is_empty());
    w.key(Key::A, true);
    step(&mut w, k, [15., 30.], &["11"], false);
    assert!((w.a().scene.areas[0] - 418.).abs() < 1e-4);
    replay(&mut w, k, 0);
}

#[test]
fn equations_and_projection() {
    for guide in [false, true] {
        let mut w = empty_sketch_panel();
        studio(&mut w).choose("equation_curve");
        if guide {
            w.key(Key::X, false);
        }
        step(&mut w, "equation_curve", [15., 11.], &["2", "19"], !guide);
        assert_eq!(w.b().ops[0].1["end"].as_f64(), Some(19.));
        assert_eq!(w.a().scene.lines[0].guide, guide);
        replay(&mut w, "equation_curve", 0);
    }
    for k in ["@project", "@intersect"] {
        let mut w = empty_sketch_panel();
        let block = Profile {
            model_id: 1,
            tool: Tool::Rect,
            points: vec![[2., 3.], [32., 18.]],
            depth: 12.,
            ..Default::default()
        };
        w.editor.doc.parts.push(Rc::new(block.make().unwrap()));
        if k == "@project" {
            w.key(Key::P, false);
        } else {
            studio(&mut w).choose(k);
            step(&mut w, k, [20., 18.], &["3"], false);
            assert_eq!(w.a().level, 3.);
        }
        w.frame(vec![]);
        assert!(!w.a().projections.is_empty(), "{k} {}", w.a().report);
        w.key(Key::Enter, false);
        assert!(!w.a().scene.lines.is_empty(), "{k} {}", w.a().report);
        replay(&mut w, k, 0);
    }
}
