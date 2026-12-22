use super::*;
fn typed(k: &str, points: &[Pt], stages: &[&[(&str, &str)]]) -> (Studio2, Book) {
    let mut a = Studio2::new(Tool::Poly);
    let mut b = Book::default();
    a.refresh(&b).unwrap();
    a.choose(k);
    a.chain = false;
    a.point(&mut b, points[0]);
    for (p, fields) in points.iter().skip(1).zip(stages) {
        for (role, text) in *fields {
            assert!(a.fields().contains(role), "{k} {role}");
            a.set_expression(role, (*text).into());
        }
        a.point(&mut b, *p);
    }
    assert_eq!(b.ops.len(), 1, "{k}: {} / {}", a.report, a.entry.error);
    assert!(a.entry.extra.is_empty() && a.dims.iter().all(|d| d.is_empty()));
    let mut session = b.replay().unwrap();
    let scene = Scene::read(&mut session).unwrap();
    assert!(scene.error.is_none(), "{k}: {:?}", scene.error);
    assert_eq!(a.scene.rules.len(), scene.rules.len());
    (a, b)
}
#[test]
fn snap_at_origin_and_rebuild_from_parameter() {
    let mut a = Studio2::new(Tool::Poly);
    let mut b = Book::default();
    a.refresh(&b).unwrap();
    a.choose("rectangle.two_point");
    a.point_ref(&mut b, [0., 0.], Some("origin".into()));
    a.set_expression("width", "span = 24 mm".into());
    a.set_expression("height", "16".into());
    a.point(&mut b, [-11., 4.]);
    assert_eq!(a.scene.dimension_roles.len(), 2, "{}", a.report);
    a.run(
        &mut b,
        vec![(
            "parameters.change".into(),
            json!({"name":"span","expression":"36 mm"}),
        )],
    )
    .unwrap();
    let corner = a
        .scene
        .points
        .iter()
        .find(|q| dist(q.1, [-36., 16.]) < 1e-5)
        .expect("fixed origin")
        .0
        .clone();
    a.choose("rectangle.two_point");
    a.point_ref(&mut b, [-36., 16.], Some(corner));
    a.set_expression("width", "8".into());
    a.set_expression("height", "3".into());
    a.point(&mut b, [-44., 19.]);
    assert_eq!(a.scene.dimension_roles.len(), 4, "{}", a.report);
    a.run(
        &mut b,
        vec![(
            "parameters.change".into(),
            json!({"name":"span","expression":"40 mm"}),
        )],
    )
    .unwrap();
    let rebuilt = Scene::read(&mut b.replay().unwrap()).unwrap();
    assert!(rebuilt.points.iter().any(|q| dist(q.1, [-48., 19.]) < 1e-5));
}
#[test]
fn guide_and_creation_settings() {
    let mut a = Studio2::new(Tool::Poly);
    let mut b = Book::default();
    a.refresh(&b).unwrap();
    a.choose("construction_line.horizontal");
    for (key, value) in [("guide_length", "35"), ("along", "-5"), ("offset", "9")] {
        a.set_expression(key, value.into());
    }
    a.point(&mut b, [4., -2.]);
    assert_eq!(
        a.scene.dimension_roles.len(),
        2,
        "{} {}",
        a.report,
        a.entry.error
    );
    assert!(a.scene.lines[0].guide);
    assert!(
        a.scene.lines[0]
            .path
            .iter()
            .all(|p| (p[1] + 9.).abs() < 1e-5)
    );
    let (a, _) = typed(
        "rectangle.rounded",
        &[[0., 0.], [8., 4.]],
        &[&[("width", "32"), ("height", "12"), ("corner", "3")]],
    );
    assert_eq!(a.scene.dimension_roles.len(), 3);
    let (a, _) = typed(
        "conic",
        &[[0., 0.], [8., 4.], [16., 0.]],
        &[&[], &[("rho", "0,6")]],
    );
    assert_eq!(a.scene.lines.len(), 1);
}
#[test]
fn keyboard_geometry_replay() {
    let (a, b) = typed(
        "rectangle.two_point",
        &[[5., 4.], [5., 4.]],
        &[&[("width", "40,5"), ("height", "20")]],
    );
    assert_eq!(b.ops[0].0, "draw.dimensioned");
    assert_eq!(a.scene.dimension_roles.len(), 2);
    assert!((a.scene.areas[0] - 810.).abs() < 1e-6);
    assert!(a.scene.points.iter().any(|p| dist(p.1, [5., 4.]) < 1e-6));
    let (a, _) = typed(
        "line",
        &[[4., 3.], [20., 3.]],
        &[&[("length", "25"), ("angle", "30")]],
    );
    assert_eq!(a.scene.dimension_roles.len(), 2);
    assert!(
        a.scene
            .points
            .iter()
            .any(|p| dist(p.1, [4. + 25. * 30f64.to_radians().cos(), 15.5]) < 1e-5)
    );
    let (a, _) = typed(
        "circle.center",
        &[[0., 0.], [0., 0.]],
        &[&[("diameter", "D = 16 mm")]],
    );
    assert_eq!(a.scene.dimension_roles.len(), 1);
    assert!((a.scene.areas[0] - 64. * std::f64::consts::PI).abs() < 1e-5);
}
#[test]
fn typed_arc_uses_the_cursor_side_for_both_sweep_directions() {
    for sign in [-1., 1.] {
        for sweep in ["90", "180", "270"] {
            let (a, _) = typed(
                "arc.three_point",
                &[[0., 0.], [30., 0.], [15., sign * 12.]],
                &[&[], &[("sweep", sweep)]],
            );
            let arc = &a.scene.lines[0].path;
            assert!(
                arc[arc.len() / 2][1] * sign > 1.,
                "{sweep}° with side {sign}"
            );
            assert!(
                arc.iter().all(|p| p[1] * sign > -1e-5),
                "{sweep}° with side {sign}"
            );
            assert!(arc.iter().any(|p| dist(*p, [0., 0.]) < 1e-5));
            assert!(arc.iter().any(|p| dist(*p, [30., 0.]) < 1e-5));
        }
    }
}
#[test]
fn staged_and_partial_dimensions() {
    for k in [
        "line.midpoint",
        "rectangle.edge_center",
        "rectangle.three_point",
        "slot.center_point",
        "slot.center_to_center",
        "slot.overall",
    ] {
        let first = &[("length", "40")][..];
        let second = &[("width", "8")][..];
        let n = if k == "line.midpoint" { 1 } else { 2 };
        let (a, _) = typed(k, &[[0., 0.], [10., 3.], [1., 8.]], &[first, second][..n]);
        assert_eq!(a.scene.dimension_roles.len(), n, "{k}");
    }
    for k in ["polygon.inscribed", "polygon.circumscribed", "polygon.edge"] {
        let first = if k == "polygon.edge" {
            "length"
        } else {
            "radius"
        };
        let (a, _) = typed(
            k,
            &[[2., 2.], [12., 3.]],
            &[&[(first, "15"), ("sides", "5")]],
        );
        assert_eq!(a.scene.dimension_roles.len(), 1, "{k}");
        assert_eq!(a.scene.lines.iter().filter(|l| !l.guide).count(), 5, "{k}");
    }
    for k in ["rectangle.center", "rectangle.rounded"] {
        let (a, _) = typed(
            k,
            &[[1., 2.], [30., 22.]],
            &[&[("width", "30"), ("height", "24")]],
        );
        assert!(a.scene.dimension_roles.len() >= 2, "{k}");
    }
    for k in ["circle.two_point", "circle.three_point"] {
        let (a, _) = if k.ends_with("two_point") {
            typed(k, &[[1., 1.], [2., 8.]], &[&[("diameter", "20")]])
        } else {
            typed(
                k,
                &[[1., 1.], [8., 2.], [5., 8.]],
                &[&[], &[("diameter", "20")]],
            )
        };
        assert_eq!(a.scene.dimension_roles.len(), 1);
    }
    let (a, _) = typed(
        "ellipse",
        &[[1., 1.], [30., 1.], [1., 15.]],
        &[&[("major_radius", "20")], &[("minor_radius", "9")]],
    );
    assert_eq!(a.scene.dimension_roles.len(), 2);
    let (a, _) = typed(
        "arc.center_point",
        &[[0., 0.], [12., 0.], [12., 0.]],
        &[&[("radius", "18")], &[("sweep", "90 deg")]],
    );
    assert_eq!(a.scene.dimension_roles.len(), 2);
    let (a, _) = typed(
        "arc.three_point",
        &[[0., 0.], [10., 10.], [20., 0.]],
        &[&[], &[("sweep", "180 deg")]],
    );
    assert_eq!(a.scene.dimension_roles.len(), 1);
    let (a, _) = typed(
        "slot.arc_center",
        &[[0., 0.], [12., 0.], [2., 14.], [10., 10.]],
        &[
            &[("radius", "18")],
            &[("sweep", "90 deg")],
            &[("width", "6")],
        ],
    );
    assert_eq!(a.scene.dimension_roles.len(), 3);
    let (a, _) = typed(
        "slot.arc_three_point",
        &[[1., 1.], [31., 1.], [1., 31.], [1., 34.]],
        &[&[], &[], &[("width", "4")]],
    );
    assert_eq!(a.scene.dimension_roles.len(), 1);
}
