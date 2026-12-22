use super::*;
fn setup_tool(key: &'static str) -> Result<Workbench> {
    let mut w = Workbench::new(1, 100, [1680, 1000]);
    w.editor.draft = None;
    w.editor.picking_plane = false;
    w.editor.navigate(WorkspaceMode::Model);
    w.editor.doc = Editor::test_manipulator()?;
    w.editor.path = "Манипулятор.sldrcad".into();
    w.editor.go_home();
    w.editor.clear_model_selection();
    w.editor.solid_action(key);
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    Ok(w)
}
pub(super) fn at(w: &Workbench, q: [f32; 3]) -> Pos2 {
    let r = w.editor.nav.scene_frame.unwrap().0;
    let [x, y, _] = w.editor.scene_projection(r).unwrap().point(q);
    r.min + vec2(x, y)
}
pub(super) fn drag_handle(w: &mut Workbench, a: Pos2, b: Pos2) {
    w.frame(vec![Event::PointerMoved(a)]);
    w.frame(vec![Event::PointerButton {
        pos: a,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    }]);
    for i in 1..=4 {
        w.frame(vec![Event::PointerMoved(a + (b - a) * i as f32 / 4.)]);
    }
    w.frame(vec![Event::PointerButton {
        pos: b,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    }]);
    w.frame(vec![]);
}
pub(super) fn apply(w: &mut Workbench) {
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Применить"));
}
#[test]
fn construction_offset_mouse_reedit_undo() -> Result<()> {
    let mut w = setup_tool("plane.offset")?;
    let q = [-44., -65., 553.];
    let a = at(&w, q);
    let dir = (at(&w, [-44., -75., 553.]) - a).normalized();
    w.click(a);
    w.save_frame("construct-distance", 100, [1680, 1000]);
    let camera = w.editor.camera;
    drag_handle(&mut w, a + dir * 40., a + dir * 80.);
    assert_eq!(camera, w.editor.camera);
    w.save_frame("construct-offset", 100, [1680, 1000]);
    apply(&mut w);
    assert_eq!(
        w.editor.doc.views.active_datums(),
        1,
        "{}",
        w.editor.test_error()
    );
    let f = w.editor.doc.last_plane_patch().unwrap();
    assert!(f[3][1] < -65. - 2., "{f:?}");
    w.editor.edit_tree_datum(0);
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let out = w.frame(vec![]);
    let row = w.visible(&out, "Расстояние");
    let edit = pos2(w.screen.right() - 145., row.y);
    w.click(edit);
    w.key(Key::A, true);
    w.frame(vec![Event::Text("-12,5".into())]);
    w.frame(vec![]);
    w.save_frame("construct-edit", 100, [1680, 1000]);
    apply(&mut w);
    assert_eq!(w.editor.doc.views.active_datums(), 1);
    let edited = w.editor.doc.last_plane_patch().unwrap();
    assert!((edited[3][1] + 52.5).abs() < 0.01, "{edited:?}");
    w.editor.travel(false);
    assert_eq!(w.editor.doc.last_plane_patch().unwrap(), f);
    Ok(())
}
#[test]
fn construction_angle_and_path_drag() -> Result<()> {
    for key in ["plane.at_angle", "point.along_path"] {
        let mut w = setup_tool(key)?;
        w.click(at(&w, [-44., -65., 553.]));
        apply(&mut w);
        assert!(
            w.editor.direct_datum(),
            "Click inside the face must not pick an edge"
        );
        w.click(at(&w, [-44., -65., 496.]));
        let o = at(&w, [-44., -65., 496.]);
        let dir = (at(&w, [45., -65., 496.]) - o).normalized();
        let angle = key == "plane.at_angle";
        if angle {
            drag_handle(
                &mut w,
                o + Vec2::angled(-0.4) * 57.,
                o + Vec2::angled(-1.5) * 57.,
            );
        } else {
            // The B-rep curve may run in either direction.
            drag_handle(&mut w, o + dir * 40., o + dir * 53.);
            drag_handle(&mut w, o - dir * 40., o - dir * 53.);
        }
        w.save_frame(
            if angle {
                "construct-angle"
            } else {
                "construct-path"
            },
            100,
            [1680, 1000],
        );
        apply(&mut w);
        assert_eq!(
            w.editor.doc.views.active_datums(),
            1,
            "{key} · {}",
            w.editor.test_error()
        );
        let (_, v) = w.editor.doc.views.datum_definition(0).unwrap();
        let value = v["_controls"]["value"].as_f64().unwrap();
        if angle {
            assert!((value - 35.).abs() > 10., "{v}");
        } else {
            assert!((value - 0.5).abs() > 0.01, "{v}");
        }
    }
    Ok(())
}
#[test]
fn construction_select_planes_on_empty_document() -> Result<()> {
    let mut w = setup_tool("axis.two_planes")?;
    w.editor.stop_direct();
    w.editor.doc = Document::default();
    w.editor.solid_action("axis.two_planes");
    for _ in 0..3 {
        w.frame(vec![]);
    }
    for name in ["XY", "YZ"] {
        let out = w.frame(vec![]);
        let button = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == name => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap();
        w.click(button);
    }
    apply(&mut w);
    assert_eq!(
        w.editor.doc.views.active_datums(),
        1,
        "{}",
        w.editor.test_error()
    );
    Ok(())
}
