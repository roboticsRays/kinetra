//! Exercise actual clicks on the two infinite sketch axes, including the
//! segment outside the finite helper line created internally by the solver.
use super::modify::{button, studio};
use super::*;

fn work() -> Workbench {
    let mut w = empty_sketch_panel();
    w.editor.draft.as_mut().unwrap().zoom = 4.;
    w.frame(vec![]);
    w
}

fn segment(w: &mut Workbench, a: Pt, b: Pt) {
    add(
        w.editor.draft.as_mut().unwrap(),
        "line",
        json!({"points":[a,b],"infer":false}),
    );
    w.frame(vec![]);
}

fn commit(w: &mut Workbench, from: usize) {
    w.key(Key::Enter, false);
    assert_eq!(
        w.a().tool,
        "@select",
        "{} {:?} {:?}",
        w.a().report,
        w.a().picks,
        w.a().entry.error
    );
    assert!(w.b().ops.len() > from, "{}", w.a().report);
    let restored: Book = serde_json::from_slice(&serde_json::to_vec(w.b()).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut a = Studio2::new(Tool::Poly);
    a.refresh(&restored).unwrap();
    assert_eq!(a.scene.lines.len(), w.a().scene.lines.len());
    assert_eq!(a.scene.rules.len(), w.a().scene.rules.len());
    w.key(Key::Z, true);
    assert_eq!(w.b().ops.len(), from);
    w.key(Key::Y, true);
    assert_eq!(w.b().ops, restored.ops);
}

#[test]
fn dimensions_from_either_axis() {
    for (axis, first) in [("x", true), ("y", false)] {
        let mut w = work();
        segment(&mut w, [-48., 30.], [-22., 46.]);
        w.key(Key::D, false);
        let datum = if axis == "x" {
            w.point(48., 0.)
        } else {
            w.point(0., -37.)
        };
        let corner = w.point(-48., 30.);
        if first {
            w.click(datum);
            assert!(w.a().axis_only());
            assert!(w.a().fields().is_empty());
            w.click(corner);
        } else {
            w.click(corner);
            w.click(datum);
        }
        let p = w.point(-70., -13.);
        w.frame(vec![Event::PointerMoved(p)]);
        assert_eq!(w.a().picks.len(), 2, "{axis} {:?}", w.a().picks);
        let v = w.a().entry.dimension_value.unwrap();
        assert!(!v.1);
        assert!((v.0 - if first { 30. } else { 48. }).abs() < 1e-5);
        w.save_frame(&format!("distance-{axis}"), 100, [1440, 900]);
        w.frame(vec![Event::Text("38".into())]);
        commit(&mut w, 1);
        let i = usize::from(axis == "x");
        assert!((w.a().scene.lines[0].path[0][i].abs() - 38.).abs() < 1e-5);
        assert_eq!(w.a().scene.lines.len(), 1);
        assert_eq!(w.a().scene.dimension_ids.len(), 1);
    }
}

#[test]
fn angle_to_axes_value_and_replay() {
    for (axis, first) in [("y", true), ("x", false)] {
        let mut w = work();
        segment(&mut w, [10., 8.], [52., 39.5]);
        w.key(Key::D, false);
        let datum = if first {
            w.point(0., -30.)
        } else {
            w.point(-50., 0.)
        };
        let edge = w.point(31., 23.75);
        for p in if first { [datum, edge] } else { [edge, datum] } {
            w.click(p);
        }
        assert!(w.a().axis_angle(), "{:?}", w.a().picks);
        let p = if first {
            w.point(20., 40.)
        } else {
            w.point(60., 18.)
        };
        w.frame(vec![Event::PointerMoved(p)]);
        let (measured, is_angle) = w.a().entry.dimension_value.unwrap();
        assert!(is_angle);
        assert!(
            (measured - if first { 53.130102 } else { 36.869898 }).abs() < 1e-3,
            "{axis} {measured}"
        );
        w.save_frame(&format!("angle-{axis}"), 100, [1440, 900]);
        w.frame(vec![Event::Text("30 deg".into())]);
        commit(&mut w, 1);
        let path = &w.a().scene.lines[0].path;
        let (a, b) = (path[0], path[1]);
        let i = usize::from(first);
        let actual = ((b[i] - a[i]).abs() / dist(a, b)).acos().to_degrees();
        assert!((actual - 30.).abs() < 1e-4, "{axis} {actual}");
        assert_eq!(w.a().scene.lines.len(), 1);
    }
}

#[test]
fn axis_angle_sector_tracks_mouse_for_click_and_enter() {
    for enter in [true, false] {
        let mut w = work();
        segment(&mut w, [10., 8.], [52., 39.5]);
        w.key(Key::D, false);
        w.click(w.point(31., 23.75));
        w.click(w.point(-50., 0.));
        for (x, y, expected) in [(60., 18., 36.869898), (14., 37., 143.130102)] {
            let p = w.point(x, y);
            w.frame(vec![Event::PointerMoved(p)]);
            let (deg, angle) = w.a().entry.dimension_value.unwrap();
            assert!(angle && (deg - expected).abs() < 1e-4, "{deg}");
        }
        if enter {
            w.save_frame("angle-obtuse", 100, [1440, 900]);
            commit(&mut w, 1);
        } else {
            w.click(w.point(14., 37.));
            w.b().validate().unwrap();
        }
        assert_eq!(w.b().ops[1].1["text_at"], json!([14., 37.]));
        assert!(
            w.a().scene.rules.iter().any(|r| r.1.contains("143")),
            "{:?}",
            w.a().scene.rules
        );
    }
}

#[test]
fn coincidence_and_collinearity_in_both_orders() {
    for (axis, first, line) in [
        ("x", true, false),
        ("y", false, false),
        ("x", false, true),
        ("y", true, true),
    ] {
        let mut w = work();
        segment(&mut w, [-58., 24.], [-28., 42.]);
        studio(&mut w).choose("constraint.coincident");
        w.frame(vec![]);
        let datum = if axis == "x" {
            w.point(40., 0.)
        } else {
            w.point(0., -28.)
        };
        let pick = if line {
            w.point(-43., 33.)
        } else {
            w.point(-58., 24.)
        };
        for p in if first { [datum, pick] } else { [pick, datum] } {
            w.click(p);
        }
        assert_eq!(
            w.b().ops.len(),
            2,
            "{axis} {line} {} {:?}",
            w.a().report,
            w.a().picks
        );
        assert_eq!(
            w.b().ops[1].0,
            if line {
                "constraint.collinear"
            } else {
                "constraint.coincident"
            }
        );
        let path = &w.a().scene.lines[0].path;
        let i = usize::from(axis == "x");
        assert!(path[0][i].abs() < 1e-5, "{path:?}");
        if line {
            assert!(path[1][i].abs() < 1e-5);
        }
        if first && !line {
            w.save_frame("coincident", 100, [1440, 900]);
        }
        w.b().validate().unwrap();
    }
}

#[test]
fn drawing_snaps_and_history() {
    let mut w = work();
    w.key(Key::L, false);
    w.click(w.point(-65., 1.));
    assert_eq!(w.a().xy[0], [-65., 0.]);
    let p = w.point(-1., 42.);
    w.frame(vec![Event::PointerMoved(p)]);
    assert!(
        w.a().palette.hint.contains("Ось Y"),
        "{}",
        w.a().palette.hint
    );
    w.save_frame("snap", 100, [1440, 900]);
    w.click(p);
    w.key(Key::Escape, false);
    assert_eq!(w.a().scene.lines.len(), 1, "{}", w.a().report);
    assert_eq!(w.a().scene.points.len(), 3);
    assert_eq!(
        w.a()
            .scene
            .rules
            .iter()
            .filter(|r| r.1 == "PointOnCurve")
            .count(),
        2,
        "{:?}",
        w.b().ops
    );
    assert_eq!(w.b().actions.len(), 1);
    w.b().validate().unwrap();
    w.key(Key::Z, true);
    assert!(w.b().ops.is_empty());
    w.key(Key::Y, true);
    let l = &w.a().scene.lines[0];
    assert!(l.path[0][1].abs() < 1e-6 && l.path[1][0].abs() < 1e-6);
    let p = w.point(-65., 0.);
    let q = w.point(-55., 15.);
    w.frame(vec![Event::PointerMoved(p), button(p, true)]);
    w.frame(vec![Event::PointerMoved(q)]);
    w.frame(vec![button(q, false)]);
    w.frame(vec![]);
    assert!(w.a().scene.lines[0].path[0][1].abs() < 1e-5);
}

#[test]
fn drag_point_and_move_pivot_to_axis() {
    let mut w = work();
    segment(&mut w, [-66., 25.], [-37., 43.]);
    let start = w.point(-66., 25.);
    let end = w.point(-50., 1.);
    w.frame(vec![Event::PointerMoved(start), button(start, true)]);
    w.frame(vec![Event::PointerMoved(end)]);
    w.frame(vec![button(end, false)]);
    w.frame(vec![]);
    assert!(
        w.a().scene.lines[0].path[0][1].abs() < 1e-5,
        "{}",
        w.a().report
    );
    assert!(w.a().scene.rules.iter().any(|r| r.1 == "PointOnCurve"));
    w.b().validate().unwrap();
    w.key(Key::M, false);
    studio(&mut w).picking_pivot = true;
    w.click(w.point(1., -23.));
    assert_eq!(w.a().move_pivot, Some([0., -23.]));
}

#[test]
fn measure_relative_to_axes_is_read_only() {
    let mut w = work();
    segment(&mut w, [-55., 18.], [-23., 42.]);
    let original = w.b().clone();
    w.key(Key::I, false);
    w.click(w.point(-55., 18.));
    w.click(w.point(42., 1.));
    assert_eq!(w.a().measurement_at().unwrap().label(), "18.000 мм");
    w.frame(vec![Event::PointerMoved(w.point(-42., -30.))]);
    w.save_frame("measure-distance", 100, [1440, 900]);
    w.click(w.point(-1., -28.));
    w.click(w.point(-39., 30.));
    assert_eq!(w.a().measurement_at().unwrap().label(), "53.13°");
    w.frame(vec![Event::PointerMoved(w.point(-42., -30.))]);
    w.save_frame("measure-angle", 100, [1440, 900]);
    assert!(w.b() == &original);
}

#[test]
fn parallel_line_distance_and_axis_preselection() {
    let mut w = work();
    segment(&mut w, [-68., -25.], [-19., -25.]);
    w.click(w.point(42., 0.));
    assert!(w.a().axis_only());
    w.key(Key::D, false);
    w.click(w.point(-43., -25.));
    let p = w.point(-80., -9.);
    w.frame(vec![Event::PointerMoved(p)]);
    let (mm, angular) = w.a().entry.dimension_value.unwrap();
    assert!(!angular && (mm - 25.).abs() < 1e-5);
    w.frame(vec![Event::Text("30".into())]);
    commit(&mut w, 1);
    assert!(
        w.a().scene.lines[0]
            .path
            .iter()
            .all(|p| (p[1] + 30.).abs() < 1e-5)
    );
}

#[test]
fn circle_centre_snap_and_axis_filter() {
    let mut w = work();
    studio(&mut w).choose("circle.center");
    w.click(w.point(1., 35.));
    w.click(w.point(15., 35.));
    assert_eq!(w.a().scene.lines.len(), 1, "{}", w.a().report);
    assert!(w.a().scene.rules.iter().any(|r| r.1 == "PointOnCurve"));
    assert_eq!(w.b().actions.len(), 1);
    w.b().validate().unwrap();
    w.key(Key::Escape, false);
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Привязка к осям"));
    assert!(!w.a().palette.axes);
    w.key(Key::L, false);
    w.click(w.point(-50., 1.));
    assert_eq!(w.a().xy[0], [-50., 1.]);
}

#[test]
fn snap_range_visibility_and_plane_names() {
    let mut w = work();
    studio(&mut w).choose("line");
    for zoom in [0.25, 4., 20.] {
        let a = studio(&mut w);
        assert_eq!(
            a.snap_target([150., 4. / zoom], zoom as f32).unwrap().0,
            [150., 0.]
        );
        assert!(a.snap_target([150., 14. / zoom], zoom as f32).is_none());
        assert_eq!(
            a.snap_target([0., 0.], zoom as f32).unwrap().1.as_deref(),
            Some("origin")
        );
        a.palette.axes = false;
        assert!(a.snap_target([150., 0.], zoom as f32).is_none());
        a.palette.axes = true;
        a.sketch_axes_hidden = true;
        assert!(a.snap_target([150., 0.], zoom as f32).is_none());
        a.sketch_axes_hidden = false;
    }
    w.editor.draft.as_mut().unwrap().spec.plane = 1;
    w.frame(vec![]);
    assert_eq!(w.a().snap_target([1., -23.], 4.).unwrap().2, "Ось Z");
}
