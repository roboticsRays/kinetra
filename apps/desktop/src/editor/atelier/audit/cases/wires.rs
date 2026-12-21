use super::*;

// Use independent sketches so a previous constraint cannot silently satisfy
// the next case or turn a driving dimension into a reference dimension.
fn check(t: &Trial, kind: &str) {
    let a = &t.0;
    let s = a.session.as_ref().unwrap();
    let state = s.model.state();
    let ss = state.sketch(s.active_sketch.unwrap()).unwrap();
    assert!(ss.report.wires.as_ref().unwrap().ok);
    let c = ss
        .sketch
        .wire_constraints
        .iter()
        .find(|c| json!(c.kind)["type"] == kind)
        .unwrap_or_else(|| panic!("{kind} {:?}", a.scene.rules));
    if c.kind.is_dimension() {
        assert_eq!(a.scene.dimension_roles.get(&c.id), Some(&false));
        assert_eq!(
            a.scene.dimensions_by_param.get(c.param.as_ref().unwrap()),
            Some(&c.id)
        );
        assert!(
            a.scene
                .rules
                .iter()
                .any(|r| r.0 == c.id && r.1.contains('='))
        );
    }
    t.verify();
}

fn pair(kind: &str, cmd: &str, p1: &str, p2: &str) {
    let mut t = Trial::new();
    t.tool("line3d", &[], &[[2., 2.], [20., 4.]], |a| {
        a.z_values = vec![2., 4.]
    });
    t.tool("line3d", &[], &[[4., 6.], [17., 13.]], |a| {
        a.z_values = vec![4., 7.]
    });
    let map = |s: &str| s.replace('A', &t.id(0)).replace('B', &t.id(1));
    let a = map(p1);
    let b = map(p2);
    match cmd {
        "dimension" | "distance_z" => t.tool("dimension", &[&a, &b], &[], |x| {
            x.kind = if cmd == "dimension" { "auto" } else { cmd }.into();
            x.amount.clear();
        }),
        "fix" => t.pick("constraint.fix", &[&a]),
        _ => t.pick(&format!("constraint.{cmd}"), &[&a, &b]),
    }
    check(&t, kind);
}
macro_rules! wires {
    ($($kind:ident: $cmd:literal,$a:literal,$b:literal;)*)=>{$(
        #[test]
        fn $kind(){pair(stringify!($kind),$cmd,$a,$b);}
    )*}
}
wires! {
    coincident:"coincident","A.end","B.start";
    point_on_line:"coincident","A.end","B";
    fix:"fix","A","";
    parallel:"parallel","A","B";
    perpendicular:"perpendicular","A","B";
    collinear:"collinear","A","B";
    equal:"equal","A","B";
    parallel_to_plane:"parallel","A","xy";
    perpendicular_to_plane:"perpendicular","A","yz";
    distance:"dimension","A.start","B.end";
    axis_distance:"distance_z","A.start","B.end";
    angle:"dimension","A","B";
    plane_distance:"dimension","A.end","xy";
    plane_angle:"dimension","A","xy";
}

#[test]
fn arc_and_tangent() {
    let mut t = Trial::new();
    t.tool("arc3d", &[], &[[10., 0.], [8., 6.], [0., 10.]], |a| {
        a.z_values = vec![1.; 3]
    });
    let arc = t.id(0);
    t.tool("dimension", &[&arc], &[], |a| {
        a.kind = "radius".into();
        a.amount = "10".into();
    });
    check(&t, "radius");
    t.tool("line3d", &[], &[[0., 10.], [-20., 12.]], |a| {
        a.z_values = vec![1., 2.]
    });
    t.pick("constraint.tangent", &[&t.id(1), &arc]);
    check(&t, "tangent");
}
#[test]
fn on_circle() {
    let mut t = Trial::new();
    t.op(
        "circle.center",
        json!({"id":"rim","center":[0,0],"radius":10}),
    );
    t.tool("point3d", &[], &[[9., 2.]], |a| a.z_values = vec![1.]);
    let p = t.0.scene.xyz.keys().next().unwrap().clone();
    t.pick("constraint.coincident", &[&p, "rim"]);
    check(&t, "point_on_curve");
}
#[test]
fn curve_tangent() {
    let mut t = Trial::new();
    let l = t.line(json!([[0, 25], [20, 25]]));
    t.tool(
        "spline3d.control_point",
        &[],
        &[[2., 23.], [8., 28.], [14., 34.], [20., 40.]],
        |a| a.z_values = vec![2., 4., 8., 12.],
    );
    t.pick("constraint.tangent", &[&format!("{}.start", t.id(1)), &l]);
    check(&t, "tangent_curve");
}
#[test]
fn plane_tangent() {
    let mut t = Trial::new();
    t.tool("arc3d", &[], &[[5., 5.], [10., 5.], [15., 5.]], |a| {
        a.z_values = vec![2., 7., 2.]
    });
    t.pick("constraint.tangent", &[&t.id(0), "xy"]);
    check(&t, "tangent_to_plane");
}
#[test]
fn spline() {
    let mut t = Trial::new();
    t.tool("spline3d", &[], &[[1., 1.], [2., 4.], [5., 7.]], |a| {
        a.z_values = vec![1., 3., 5.]
    });
    assert_eq!(t.0.scene.xyz.len(), 3);
    t.verify();
}
