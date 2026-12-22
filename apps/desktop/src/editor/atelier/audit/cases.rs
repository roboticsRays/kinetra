//! Exercise the same argument builders, solver and persisted operations used by Studio2.
use super::*;
mod spatial;
mod wires;

struct Trial(Studio2, Book);
impl Trial {
    fn new() -> Self {
        Self(Studio2::new(Tool::Poly), Book::default())
    }
    fn op(&mut self, k: &str, v: V) {
        self.0
            .run(&mut self.1, vec![(k.to_owned(), v.clone())])
            .unwrap_or_else(|e| panic!("{k} {v} — {e}"));
    }
    fn tool(&mut self, k: &str, picks: &[&str], xy: &[Pt], setup: impl FnOnce(&mut Studio2)) {
        let a = &mut self.0;
        a.choose(k);
        a.picks = picks.iter().map(|s| s.to_string()).collect();
        a.xy = xy.to_vec();
        setup(a);
        let args = a.args().unwrap_or_else(|e| panic!("{k} — {e}"));
        let before = self.1.ops.len();
        a.apply(&mut self.1);
        assert!(self.1.ops.len() > before, "{k} {args} — {}", a.report);
        assert_eq!(self.1.ops.last().unwrap().0, k);
    }
    fn pick(&mut self, k: &str, picks: &[&str]) {
        self.tool(k, picks, &[], |_| {});
    }
    fn line(&mut self, points: V) -> String {
        let i = self.0.scene.lines.len();
        self.op("line", json!({"points":points,"infer":false}));
        self.id(i)
    }
    fn id(&self, i: usize) -> String {
        self.0.scene.lines[i].id.clone()
    }
    fn verify(&self) {
        let restored: Book = serde_json::from_slice(&serde_json::to_vec(&self.1).unwrap()).unwrap();
        let mut s = restored.replay().unwrap();
        let now = Scene::read(&mut s).unwrap();
        assert!(now.error.is_none(), "{:?}", now.error);
        let old = &self.0.scene;
        assert_eq!(old.lines.len(), now.lines.len());
        assert_eq!(old.points.len(), now.points.len());
        assert_eq!(old.rules.len(), now.rules.len());
        assert_eq!(old.xyz.len(), now.xyz.len());
        assert_eq!(old.dimension_roles, now.dimension_roles);
        assert_eq!(old.refs, now.refs);
        assert_eq!(old.groups, now.groups);
        for (u, v) in old.points.iter().zip(&now.points) {
            assert_eq!(u.0, v.0);
            assert!(dist(u.1, v.1) < 1e-5, "{:?} != {:?}", u.1, v.1);
        }
        for (u, v) in old.lines.iter().zip(&now.lines) {
            assert_eq!(u.id, v.id);
            assert_eq!(u.path.len(), v.path.len());
            assert!(u.path.iter().zip(&v.path).all(|(&x, &y)| dist(x, y) < 1e-5));
        }
    }
    fn constraint(&self, kind: &str) {
        let s = self.0.session.as_ref().unwrap();
        let state = s.model.state();
        let ss = state.sketch(s.active_sketch.unwrap()).unwrap();
        assert!(
            ss.sketch
                .constraints
                .iter()
                .any(|c| json!(c.kind)["type"] == kind),
            "{kind} {:?}",
            self.0.scene.rules
        );
        self.verify();
    }
}

#[test]
fn dimensions_between_different_elements() {
    for (kind, entities) in [
        ("distance_y", json!(["tip", "a.center"])),
        ("point_line_distance", json!(["tip", "edge"])),
        ("linear_diameter", json!(["tip", "edge"])),
        ("line_circle_distance", json!(["edge", "a"])),
        ("point_circle_distance", json!(["tip", "a"])),
        ("circle_circle_distance", json!(["a", "b"])),
        ("arc_length", json!(["arc"])),
    ] {
        let mut t = Trial::new();
        let line = t.line(json!([[0, 0], [40, 0]]));
        t.op("point", json!({"id":"tip","point":[4,5]}));
        for (id, x) in [("a", 12), ("b", 29)] {
            t.op("circle.center", json!({"id":id,"center":[x,14],"radius":3}));
        }
        t.op(
            "arc.center_point",
            json!({"id":"arc","center":[0,50],"start":[10,50],"end":[0,60]}),
        );
        if kind == "linear_diameter" {
            t.pick("centerline", &[&line]);
        }
        let ids = entities
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                if v == "edge" {
                    line.as_str()
                } else {
                    v.as_str().unwrap()
                }
            })
            .collect::<Vec<_>>();
        t.tool("dimension", &ids, &[], |a| {
            a.kind = match kind {
                "distance_y" | "arc_length" => kind,
                _ => "auto",
            }
            .to_owned();
            a.amount.clear();
        });
        t.constraint(kind);
    }
}

#[test]
fn orientations_and_lock() {
    for (k, c) in [
        ("horizontal_vertical", "horizontal_points"),
        ("vertical", "vertical_points"),
        ("fix", "fix"),
    ] {
        let mut t = Trial::new();
        for (id, point) in [("s", [4, 1]), ("e", [12, 2])] {
            t.op("point", json!({"id":id,"point":point}));
        }
        t.pick(&format!("constraint.{k}"), &["s", "e"]);
        t.constraint(c);
        if k == "fix" {
            t.pick("constraint.fix", &["s", "e"]);
            assert!(t.0.scene.rules.is_empty());
            t.verify();
        }
    }
}
#[test]
fn mirror_supports() {
    let mut t = Trial::new();
    let a = t.line(json!([[-10, 1], [-10, 9]]));
    let b = t.line(json!([[10, 2], [10, 14]]));
    t.tool("constraint.symmetry", &[&a, &b, "y"], &[], |a| {
        a.forms.alt = true
    });
    t.constraint("symmetric_lines");
}
#[test]
fn circle_pattern() {
    let mut t = Trial::new();
    t.op(
        "circle.center",
        json!({"id":"rim","center":[20,0],"radius":2}),
    );
    t.tool("pattern.circular", &["rim"], &[], |a| {
        a.angle = 360.;
        a.n = 4;
        a.pick_center(Some("origin"), [0.; 2]);
    });
    assert_eq!(t.0.scene.areas.len(), 4);
    t.constraint("pattern_radius");
}
#[test]
fn regular_polygon() {
    let mut t = Trial::new();
    t.op(
        "line",
        json!({"points":[[0,0],[11,1],[10,9],[-1,10]],"closed":true}),
    );
    let ids = (0..4).map(|i| t.id(i)).collect::<Vec<_>>();
    t.pick(
        "constraint.polygon",
        &ids.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let lengths =
        t.0.scene
            .lines
            .iter()
            .take(4)
            .map(|l| dist(l.path[0], l.path[1]))
            .collect::<Vec<_>>();
    assert!(lengths.iter().all(|l| (l - lengths[0]).abs() < 1e-5));
    t.verify();
}
#[test]
fn curvature_and_controls() {
    let mut t = Trial::new();
    let l = t.line(json!([[-10, 0], [0, 0]]));
    t.op(
        "spline.control_point",
        json!({"points":[format!("{l}.end"),[5,2],[10,6],[15,15]]}),
    );
    let sp = t.id(1);
    t.pick("constraint.curvature", &[&l, &sp]);
    t.constraint("smooth");
    t.pick("spline.control_polygon", &[&sp]);
    assert!(t.0.scene.lines.iter().filter(|l| l.guide).count() >= 3);
    t.verify();
}
#[test]
fn fit_spline_edits() {
    let mut t = Trial::new();
    t.op(
        "spline.fit_point",
        json!({"points":[[0,0],[5,4],[12,3],[16,8]]}),
    );
    let s = t.id(0);
    let before = t.0.scene.points.len();
    t.tool("spline.insert_point", &[&s], &[], |a| a.at = [8., 3.]);
    assert_eq!(t.0.scene.points.len(), before + 1);
    t.pick("spline.remove_point", &[&s, &format!("{s}.end")]);
    assert_eq!(t.0.scene.points.len(), before);
    t.pick("spline.handles", &[&s]);
    assert!(t.0.scene.lines.len() > 1);
    t.pick("spline.reset_handles", &[&s]);
    assert_eq!(t.0.scene.lines.len(), 1);
    let start = t.0.scene.lines[0].path[0];
    t.pick("spline.reverse", &[&s]);
    assert!(dist(start, *t.0.scene.lines[0].path.last().unwrap()) < 1e-6);
    t.verify();
}
#[test]
fn touching_curves() {
    for k in [
        "arc.tangent",
        "circle.two_tangent",
        "circle.three_tangent",
        "blend_curve",
    ] {
        let mut t = Trial::new();
        let l = t.line(json!([[0, 0], [30, 0]]));
        let m = t.line(json!([[0, 0], [0, 30]]));
        let n = t.line(json!([[30, 0], [0, 30]]));
        match k {
            "arc.tangent" => t.tool(k, &[&format!("{l}.end")], &[[35., 5.]], |_| {}),
            "circle.two_tangent" => t.tool(k, &[&l, &m], &[[5., 5.]], |a| a.amount = "5".into()),
            "circle.three_tangent" => t.tool(k, &[&l, &m, &n], &[[8., 8.]], |_| {}),
            _ => t.pick(k, &[&format!("{l}.end"), &format!("{m}.end")]),
        }
        assert_eq!(t.0.scene.lines.iter().filter(|l| !l.guide).count(), 4);
        t.verify();
    }
}
#[test]
fn grouping() {
    let mut t = Trial::new();
    t.line(json!([[0, 0], [10, 0], [15, 6]]));
    t.pick("group.make", &[&t.id(0), &t.id(1)]);
    let id = t.0.scene.groups[0].clone();
    t.tool("group.properties", &[&id], &[], |a| {
        a.text = "Profile".into()
    });
    t.pick("group.open", &[&id]);
    t.pick("group.close", &[]);
    t.verify();
    t.pick("group.ungroup", &[&id]);
    assert!(t.0.scene.groups.is_empty());
    t.verify();
}
#[test]
fn automatic() {
    for k in ["constrainer", "auto_constrain_from_datum", "auto_constrain"] {
        let mut t = Trial::new();
        let l = t.line(json!([[3, 4], [24, 4.01]]));
        if k == "constrainer" {
            t.pick(k, &[&l]);
        } else {
            t.pick(k, &[]);
        }
        assert!(!t.0.scene.rules.is_empty());
        t.verify();
    }
}
#[test]
fn joined_ends() {
    let mut t = Trial::new();
    let l = t.line(json!([[0, 0], [10, 0], [20, 0]]));
    t.pick("merge_lines", &[&l, &t.id(1)]);
    assert_eq!(t.0.scene.lines.len(), 1);
    t.verify();
}
#[test]
fn disconnected() {
    let mut t = Trial::new();
    let l = t.line(json!([[0, 0], [10, 0], [10, 10]]));
    t.op(
        "detach_point",
        json!({"curve":l,"point":format!("{l}.end"),"offset":[0,1]}),
    );
    t.op(
        "move_points",
        json!({"moves":[{"point":format!("{l}.end"),"to":[10,0]}]}),
    );
    t.pick("loose_ends.tie", &[]);
    assert!(!t.0.scene.rules.is_empty());
    t.verify();
}
#[test]
fn release_equal() {
    let mut t = Trial::new();
    let a = t.line(json!([[0, 0], [10, 0]]));
    let b = t.line(json!([[0, 5], [10, 5]]));
    t.pick("constraint.equal", &[&a, &b]);
    let before = t.0.scene.rules.len();
    t.pick("unlink_curve_group", &[&a]);
    assert_eq!(t.0.scene.rules.len() + 1, before);
    assert!(!t.0.scene.rules.iter().any(|r| r.1 == "Equal"));
    t.verify();
}
#[test]
fn cut_crossings_and_extend() {
    for k in ["extend", "break", "trim.path", "offset.break"] {
        let mut t = Trial::new();
        let l = t.line(json!([[0, 0], [10, 0]]));
        match k {
            "offset.break" => {
                t.tool("offset", &[&l], &[], |a| a.amount = "3".into());
                t.pick(k, &[&t.id(1)]);
                assert!(t.0.scene.dimension_roles.is_empty());
            }
            "extend" => {
                t.line(json!([[15, -5], [15, 5]]));
                t.tool(k, &[&l], &[], |a| a.at = [9., 0.]);
                assert!(dist(t.0.scene.lines[0].path[1], [15., 0.]) < 1e-6);
            }
            _ => {
                t.line(json!([[5, -5], [5, 5]]));
                if k == "break" {
                    t.tool(k, &[&l], &[], |a| a.at = [3., 0.]);
                    assert!(t.0.scene.lines.len() > 2);
                } else {
                    t.tool(k, &[], &[[2., -2.], [2., 2.]], |_| {});
                    assert!(t.0.scene.lines[0].path.iter().all(|p| p[0] >= 5. - 1e-6));
                }
            }
        }
        t.verify();
    }
}
#[test]
fn lettering() {
    let mut t = Trial::new();
    t.op("text", json!({"at":[0,0],"text":"A","height":5}));
    let count = t.0.scene.lines.len();
    t.tool("edit_text", &[&t.id(0)], &[], |a| a.text = "AAA".into());
    assert!(t.0.scene.lines.len() > count);
    t.verify();
}
#[test]
fn airfoil_and_bounds() {
    let mut t = Trial::new();
    t.0.query(&t.1,"drawing_bounds",&json!({"text":"<svg width='20mm' height='10mm' viewBox='0 0 20 10'><path d='M1,1 L19,9'/></svg>","format":"svg"})).unwrap();
    t.op(
        "insert_airfoil",
        json!({"text":"foil\n1 0\n0.5 0.1\n0 0\n0.5 -0.1\n1 0\n","format":"selig","chord":30}),
    );
    assert!(!t.0.scene.lines.is_empty());
    t.verify();
}
