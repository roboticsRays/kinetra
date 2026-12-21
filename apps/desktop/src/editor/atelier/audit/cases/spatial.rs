use super::*;

fn reference(offset: f64) -> Trial {
    let source = Profile {
        tool: Tool::Rect,
        points: vec![[0., 0.], [40., 20.]],
        depth: 10.,
        offset,
        ..Default::default()
    }
    .make()
    .unwrap();
    Trial(
        Studio2::new(Tool::Poly),
        Book {
            reference: Some(Reference {
                source: None,
                source_id: 0,
                step: source.step().unwrap().clone().into(),
            }),
            source_ops: vec![
                (
                    "circle.center".into(),
                    json!({"id":"rim","center":[10,10],"radius":4}),
                ),
                (
                    "line".into(),
                    json!({"points":[[-5,12],[45,12]],"ids":["bar"]}),
                ),
            ],
            ..Default::default()
        },
    )
}

#[test]
fn redefine_attached_sketch_and_return() {
    let mut t = reference(-5.);
    t.op("fit_curves_to_section", json!({"body":"Base"}));
    let mut d = Draft::new(
        Profile {
            book: Some(t.1),
            tool: Tool::Poly,
            ..Default::default()
        },
        None,
    );
    d.studio_start();
    for (plane, area) in [(1, 400.), (2, 200.), (0, 800.)] {
        d.change_sketch_plane(plane);
        assert_eq!(d.spec.plane, plane);
        let a = d.studio.as_ref().unwrap();
        assert!((a.scene.areas[0] - area).abs() < 1e-5, "{}", a.report);
    }
}
#[test]
fn projected_profiles_use_both_frames() {
    for (plane, area) in [(0, 800.), (1, 400.), (2, 200.)] {
        let mut t = reference(-5.);
        t.1.reference_mount = Some(
            Profile {
                plane,
                ..Default::default()
            }
            .sketch_frame(),
        );
        t.op("fit_curves_to_section", json!({"body":"Base"}));
        assert!(
            (t.0.scene.areas[0] - area).abs() < 1e-4,
            "plane {plane} {:?}",
            t.0.scene.areas
        );
        t.verify();
        let (_, v) = t.1.extrude(PLANES[plane], 0., 3.).unwrap();
        assert!((v - area * 3.).abs() < 1e-4);
    }
    let mut t = reference(-5.);
    let mut mount = Profile::default().sketch_frame();
    mount[3] = [3., 4., 8.];
    t.1.source_mount = Some(mount);
    t.op(
        "project",
        json!({"refs":[{"sketch":"Source","curve":"rim"}]}),
    );
    assert!(
        t.0.scene
            .points
            .iter()
            .any(|q| dist(q.1, [13., 14.]) < 1e-6)
    );
    t.verify();
}
#[test]
fn lifecycle() {
    solidcraft_engine::cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
    let mut s = Box::<Session>::default();
    fn invoke(s: &mut Session, k: &str, v: V) {
        let command = format!("sketch.{k}");
        s.execute(&command, &v)
            .unwrap_or_else(|e| panic!("{k} — {e}"));
        note("session", &command);
    }
    invoke(&mut s, "auto_project", json!({"value":true}));
    invoke(&mut s, "create", json!({"name":"Datum","plane":"XY"}));
    let id = s.active_sketch.unwrap();
    execute(&mut s, "line", &json!({"points":[[2,1],[9,1]]})).unwrap();
    invoke(&mut s, "finish", json!({}));
    assert!(s.active_sketch.is_none());
    invoke(&mut s, "edit", json!({"sketch":"Datum"}));
    assert_eq!(s.active_sketch, Some(id));
    execute(&mut s, "circle.center", &json!({"center":[3,4],"radius":2})).unwrap();
    invoke(&mut s, "cancel", json!({}));
    assert_eq!(s.model.state().sketch(id).unwrap().sketch.curves.len(), 1);
    invoke(&mut s, "redefine", json!({"sketch":"Datum","plane":"XZ"}));
    invoke(&mut s, "edit", json!({"sketch":"Datum"}));
    invoke(&mut s, "finish_auto_constrain", json!({}));
    assert!(s.active_sketch.is_none());
    assert!(
        !s.model
            .state()
            .sketch(id)
            .unwrap()
            .sketch
            .constraints
            .is_empty()
    );
    invoke(&mut s, "create3d", json!({"name":"Route"}));
    execute(&mut s, "line3d", &json!({"points":[[1,2,3],[6,7,8]]})).unwrap();
    invoke(&mut s, "finish", json!({}));
}
#[test]
fn bind_to_plane_and_blend() {
    let mut t = Trial::new();
    t.tool("line3d", &[], &[[1., 2.], [10., 2.]], |a| {
        a.z_values = vec![0., 6.]
    });
    let l = t.id(0);
    t.tool("constraint.on_plane", &[&format!("{l}.start")], &[], |a| {
        a.axis = 0
    });
    t.tool(
        "spline3d.control_point",
        &[],
        &[[24., 8.], [26., 12.], [30., 17.], [35., 16.]],
        |a| a.z_values = vec![10., 12., 16., 15.],
    );
    let m = t.id(1);
    t.pick(
        "blend_curve3d",
        &[&format!("{l}.end"), &format!("{m}.start")],
    );
    assert!(t.0.scene.lines.len() >= 3);
    t.verify();
}
#[test]
fn sections() {
    for k in [
        "intersect",
        "fit_curves_to_section",
        "isoparametric_curve",
        "spun_profile",
        "include_3d",
        "project_to_surface",
        "intersection_curve",
        "replace",
    ] {
        // Surface projection keeps the first visible face along a ray.
        // Keep Source outside the body for this operation.
        let mut t = reference(if k == "project_to_surface" { 5. } else { -5. });
        let body = json!({"body":"Base"});
        let v = match k {
            "intersect" => json!({"refs":[body]}),
            "include_3d" => json!({"refs":[{"body":"Base","edge":[10,0,5]}]}),
            "project_to_surface" => {
                json!({"curves":[{"sketch":"Source","curve":"bar"}],"body":"Base","face":[10,10,5],"direction":"sketch"})
            }
            "intersection_curve" => json!({"a":body,"b":{"sketch":"Source","curve":"bar"}}),
            "spun_profile" => json!({"body":"Base","axis":"X"}),
            "isoparametric_curve" => json!({"body":"Base","face":[10,10,5],"direction":"u"}),
            "replace" => json!({"from":"Source","keep_ids":false}),
            _ => body,
        };
        t.op(k, v);
        assert!(!t.0.scene.lines.is_empty(), "{k} {}", t.0.report);
        t.verify();
    }
}
#[test]
fn repair_and_remove() {
    let mut t = reference(-5.);
    t.op("project", json!({"refs":[{"body":"Base","edge":[10,0,5]}]}));
    let link = t.0.scene.refs[0].0.clone();
    t.op(
        "repair_link",
        json!({"link":link,"ref":{"body":"Base","edge":[10,20,5]}}),
    );
    assert!(
        t.0.scene.lines[0]
            .path
            .iter()
            .all(|p| (p[1] - 20.).abs() < 1e-5)
    );
    t.verify();
    t.op("remove_link", json!({"link":link}));
    assert!(t.0.scene.refs.is_empty() && t.0.scene.lines.is_empty());
    t.verify();
}
