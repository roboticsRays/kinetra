use super::*;

fn layout(w: &mut Workbench) {
    for _ in 0..3 {
        w.frame(vec![]);
    }
}
fn direction(w: &Workbench, axis: usize) -> Vec2 {
    let mut p = [20., 10., 5.];
    let a = at(w, p);
    p[axis] += 1.;
    (at(w, p) - a).normalized()
}
fn centre(w: &Workbench, pt: [f32; 3]) -> Pos2 {
    w.editor
        .nav
        .scene_frame
        .unwrap()
        .0
        .shrink(78.)
        .clamp(at(w, pt))
}
fn done(w: &mut Workbench, count: usize, label: &str) -> Result<()> {
    finish(w);
    assert!(!w.editor.body_command(), "{}", w.editor.message);
    assert_eq!(w.editor.doc.parts.len(), count);
    let bytes = w.editor.doc.bytes()?;
    let restored = crate::editor::File::restore(serde_json::from_slice(&bytes)?)?;
    assert_eq!(restored.parts.len(), count);
    for (a, b) in restored.parts.iter().zip(&w.editor.doc.parts) {
        assert!((a.volume - b.volume).abs() < 1e-5);
        for j in 0..3 {
            assert!((a.bounds(j)[0] - b.bounds(j)[0]).abs() < 1e-5);
        }
    }
    let mut rebuilt = restored;
    let owner = rebuilt
        .parts
        .iter()
        .find_map(|p| p.spec.array_link().map(|a| a.owner))
        .unwrap();
    let source = rebuilt.parts[rebuilt.row_id(owner).unwrap()]
        .spec
        .array_seed()
        .unwrap();
    let i = rebuilt.row_id(source).unwrap();
    let mut seed = rebuilt.parts[i].spec.clone();
    seed.base.as_mut().unwrap().args["height"] = serde_json::json!(33.);
    seed.component.pose.t[2] += 9.;
    let before = rebuilt.parts[i].volume;
    rebuilt.parts[i] = std::rc::Rc::new(seed.make()?);
    rebuilt.solve()?;
    assert!((before - rebuilt.parts[i].volume).abs() > 1.);
    for j in rebuilt.pattern_rows(owner) {
        let part = &rebuilt.parts[j];
        let a = part.spec.array_link().unwrap();
        let seed = &rebuilt.parts[rebuilt.row_id(part.spec.array_seed().unwrap()).unwrap()];
        assert!((seed.volume - part.volume).abs() < 1e-6);
        assert!(a.delta.compose(seed.spec.component.pose) == part.spec.component.pose);
    }
    save_modify_sample(w, label)?;
    // Reopen the operation with the saved axis/path. Applying it again
    // must keep its shape, count and identifiers, not append an array.
    let before = rebuilt
        .parts
        .iter()
        .map(|p| (p.spec.model_id, p.spec.component.pose))
        .collect::<Vec<_>>();
    let mut second = Workbench::new(1, 100, SIZE);
    let w = &mut second;
    w.editor.draft = None;
    w.editor.picking_plane = false;
    w.editor.navigate(WorkspaceMode::Model);
    w.editor.doc = rebuilt;
    w.editor.go_home();
    w.editor.edit_pattern(owner)?;
    layout(w);
    finish(w);
    assert!(!w.editor.body_command(), "{}", w.editor.message);
    assert_eq!(before.len(), w.editor.doc.parts.len());
    for ((id, pose), p) in before.into_iter().zip(&w.editor.doc.parts) {
        assert_eq!(id, p.spec.model_id);
        for k in 0..3 {
            assert!((pose.t[k] - p.spec.component.pose.t[k]).abs() < 1e-6);
        }
    }
    Ok(())
}
#[test]
fn pattern_rectangular_two_handles_and_quantity() -> Result<()> {
    let mut w = scene("array", 1)?;
    click(&mut w, [18., 10., 10.]);
    assert_eq!(w.editor.selected_bodies(), vec![0]);
    click(&mut w, [22., 0., 10.]);
    layout(&mut w);
    w.save_frame("pattern-first", 100, SIZE);
    let out = w.frame(vec![]);
    let count = w.visible(&out, "×3");
    let c = centre(&w, [20., 10., 5.]);
    let dx = direction(&w, 0);
    let sign = (count - c).dot(dx).signum();
    let x = dx * sign;
    let y = direction(&w, 1) * sign;
    let a = c + x * 46.;
    drag_handle(&mut w, a, a + x * 28.);
    let b = c + y * 49.;
    drag_handle(&mut w, b, b - y * 42.);
    w.save_frame("pattern-two", 100, SIZE);
    let out = w.frame(vec![]);
    w.visible(&out, "×2");
    let grip = w.visible(&out, "×3");
    drag_handle(&mut w, grip, grip + x * 19.);
    tap(&mut w, "Вписать массив");
    layout(&mut w);
    w.save_frame("array-rect", 100, SIZE);
    assert_eq!(w.editor.doc.parts.len(), 1);
    done(&mut w, 8, "array-rect")?;
    let middle = w.editor.doc.parts[1].spec.component.pose.t;
    let end = w.editor.doc.parts[7].spec.component.pose.t;
    assert!(
        middle[0].abs() > 50.1 && (3. * middle[0] - end[0]).abs() < 1e-7,
        "{middle:?} {end:?}"
    );
    assert!((0.1..49.9).contains(&end[1].abs()), "{end:?}");
    let mut rebuilt =
        crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert_eq!(rebuilt.file_format(), "solidarcad.sketch/50");
    let mut body = rebuilt.parts[0].spec.clone();
    body.component
        .pose
        .rotate([0., 0., 1.], std::f64::consts::FRAC_PI_2, [0.; 3]);
    rebuilt.parts[0] = std::rc::Rc::new(body.make()?);
    rebuilt.solve_edited_inputs()?;
    // The automatic row direction also follows the first edge.
    let moved = rebuilt.parts[7].spec.component.pose.t;
    assert!(
        (moved[0] + end[1]).abs() < 1e-6 && (moved[1] - end[0]).abs() < 1e-6,
        "{moved:?}"
    );
    w.editor.travel(false);
    assert_eq!(w.editor.doc.parts.len(), 1);
    Ok(())
}
#[test]
fn pattern_circular_vertical_edge_on_another_body() -> Result<()> {
    let mut w = scene("radial", 2)?;
    click(&mut w, [74., 10., 10.]);
    click(&mut w, [0., 0., 5.]);
    layout(&mut w);
    w.save_frame("pattern-ring", 100, SIZE);
    let out = w.frame(vec![]);
    let pivot = w.visible(&out, "×3") + vec2(0., 32.);
    drag_handle(&mut w, pivot + vec2(61., -5.), pivot + vec2(0., 62.));
    w.save_frame("array-circular", 100, SIZE);
    done(&mut w, 4, "array-circular")?;
    let t = w.editor.doc.parts[3].spec.component.pose.t;
    assert!(
        (t[0].hypot(t[1]) - 54.).abs() < 1e-6 && t[1].abs() > 52. && t[0].abs() < 9.,
        "{t:?}"
    );
    let doc = &mut w.editor.doc;
    *doc = crate::editor::File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    assert_eq!(doc.file_format(), "solidarcad.sketch/50");
    let owner = doc.parts[2].spec.model_id;
    let mut guide = doc.parts[0].spec.clone();
    guide.component.pose.t[0] = 10.;
    doc.parts[0] = std::rc::Rc::new(guide.make()?);
    doc.solve_edited_inputs()?;
    for p in &doc.parts[2..] {
        let pos = p.spec.component.pose.t;
        assert!(((pos[0] - 10.).hypot(pos[1]) - 44.).abs() < 1e-6, "{pos:?}");
    }
    w.editor.edit_pattern(owner)?;
    layout(&mut w);
    w.save_frame("circular-shift", 100, SIZE);
    finish(&mut w);
    assert_eq!(w.editor.doc.parts[2].spec.model_id, owner);
    Ok(())
}
#[test]
fn pattern_mouse_sketch_circle_edited_radius() -> Result<()> {
    let mut w = scene("pattern.path", 1)?;
    let circle = |radius: i32| -> Result<Profile> {
        Ok(Profile {
            model_id: 2,
            book: Some(serde_json::from_value(serde_json::json!({
                "ops":[["circle.center",{"center":[20,10],"radius":radius}]]
            }))?),
            ..Default::default()
        })
    };
    let sketch = circle(14)?;
    let line = sketch.pattern_curves()?.remove(0).1;
    let [x, y, z] = line[0];
    let mut seed = w.editor.doc.parts[0].spec.clone();
    seed.base.as_mut().unwrap().args =
        serde_json::json!({"length":4,"width":4,"height":7,"corner":[-2,-2,0]});
    seed.component.pose.t = [x as f64, y as f64, z as f64];
    w.editor.doc.parts[0] = std::rc::Rc::new(seed.make()?);
    w.editor.doc.sketches.push(sketch);
    // Initial camera fits the small seed alone. Zoom out before picking
    // a point on the circle, away from the top face and its edges.
    w.editor.camera.zoom = 0.18;
    w.editor.texture = None;
    layout(&mut w);
    click(&mut w, [x, y, z + 7.]);
    assert_eq!(w.editor.selected_bodies(), vec![0]);
    let target = line[line.len() / 5];
    assert!(w.editor.nav.scene_frame.unwrap().0.contains(at(&w, target)));
    w.save_frame("path-sketch-pick", 100, SIZE);
    click(&mut w, target);
    layout(&mut w);
    finish(&mut w);
    assert_eq!(w.editor.doc.parts.len(), 3, "{}", w.editor.message);
    assert!(w.editor.doc.used_by_body(2));
    save_modify_sample(&w, "array-sketch")?;
    let before = w.editor.doc.parts[1].spec.array_link().unwrap().delta.t;
    let owner = w.editor.doc.parts[1].spec.array_link().unwrap().owner;
    w.editor.doc = crate::editor::File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    w.editor.edit_saved_sketch(0);
    w.editor.draft.as_mut().unwrap().spec = circle(21)?;
    w.editor.store_sketch();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
    let after = w.editor.doc.parts[1].spec.array_link().unwrap().delta.t;
    let len = |q: [f64; 3]| q[0].hypot(q[1]);
    assert!(
        (len(after) / len(before) - 1.5).abs() < 0.005,
        "{before:?} {after:?}"
    );
    w.editor.edit_pattern(owner)?;
    layout(&mut w);
    w.save_frame("path-sketch-circle", 100, SIZE);
    finish(&mut w);
    Ok(())
}

#[test]
fn pattern_path_rebuilds_after_guide_dimension_edit_and_reopen() -> Result<()> {
    let mut w = scene("pattern.path", 2)?;
    click(&mut w, [18., 10., 10.]);
    click(&mut w, [74., 0., 10.]);
    layout(&mut w);
    finish(&mut w);
    let bytes = w.editor.doc.bytes()?;
    let data: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert_eq!(data["format"], "solidarcad.sketch/49");
    w.editor.doc = crate::editor::File::restore(serde_json::from_slice(&bytes)?)?;
    assert_eq!(w.editor.doc.parts.len(), 4);
    let owner = w.editor.doc.parts[2].spec.array_link().unwrap().owner;
    let last = w.editor.doc.parts[3].spec.model_id;
    for len in [80., 16., 65.] {
        let doc = &mut w.editor.doc;
        let mut guide = doc.parts[1].spec.clone();
        guide.base.as_mut().unwrap().args["length"] = serde_json::json!(len);
        doc.parts[1] = std::rc::Rc::new(guide.make()?);
        doc.solve_edited_inputs()?;
        assert_eq!(doc.parts[3].spec.model_id, last);
        for (i, p) in doc.parts[2..].iter().enumerate() {
            let t = p.spec.component.pose.t;
            assert!((t[0] - len * (i + 1) as f64 / 2.).abs() < 1e-6, "{t:?}");
        }
    }
    w.editor.texture = None;
    w.editor.edit_pattern(owner)?;
    layout(&mut w);
    w.save_frame("path-rebuilt", 100, SIZE);
    finish(&mut w);
    assert_eq!(w.editor.doc.parts[3].spec.model_id, last);
    assert!((w.editor.doc.parts[3].spec.component.pose.t[0] - 65.).abs() < 1e-6);
    Ok(())
}

#[test]
fn pattern_path_edge_start_and_length() -> Result<()> {
    let mut w = scene("pattern.path", 2)?;
    let mut seed = w.editor.doc.parts[0].spec.clone();
    seed.base.as_mut().unwrap().args =
        serde_json::json!({"length":6,"width":6,"height":14,"corner":[0,0,0]});
    seed.component.pose.t = [53., -14., 0.];
    w.editor.doc.parts[0] = std::rc::Rc::new(seed.make()?);
    w.editor.texture = None;
    layout(&mut w);
    click(&mut w, [56., -11., 14.]);
    click(&mut w, [74., 0., 10.]);
    layout(&mut w);
    w.save_frame("pattern-route", 100, SIZE);
    let start = at(&w, [54., 0., 10.]);
    let next = at(&w, [59., 0., 10.]);
    drag_handle(&mut w, start, next);
    let d = direction(&w, 0);
    let a = centre(&w, [59., 0., 10.]) + d * 45.;
    drag_handle(&mut w, a, a - d * 28.);
    w.save_frame("array-path", 100, SIZE);
    done(&mut w, 4, "array-path")?;
    let t = w.editor.doc.parts[3].spec.component.pose.t;
    assert!((80.0..87.9).contains(&t[0]) && t[1] == -14., "{t:?}");
    Ok(())
}
#[test]
fn pattern_cylinder_and_cancel() -> Result<()> {
    let mut w = scene("radial", 0)?;
    let camera = w.editor.camera;
    click(&mut w, [0., 0., 20.]);
    click(&mut w, [0., -10., 10.]);
    layout(&mut w);
    w.save_frame("pattern-cylinder", 100, SIZE);
    let out = w.frame(vec![]);
    w.visible(&out, "Ось грани");
    w.visible(&out, "×3");
    tap(&mut w, "Отмена");
    assert_eq!(camera, w.editor.camera);
    assert!(!w.editor.body_command());
    assert_eq!(w.editor.doc.parts.len(), 1);
    Ok(())
}

#[test]
fn pattern_radial_follows_the_axis_of_a_cylindrical_face() -> Result<()> {
    let mut w = scene("radial", 0)?;
    click(&mut w, [0., 0., 20.]);
    click(&mut w, [0., -10., 10.]);
    layout(&mut w);
    finish(&mut w);
    let doc = &mut w.editor.doc;
    assert_eq!(doc.parts.len(), 3);
    let mut cylinder = doc.parts[0].spec.clone();
    cylinder.component.pose.t = [12., 8., 0.];
    cylinder
        .component
        .pose
        .rotate([1., 0., 0.], std::f64::consts::FRAC_PI_2, [0.; 3]);
    doc.parts[0] = std::rc::Rc::new(cylinder.make()?);
    doc.solve_edited_inputs()?;
    for p in &doc.parts[1..] {
        for z in [0., 20.] {
            let at = [0., 0., z];
            let a = doc.parts[0].spec.component.pose.point(at);
            let b = p.spec.component.pose.point(at);
            assert!(
                a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6),
                "{a:?} {b:?}"
            );
        }
    }
    Ok(())
}
#[test]
fn pattern_mouse_triad_group_and_second_edge() -> Result<()> {
    let mut w = scene("array", 2)?;
    tap(&mut w, "Все");
    assert_eq!(w.editor.selected_bodies(), vec![0, 1]);
    let c = w.editor.nav.scene_frame.unwrap().0.left_bottom() + vec2(60., -60.);
    let [u, v, _] = w.editor.camera.project([0., 0., 1.]);
    w.click(c + vec2(u, v) * 46.);
    layout(&mut w);
    let out = w.frame(vec![]);
    w.visible(&out, "×3");
    tap(&mut w, "Направление 2");
    click(&mut w, [20., 0., 10.]);
    layout(&mut w);
    w.save_frame("pattern-group", 100, SIZE);
    finish(&mut w);
    let parts = &w.editor.doc.parts;
    assert_eq!(parts.len(), 12);
    assert!((parts[2].spec.component.pose.t[2] - 50.).abs() < 1e-8);
    assert!((parts[10].spec.component.pose.t[0].abs() - 50.).abs() < 1e-8);
    for pair in parts.chunks_exact(2) {
        assert!(
            (pair[1].spec.component.pose.t[0] - pair[0].spec.component.pose.t[0] - 54.).abs()
                < 1e-6
        );
    }
    Ok(())
}
#[test]
fn pattern_circular_path_orientation_and_spacing() -> Result<()> {
    let mut w = scene("pattern.path", 0)?;
    let mut seed = Profile {
        base: Some(model3::Op::new("box", None)),
        model_id: 2,
        ..Default::default()
    };
    seed.base.as_mut().unwrap().args =
        serde_json::json!({"length":4,"width":3,"height":3,"corner":[0,0,0]});
    seed.component.pose.t = [15., 0., 12.];
    w.editor.doc.parts.push(std::rc::Rc::new(seed.make()?));
    w.editor.texture = None;
    layout(&mut w);
    click(&mut w, [17., 1.5, 15.]);
    click(&mut w, [0., -10., 20.]);
    layout(&mut w);
    tap(&mut w, "Ориентация по пути");
    tap(&mut w, "Шаг");
    w.save_frame("pattern-arc", 100, SIZE);
    done(&mut w, 4, "array-arc")?;
    for p in &w.editor.doc.parts[2..] {
        let t = p.spec.component.pose.t;
        assert!(
            (t[0] + 7.5).abs() < 1e-5 && (t[0].hypot(t[1]) - 15.).abs() < 1e-5,
            "{t:?}"
        );
    }
    Ok(())
}

#[test]
fn pattern_tree_opens_original_operation_and_drag_edits_in_place() -> Result<()> {
    let mut w = scene("array", 1)?;
    click(&mut w, [18., 10., 10.]);
    click(&mut w, [22., 0., 10.]);
    layout(&mut w);
    finish(&mut w);
    layout(&mut w);
    let id = w.editor.doc.parts[1].spec.model_id;
    w.save_frame("pattern-tree", 100, SIZE);
    let out = w.frame(vec![]);
    let row = w.visible(&out, "Прямоугольный 1");
    w.frame(vec![Event::PointerMoved(row)]);
    for pressed in [true, false, true, false] {
        w.frame(vec![Event::PointerButton {
            pos: row,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }]);
    }
    layout(&mut w);
    assert_eq!(w.editor.editing_pattern(), Some(id), "{}", w.editor.message);
    w.save_frame("pattern-edit", 100, SIZE);
    let out = w.frame(vec![]);
    let grip = w.visible(&out, "×3");
    let dx = direction(&w, 0);
    let sign = (grip - centre(&w, [20., 10., 5.])).dot(dx).signum();
    drag_handle(&mut w, grip, grip + dx * (sign * 19.));
    finish(&mut w);
    assert_eq!(w.editor.doc.parts.len(), 4, "{}", w.editor.message);
    assert_eq!(w.editor.doc.parts[1].spec.model_id, id);
    w.editor.travel(false);
    assert_eq!(w.editor.doc.parts.len(), 3);
    Ok(())
}

fn toggle_first_copy(name: &str) -> Result<()> {
    let mut w = scene("array", 1)?;
    w.editor.cancel_body_command();
    let input = crate::editor::home::sample_path(&format!("array-{name}.sldrcad"));
    w.editor.doc = crate::editor::File::load(&input)?;
    w.editor.go_home();
    let doc = &w.editor.doc;
    let total = doc.parts.len();
    let first = doc
        .parts
        .iter()
        .find(|p| p.spec.array_link().is_some_and(|a| a.definition.is_some()))
        .unwrap();
    let owner = first.spec.model_id;
    let (a, b) = first.world_box().unwrap();
    let center = std::array::from_fn(|i| ((a[i] + b[i]) * 0.5) as f32);
    let survivor = doc.parts.last().unwrap().spec.clone();
    w.editor.edit_pattern(owner)?;
    layout(&mut w);
    tap(&mut w, "Исключение экземпляров");
    layout(&mut w);
    click(&mut w, center);
    layout(&mut w);
    let out = w.frame(vec![]);
    w.visible(&out, "Исключено · 1");
    w.save_frame(&format!("skip-{name}"), 100, SIZE);
    finish(&mut w);
    let doc = &mut w.editor.doc;
    assert_eq!(doc.parts.len(), total - 1, "{name}");
    assert!(doc.row_id(owner).is_none());
    assert_eq!(doc.file_format(), "solidarcad.sketch/51");
    *doc = crate::editor::File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    assert_eq!(
        doc.pattern_rows(owner).len(),
        total
            - 1
            - doc
                .parts
                .iter()
                .filter(|p| p.spec.array_link().is_none())
                .count()
    );
    let last = &doc.parts[doc.row_id(survivor.model_id).unwrap()].spec;
    assert_eq!(
        last.array_link().unwrap().cell,
        survivor.array_link().unwrap().cell
    );
    assert!(last.component.pose == survivor.component.pose);
    save_modify_sample(&w, &format!("skip-{name}"))?;
    w.editor.edit_pattern(owner)?;
    layout(&mut w);
    let out = w.frame(vec![]);
    w.visible(&out, "Исключено · 1");
    click(&mut w, center);
    layout(&mut w);
    finish(&mut w);
    assert_eq!(w.editor.doc.parts.len(), total, "{name}");
    assert!(
        w.editor
            .doc
            .pattern_definition(owner)
            .unwrap()
            .excluded
            .is_empty()
    );
    w.editor.travel(false);
    assert_eq!(w.editor.doc.parts.len(), total - 1);
    Ok(())
}
#[test]
fn pattern_suppression_from_viewport_rectangular() -> Result<()> {
    toggle_first_copy("rect")
}
#[test]
fn pattern_suppression_from_viewport_radial() -> Result<()> {
    toggle_first_copy("circular")
}
#[test]
fn pattern_suppression_from_viewport_path() -> Result<()> {
    toggle_first_copy("path")
}

#[test]
fn pattern_suppression_on_creation_and_numbered_panel() -> Result<()> {
    let mut w = scene("array", 1)?;
    click(&mut w, [18., 10., 10.]);
    click(&mut w, [22., 0., 10.]);
    layout(&mut w);
    tap(&mut w, "Исключение экземпляров");
    tap(&mut w, "Выбор по номерам");
    layout(&mut w);
    click(&mut w, [70., 10., 5.]);
    layout(&mut w);
    let out = w.frame(vec![]);
    w.visible(&out, "Исключено · 1");
    w.save_frame("skip-create", 100, SIZE);
    tap(&mut w, "Включить все");
    layout(&mut w);
    click(&mut w, [120., 10., 5.]);
    tap(&mut w, "Исключение экземпляров");
    layout(&mut w);
    let out = w.frame(vec![]);
    w.visible(&out, "×3");
    w.visible(&out, "Исключено · 1");
    finish(&mut w);
    assert_eq!(w.editor.doc.parts.len(), 2);
    let last = w.editor.doc.parts[1].spec.array_link().unwrap();
    assert_eq!(last.cell, [1, 0]);
    assert!(last.definition.as_ref().unwrap().excluded.contains(&[2, 0]));
    Ok(())
}
