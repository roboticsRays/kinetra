//! Construction plane selection goes through the rendered egui workbench.
use super::*;

const SIZE: [u32; 2] = [1440, 900];

fn prepare(body: bool, tilted: bool) -> Result<Workbench> {
    let mut w = Workbench::new(3, 100, SIZE);
    w.editor.draft = None;
    w.editor.cancel_model_tool();
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    if !body {
        w.editor.doc = Document::default();
    }
    let (key, args) = if tilted {
        ("plane.at_angle", json!({"base":"XY","axis":"X","angle":35}))
    } else {
        ("plane.offset", json!({"base":"XY","offset":12}))
    };
    w.editor.doc = w.editor.datum_trial(key, args, None)?;
    w.editor.doc.views.tree_datum_name(0, "Опора 1")?;
    w.editor.reveal_tree_planes();
    w.editor.go_home();
    w.editor.choose_plane();
    for _ in 0..3 {
        w.frame(vec![]);
    }
    Ok(w)
}

fn label(w: &mut Workbench, tree: bool, name: &str) -> Pos2 {
    let out = w.frame(vec![]);
    let rect = w.editor.nav.scene_frame.unwrap().0;
    out.shapes
        .iter()
        .find_map(|s| {
            let Shape::Text(t) = &s.shape else {
                return None;
            };
            let p = t.galley.rect.translate(t.pos.to_vec2()).center();
            (t.galley.text() == name
                && (if tree {
                    p.x < rect.left()
                } else {
                    rect.contains(p)
                }))
            .then_some(p)
        })
        .unwrap_or_else(|| panic!("Missing plane {name}, tree={tree}"))
}

fn verify(w: &Workbench, name: &str) {
    let frame = w.editor.doc.datum_planes().find(|p| p.0 == name).unwrap().1;
    assert!(!w.editor.picking_plane, "{}", w.editor.message);
    assert_eq!(w.d().support_name.as_deref(), Some(name));
    assert_eq!(w.d().spec.mount, Some(frame));
    assert_eq!(w.d().axis_labels(), ("U", "V"));
    assert!(w.d().index.is_none() && w.d().on_face.is_none());
}

#[test]
fn canvas_without_body_and_rebuild_after_reload() -> Result<()> {
    let mut w = prepare(false, false)?;
    let pt = label(&mut w, false, "Опора 1");
    w.frame(vec![Event::PointerMoved(pt)]);
    w.save_frame("plane-label", 100, SIZE);
    w.click(pt);
    verify(&w, "Опора 1");
    add(
        w.editor.draft.as_mut().unwrap(),
        "rectangle.two_point",
        json!({"p0":[-14.,-10.],"p1":[14.,10.]}),
    );
    w.editor.finish_sketch();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
    assert_eq!(w.editor.doc.sketches.len(), 1);
    let id = w.editor.doc.sketches[0].model_id;
    assert_eq!(
        w.editor.doc.views.supports.get(&id).map(String::as_str),
        Some("Опора 1")
    );
    let data = w.editor.doc.bytes()?;
    if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&base).join("plane-example.sldrcad"), &data)?;
    }
    w.editor.doc = File::restore(serde_json::from_slice(&data)?)?;
    assert_eq!(w.editor.doc.sketches[0].sketch_frame()[3][2], 12.);
    let mut doc =
        w.editor
            .datum_trial("plane.offset", json!({"base":"XY","offset":24}), Some(0))?;
    doc.solve()?;
    w.editor.change(doc);
    assert_eq!(w.editor.doc.sketches[0].sketch_frame()[3][2], 24.);
    w.editor.travel(false);
    assert_eq!(w.editor.doc.sketches[0].sketch_frame()[3][2], 12.);
    w.editor.travel(true);
    w.editor.edit_saved_sketch(0);
    w.frame(vec![]);
    verify(&w, "Опора 1");
    assert_eq!(w.d().spec.sketch_frame()[3][2], 24.);
    Ok(())
}

#[test]
fn click_tilted_plane_and_keep_body_as_background() -> Result<()> {
    let mut w = prepare(true, true)?;
    let r = w.editor.nav.scene_frame.unwrap().0;
    let [x, y, _] = w.editor.scene_projection(r).unwrap().point([0.; 3]);
    // Pick the patch interior away from its label and from the border.
    let pt = r.min + vec2(x - 16., y - 7.);
    w.frame(vec![Event::PointerMoved(pt)]);
    w.save_frame("plane-pick", 100, SIZE);
    w.click(pt);
    verify(&w, "Опора 1");
    assert!(w.d().backdrop.is_some());
    let f = w.d().spec.sketch_frame();
    assert!((f[2][2].abs() - 35f64.to_radians().cos()).abs() < 1e-6);
    add(
        w.editor.draft.as_mut().unwrap(),
        "circle.center",
        json!({"center":[9.,9.],"radius":7.}),
    );
    w.frame(vec![]);
    w.save_frame("plane-sketch", 100, SIZE);
    w.editor.finish_sketch();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
    assert_eq!(w.editor.doc.sketches.last().unwrap().mount, Some(f));
    Ok(())
}

#[test]
fn alt_click_through_plane_to_face() -> Result<()> {
    let mut w = prepare(true, false)?;
    w.editor.camera.look([0., 0., 1.]);
    w.frame(vec![]);
    let r = w.editor.nav.scene_frame.unwrap().0;
    let [x, y, _] = w.editor.scene_projection(r).unwrap().point([0., 0., 12.]);
    let pos = r.min + vec2(x - 8., y - 8.);
    let modifiers = Modifiers {
        alt: true,
        ..Default::default()
    };
    w.frame(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        w.frame(vec![
            Event::Key {
                key: Key::F12,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            },
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            },
        ]);
    }
    w.frame(vec![]);
    assert!(w.d().on_face.is_some());
    assert!(w.d().support_name.is_none());
    Ok(())
}

#[test]
fn hidden_plane_available_in_tree_only() -> Result<()> {
    let mut w = prepare(false, true)?;
    w.editor
        .doc
        .views
        .tree
        .shown
        .insert("datum-Опора 1".into(), false);
    let p = label(&mut w, true, "Опора 1");
    let r = w.editor.nav.scene_frame.unwrap().0;
    let out = w.frame(vec![]);
    assert!(!out.shapes.iter().any(
        |s| matches!(&s.shape,Shape::Text(t) if t.galley.text()=="Опора 1" && r.contains(t.pos))
    ));
    w.click(p);
    verify(&w, "Опора 1");
    Ok(())
}

#[test]
fn overlapping_planes_are_individually_selectable() -> Result<()> {
    for name in ["Опора 1", "Опора 2"] {
        let mut w = prepare(false, false)?;
        w.editor.doc =
            w.editor
                .datum_trial("plane.offset", json!({"base":"XY","offset":14}), None)?;
        w.editor.doc.views.tree_datum_name(1, "Опора 2")?;
        w.editor.camera.look([0., 0., 1.]);
        w.frame(vec![]);
        let p = label(&mut w, false, name);
        w.click(p);
        verify(&w, name);
        assert_eq!(
            w.d().spec.sketch_frame()[3][2],
            if name == "Опора 2" { 14. } else { 12. }
        );
    }
    Ok(())
}

#[test]
fn cancel_does_not_create_a_sketch() -> Result<()> {
    let mut w = prepare(false, true)?;
    let before = w.editor.doc.bytes()?;
    w.key(Key::Escape, false);
    assert!(!w.editor.picking_plane && w.editor.draft.is_none());
    assert_eq!(w.editor.doc.bytes()?, before);
    Ok(())
}
