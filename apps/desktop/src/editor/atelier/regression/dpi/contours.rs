//! Mirror and closed-contour gestures through the editor surface.
use super::*;

fn pen(w: &mut Workbench) -> &mut Studio2 {
    w.editor
        .draft
        .as_mut()
        .unwrap()
        .studio
        .as_deref_mut()
        .unwrap()
}

fn sketch(k: &str) -> Workbench {
    let mut w = empty_sketch_panel();
    add(
        w.editor.draft.as_mut().unwrap(),
        "line",
        json!({"points":[[-35.,8.],[-15.,8.],[-22.,25.]],"closed":true}),
    );
    pen(&mut w).choose(k);
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}
fn double(w: &mut Workbench, pos: Pos2) {
    w.frame(vec![Event::PointerMoved(pos)]);
    for _ in 0..2 {
        w.frame(vec![button(pos, true)]);
        w.frame(vec![button(pos, false)]);
    }
    w.frame(vec![]);
}
fn select_triangle(w: &mut Workbench) {
    let p = w.point(-25., 8.);
    double(w, p);
    assert_eq!(
        w.a().picks.len(),
        3,
        "{} {:?} {} {p:?}",
        w.a().tool,
        w.a().picks,
        w.a().report
    );
}
fn tap(w: &mut Workbench, label: &str) {
    let out = w.frame(vec![]);
    w.click(w.visible(&out, label));
}
fn submit(w: &mut Workbench, k: &str) -> V {
    let n = w.b().ops.len();
    w.key(Key::Enter, false);
    assert_eq!(
        w.b().ops.len(),
        n + 1,
        "{k}: {} {:?}",
        w.a().report,
        w.a().picks
    );
    assert_eq!(w.a().tool, "@select");
    let op = w.b().ops.last().unwrap().clone();
    assert_eq!(op.0, k);
    assert_eq!(op.1["entities"].as_array().unwrap().len(), 3);
    w.b().validate().unwrap();
    w.key(Key::Z, true);
    assert_eq!(w.b().ops.len(), n);
    w.key(Key::Y, true);
    assert_eq!(w.b().ops.last(), Some(&op));
    op.1
}
#[test]
fn single_edge_and_loop() {
    for k in [
        "@select",
        "mirror",
        "pattern.circular",
        "pattern.rectangular",
        "move",
        "scale",
        "offset",
    ] {
        let mut w = sketch(k);
        w.click(w.point(-25., 8.));
        assert_eq!(w.a().picks.len(), 1, "{k}");
        select_triangle(&mut w);
        assert_eq!(w.b().ops.len(), 1);
        if k == "@select" {
            w.click(w.point(-25., 8.));
            assert_eq!(w.a().picks.len(), 1);
        }
    }
}
#[test]
fn contour_does_not_apply_the_first_click() {
    for k in [
        "line",
        "point",
        "trim",
        "extend",
        "break",
        "constraint.fix",
        "constraint.horizontal",
        "dimension",
    ] {
        let mut w = sketch(k);
        select_triangle(&mut w);
        assert_eq!(w.b().ops.len(), 1, "{k}");
    }
}
#[test]
fn separate_nested_rings_and_open_edges() {
    let mut w = sketch("@select");
    let d = w.editor.draft.as_mut().unwrap();
    add(
        d,
        "rectangle.two_point",
        json!({"p0":[-45.,-8.],"p1":[3.,39.]}),
    );
    add(
        d,
        "line",
        json!({"points":[[-35.,8.],[-42.,8.]],"id":"branch"}),
    );
    w.frame(vec![]);
    select_triangle(&mut w);
    let at = w.point(-23., 39.);
    double(&mut w, at);
    assert_eq!(w.a().picks.len(), 4);
    let at = w.point(-38.5, 8.);
    double(&mut w, at);
    assert_eq!(w.a().picks.len(), 1);
}
#[test]
fn custom_mirror_axis_and_clear() {
    let mut w = sketch("@select");
    add(
        w.editor.draft.as_mut().unwrap(),
        "line",
        json!({"points":[[12.,4.],[12.,35.]]}),
    );
    let edge = w.a().scene.lines.last().unwrap().id.clone();
    select_triangle(&mut w);
    pen(&mut w).choose("mirror");
    assert!(w.a().mirror.picking_axis);
    w.click(w.point(12., 17.));
    assert_eq!(w.a().mirror.axis.as_ref(), Some(&edge));
    w.key(Key::Delete, false);
    assert!(w.a().mirror.axis.is_none());
    assert_eq!(w.a().picks.len(), 3);
    w.click(w.point(12., 17.));
    let v = submit(&mut w, "mirror");
    assert_eq!(v["line"], edge);
}
#[test]
fn circle_reference_and_inspector_enter() {
    let mut w = sketch("@select");
    add(
        w.editor.draft.as_mut().unwrap(),
        "circle.center",
        json!({"id":"ref","center":[14.,9.],"radius":7.}),
    );
    select_triangle(&mut w);
    pen(&mut w).choose("pattern.circular");
    assert!(w.a().pattern.picking_center);
    w.click(w.point(21., 9.));
    assert_eq!(w.a().at, [14., 9.]);
    let out = w.frame(vec![]);
    // Both the inline overlay and the palette have a quantity label.
    let label = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "Количество" => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).center())
            }
            _ => None,
        })
        .max_by(|a, b| a.x.total_cmp(&b.x))
        .unwrap();
    assert!(label.x > w.screen.width() * 0.75);
    w.click(label + vec2(95., 0.));
    assert!(w.ctx.wants_keyboard_input(), "{label:?}");
    w.key(Key::A, true);
    w.frame(vec![Event::Text("5".into())]);
    assert_eq!(w.a().expression("count"), "5");
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "@select", "{}", w.a().report);
    assert_eq!(w.b().ops.len(), 3);
    let v = &w.b().ops.last().unwrap().1;
    assert_eq!(v["count"], 5);
    assert!(v["center"].is_string());
    assert_eq!(v["entities"].as_array().unwrap().len(), 3);
}
#[test]
fn rectangular_direction_and_step() {
    let mut w = sketch("pattern.rectangular");
    add(
        w.editor.draft.as_mut().unwrap(),
        "line",
        json!({"points":[[-30.,-20.],[30.,-10.]]}),
    );
    let edge = w.a().scene.lines.last().unwrap().id.clone();
    select_triangle(&mut w);
    tap(&mut w, "Направление 1");
    w.click(w.point(0., -15.));
    assert_eq!(w.a().pattern.directions[0].as_ref(), Some(&edge));
    tap(&mut w, "Шаг");
    assert!(!w.a().pattern.extent);
    pen(&mut w).pattern.symmetric[0] = true;
    let v = submit(&mut w, "pattern.rectangular");
    assert_eq!(v["direction"], edge);
    assert_eq!(v["alignment"], "center");
    assert!(v["spacing"].is_number());
    assert!(v.get("extent1").is_none());
}
#[test]
fn mirror_separate_axis() {
    let mut w = sketch("mirror");
    select_triangle(&mut w);
    w.key(Key::Enter, false);
    assert_eq!(w.a().tool, "mirror");
    tap(&mut w, "Ось зеркала");
    w.click(w.point(0., 15.));
    assert_eq!(w.a().mirror.axis.as_deref(), Some("y"));
    assert_eq!(w.a().picks.len(), 3);
    w.save_frame("mirror", 100, [1440, 900]);
    let v = submit(&mut w, "mirror");
    assert_eq!(v["line"], "y");
    assert_eq!(w.a().scene.areas.len(), 2);
}
#[test]
fn circular_center_and_quantity() {
    let mut w = sketch("pattern.circular");
    select_triangle(&mut w);
    assert!(w.a().fields().is_empty());
    tap(&mut w, "Центр оси");
    w.click(w.point(0., 0.));
    assert_eq!(w.a().pattern.center.as_deref(), Some("origin"));
    assert_eq!(w.a().fields(), &["count"]);
    w.frame(vec![Event::Text("4".into())]);
    w.save_frame("circular", 100, [1440, 900]);
    let v = submit(&mut w, "pattern.circular");
    assert_eq!(v["count"], 4);
    assert_eq!(v["center"], "origin");
    assert_eq!(w.a().scene.areas.len(), 4);
}
#[test]
fn rectangular_signed_arrows() {
    let mut w = sketch("pattern.rectangular");
    select_triangle(&mut w);
    for (i, d) in [vec2(20., 0.), vec2(0., 100.)].into_iter().enumerate() {
        let h = w.a().size_handles()[i];
        let end = h + d * w.d().zoom;
        w.frame(vec![Event::PointerMoved(h)]);
        w.frame(vec![button(h, true)]);
        w.frame(vec![Event::PointerMoved(end)]);
        w.frame(vec![button(end, false)]);
        assert_eq!(
            w.a().expression(["spacing", "spacing2"][i]),
            ["60", "-60"][i],
            "arrow {i} {h:?} {end:?}"
        );
    }
    w.save_frame("rectangular", 100, [1440, 900]);
    let v = submit(&mut w, "pattern.rectangular");
    assert_eq!(v["count"], 3);
    assert_eq!(v["count2"], 3);
    assert_eq!(v["extent1"].as_f64(), Some(60.));
    assert_eq!(v["extent2"].as_f64(), Some(60.));
    assert_eq!(v["reversed2"], true);
    assert_eq!(w.a().scene.areas.len(), 9);
}

// Coordinate datums have dedicated roles even while Objects is active.
fn datum_sketch(tool: &str) -> Workbench {
    let mut w = sketch(tool);
    w.editor.draft.as_mut().unwrap().zoom = 4.;
    w.frame(vec![]);
    w
}

fn has_corner(w: &Workbench, x: f64, y: f64) -> bool {
    w.a().scene.lines.iter().any(|l| {
        l.path
            .iter()
            .any(|&p| (p[0] - x).abs() < 1e-5 && (p[1] - y).abs() < 1e-5)
    })
}

#[test]
fn mirror_axis_direct_with_and_without_objects() {
    for (axis, first) in [("x", false), ("y", true)] {
        let mut w = datum_sketch("mirror");
        if !first {
            select_triangle(&mut w);
        }
        let p = if first {
            w.point(0., -37.)
        } else {
            w.point(62., 0.)
        };
        w.click(p);
        if first {
            select_triangle(&mut w);
        }
        assert_eq!(w.a().mirror.axis.as_deref(), Some(axis));
        w.save_frame(&format!("mirror-{axis}"), 100, [1440, 900]);
        let v = submit(&mut w, "mirror");
        assert_eq!(v["line"], axis);
        assert!(if first {
            has_corner(&w, 35., 8.)
        } else {
            has_corner(&w, -35., -8.)
        });
        assert_eq!(w.a().scene.lines.len(), 6);
    }
}

#[test]
fn direct_origin_even_with_snap_disabled() {
    for first in [true, false] {
        let mut w = datum_sketch("pattern.circular");
        if !first {
            select_triangle(&mut w);
        }
        pen(&mut w).magnet = false;
        pen(&mut w).filters[0] = false;
        w.click(w.point(1., -1.));
        assert_eq!(w.a().pattern.center.as_deref(), Some("origin"));
        assert_eq!(w.a().at, [0., 0.]);
        if first {
            select_triangle(&mut w);
        }
        w.frame(vec![Event::Text("4".into())]);
        if !first {
            w.save_frame("circular-origin", 100, [1440, 900]);
        }
        let v = submit(&mut w, "pattern.circular");
        assert_eq!(v["center"], "origin");
        assert_eq!(v["count"], 4);
        assert!(has_corner(&w, 35., -8.));
        assert_eq!(w.a().scene.lines.len(), 12);
    }
}

#[test]
fn rectangular_axes_can_be_selected_in_reverse_order() {
    let mut w = datum_sketch("pattern.rectangular");
    select_triangle(&mut w);
    w.click(w.point(0., -44.));
    w.click(w.point(67., 0.));
    assert_eq!(
        w.a().pattern.directions,
        [Some("y".into()), Some("x".into())]
    );
    pen(&mut w).set_expression("spacing", "52".into());
    pen(&mut w).set_expression("spacing2", "64".into());
    w.frame(vec![]);
    w.save_frame("rectangular-yx", 100, [1440, 900]);
    let v = submit(&mut w, "pattern.rectangular");
    assert_eq!(v["dir"], json!([0., 1.]));
    assert_eq!(v["dir2"], json!([1., 0.]));
    assert!(has_corner(&w, -35., 60.));
    assert!(has_corner(&w, 29., 8.));
    assert_eq!(w.a().scene.areas.len(), 9);
}

#[test]
fn rectangular_choose_second_axis_first_and_swap() {
    let mut w = datum_sketch("pattern.rectangular");
    select_triangle(&mut w);
    tap(&mut w, "Направление 2");
    assert!(w.a().fields().is_empty());
    w.click(w.point(54., 0.));
    let v = w.a().args().unwrap();
    assert_eq!(v["dir"], json!([0., 1.]));
    assert_eq!(v["dir2"], json!([1., 0.]));
    tap(&mut w, "Направление 1");
    w.click(w.point(0., -30.));
    tap(&mut w, "Направление 1");
    w.click(w.point(56., 0.));
    assert_eq!(
        w.a().pattern.directions,
        [Some("x".into()), Some("y".into())]
    );
    w.save_frame("rectangular-xy", 100, [1440, 900]);
    let v = submit(&mut w, "pattern.rectangular");
    assert_eq!(v["dir"], json!([1., 0.]));
    assert_eq!(v["dir2"], json!([0., 1.]));
}

#[test]
fn transform_reference_preselection_is_not_an_object() {
    for (tool, refs) in [
        ("mirror", &["y"][..]),
        ("pattern.circular", &["origin"][..]),
        ("pattern.rectangular", &["y", "x"][..]),
    ] {
        let mut w = datum_sketch("@select");
        select_triangle(&mut w);
        for id in refs {
            pen(&mut w).toggle(id.to_string());
        }
        pen(&mut w).choose(tool);
        w.frame(vec![]);
        assert_eq!(w.a().picks.len(), 3);
        let v = submit(&mut w, tool);
        match tool {
            "mirror" => assert_eq!(v["line"], "y"),
            "pattern.circular" => assert_eq!(v["center"], "origin"),
            _ => assert_eq!(v["dir2"], json!([1., 0.])),
        }
    }
}

#[test]
fn transform_datum_buttons_are_always_available() {
    for tool in ["mirror", "pattern.circular", "pattern.rectangular"] {
        let mut w = datum_sketch(tool);
        select_triangle(&mut w);
        match tool {
            "mirror" => tap(&mut w, "Ось Y"),
            "pattern.circular" => tap(&mut w, "Начало координат"),
            _ => {
                tap(&mut w, "Ось X");
                tap(&mut w, "Ось Y");
            }
        }
        let v = submit(&mut w, tool);
        match tool {
            "mirror" => assert_eq!(v["line"], "y"),
            "pattern.circular" => assert_eq!(v["center"], "origin"),
            _ => assert_eq!(v["dir2"], json!([0., 1.])),
        }
    }
}
