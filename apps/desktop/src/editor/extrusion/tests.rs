use super::*;
use serde_json::json;

fn sketch(id: u64, ops: serde_json::Value) -> Profile {
    Profile {
        model_id: id,
        tool: Tool::Poly,
        book: Some(serde_json::from_value(json!({"ops":ops})).unwrap()),
        ..Default::default()
    }
}
fn rect(id: u64, min: f64, max: f64) -> Profile {
    sketch(
        id,
        json!([["rectangle.two_point",{"p0":[min,min],"p1":[max,max],"connect":false}]]),
    )
}
fn doc() -> Document {
    Document {
        sketches: vec![rect(1, 0., 10.), rect(2, 2., 6.)],
        ..Default::default()
    }
}
fn start(d: &Document, i: usize) -> Command {
    let mut c = Command::new(d, Some(i), None).unwrap();
    // Existing operation/stop tests specify their result explicitly.
    c.input.automatic = false;
    c.toggle(0);
    c
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 0.00001, "{a} != {b}");
}
fn reopen(d: &Document) -> Result<Document> {
    File::restore(serde_json::from_slice(&d.bytes()?)?)
}
fn upper(d: &Document) -> u32 {
    let mesh = &d.parts[0].mesh;
    mesh.tri_face
        .iter()
        .copied()
        .find(|&id| Support::pick(mesh, id).is_ok_and(|s| s.frame[2][2] > 0.999))
        .unwrap()
}

#[test]
fn planes_reverse_two_independent_sides_and_total_symmetric_width() -> Result<()> {
    for (plane, axis, sign) in [(0, 2, 1.), (1, 1, -1.), (2, 0, 1.)] {
        let mut d = doc();
        d.sketches[0].plane = plane;
        let mut c = start(&d, 0);
        for (dir, rev, a, b) in [
            (Direction::One, false, 2., 10.),
            (Direction::One, true, -6., 2.),
            (Direction::Two, false, -1., 10.),
            (Direction::Two, true, -6., 5.),
            (Direction::Symmetric, true, -2., 6.),
        ] {
            c.input.params = Params {
                direction: dir,
                reverse: rev,
                start: 2.,
                distance: [8., 3.],
                ..Default::default()
            };
            let next = c.operation(&d)?;
            let p = &next.parts[0];
            near(p.volume, 100. * (b - a));
            let (lo, hi) = p.body()?.bounds()?;
            near(lo[axis], if sign < 0. { -b } else { a });
            near(hi[axis], if sign < 0. { -a } else { b });
        }
    }
    Ok(())
}

#[test]
fn preview_commit_cancel_edit_history_and_shared_source() -> Result<()> {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    e.doc = doc();
    let mut c = start(&e.doc, 0);
    c.input.mode = Mode::Component;
    c.input.name = "Вал".into();
    c.refresh(&e.doc);
    assert!(e.doc.parts.is_empty());
    assert_eq!(c.preview.as_ref().unwrap().name(0), "Вал");
    e.pull = Some(c);
    e.cancel_model_tool();
    assert!(e.doc.parts.is_empty() && e.undo.is_empty());
    let mut c = start(&e.doc, 0);
    c.input.mode = Mode::Component;
    c.input.name = "Вал".into();
    e.change(c.operation(&e.doc)?);
    e.travel(false);
    assert!(e.doc.parts.is_empty());
    e.travel(true);
    assert!(!e.sketch_overlay.visible(&e.doc, 1));
    e.last_sketch = Some(1);
    e.begin_pull(None);
    assert_eq!(e.pull.as_ref().and_then(|c| c.sketch), Some(1));
    e.cancel_model_tool();
    e.sketch_overlay.show(2, false);
    e.begin_pull(None);
    assert!(
        e.pull
            .as_ref()
            .is_some_and(|c| c.faces_only && c.sketch.is_none())
    );
    e.cancel_model_tool();
    e.sketch_overlay.show(2, true);
    e.sketch_overlay.show(1, true);
    assert!(e.sketch_overlay.visible(&e.doc, 1));
    assert_eq!(e.doc.parts[0].spec.component.group, "Вал");
    assert!(c.operation(&e.doc).is_err());
    let mut edit = Command::new(&e.doc, None, Some((0, None)))?;
    assert_eq!(edit.input.selected, vec![0]);
    edit.input.expressions = ["6 mm".into(), "1 mm".into()];
    e.change(edit.operation(&e.doc)?);
    near(e.doc.parts[0].volume, 600.);
    near(e.doc.parts[0].body()?.bounds()?.0[2], 1.);
    let mut next = reopen(&e.doc)?;
    next.sketches[0] = rect(1, 0., 5.);
    next.solve()?;
    near(next.parts[0].volume, 150.);
    e.edit(Some(0), Tool::Poly);
    assert_eq!(e.draft.unwrap().saved, Some(0));
    Ok(())
}

#[test]
fn boolean_join_cut_edit_and_miss_are_atomic() -> Result<()> {
    let d = doc();
    let d = start(&d, 0).operation(&d)?;
    let mut c = start(&d, 1);
    c.input.mode = Mode::Join;
    c.input.params.start = 10.;
    c.input.params.distance[0] = 5.;
    let joined = c.operation(&d)?;
    near(joined.parts[0].volume, 1080.);
    let mut cut = Command::new(&joined, None, Some((0, Some(0))))?;
    cut.input.automatic = false;
    cut.input.mode = Mode::Cut;
    cut.input.params.start = 1.;
    cut.input.params.distance[0] = 8.;
    let result = cut.operation(&joined)?;
    near(result.parts[0].volume, 872.);
    let mut again = reopen(&result)?;
    assert_eq!(again.parts[0].spec.features.len(), 1);
    again.sketches[1] = rect(2, 2., 5.);
    again.solve()?;
    near(again.parts[0].volume, 928.);
    cut.input.params.start = 22.;
    cut.refresh(&joined);
    assert!(cut.preview.is_none() && !cut.error.is_empty());
    near(joined.parts[0].volume, 1080.);
    c.input.params.start = 20.;
    assert!(c.operation(&d).is_err());
    Ok(())
}

#[test]
fn to_object_updates_after_resize_for_body_and_cut() -> Result<()> {
    let d = doc();
    let d = start(&d, 0).operation(&d)?;
    let face = upper(&d);
    for mode in [Mode::Body, Mode::Cut] {
        let mut c = start(&d, 1);
        c.input.mode = mode;
        c.face_pick(&d, 0, face, 0)?;
        c.input.params.start = 1.;
        c.input.params.beyond[0] = -2.;
        let result = c.operation(&d)?;
        near(
            result.parts.last().unwrap().volume,
            if mode == Mode::Cut { 888. } else { 112. },
        );
        let mut next = reopen(&result)?;
        assert_eq!(next.file_format(), "solidarcad.sketch/32");
        if mode == Mode::Body {
            assert!(next.unlink(0).is_err());
        }
        let mut edit = Command::new(&next, None, Some((0, None)))?;
        edit.input.params.distance[0] = 18.;
        let next = edit.operation(&next)?;
        near(
            next.parts.last().unwrap().volume,
            if mode == Mode::Cut { 1560. } else { 240. },
        );
    }
    Ok(())
}

#[test]
fn inclined_stop_cuts_the_brep_and_roundtrips() -> Result<()> {
    let d = doc();
    let mut c = start(&d, 0);
    let inv = 1. / 26f64.sqrt();
    c.input.to[0] = true;
    c.input.params.limits[0] = Some(Limit {
        anchor: None,
        body: 0,
        face: 0,
        level: 5.,
        normal: [-inv, 0., 5. * inv],
    });
    let next = c.operation(&d)?;
    let next = reopen(&next)?;
    near(next.parts[0].volume, 600.);
    near(next.parts[0].body()?.bounds()?.1[2], 7.);
    Ok(())
}

#[test]
fn pick_stop_and_target_in_the_3d_view() -> Result<()> {
    let d = doc();
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    e.doc = start(&d, 0).operation(&d)?;
    e.camera = Camera {
        yaw: 0.,
        tilt: 0.,
        zoom: 1.,
        ..Default::default()
    };
    let mut c = start(&e.doc, 1);
    c.input.mode = Mode::Cut;
    c.input.target = None;
    c.pick = Pick::Target;
    e.pull = Some(c);
    let ctx = Context::default();
    let click = |e: &mut Editor| {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(460., 380.));
        let pos = screen.center();
        for pressed in [None, Some(true), Some(false)] {
            let mut events = vec![Event::PointerMoved(pos)];
            if let Some(pressed) = pressed {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| e.scene(ui));
                },
            );
        }
    };
    click(&mut e);
    let c = e.pull.as_mut().unwrap();
    assert_eq!(c.input.target, Some(0));
    c.pick = Pick::End(0);
    click(&mut e);
    let c = e.pull.as_mut().unwrap();
    assert_eq!(
        c.input.params.limits[0].as_ref().unwrap().face,
        upper(&e.doc)
    );
    near(c.operation(&e.doc)?.parts[0].volume, 840.);
    Ok(())
}

#[test]
fn two_limits_and_invalid_or_lost_sources() -> Result<()> {
    let mut d = doc();
    let mut base = start(&d, 0);
    base.input.params.direction = Direction::Symmetric;
    d = base.operation(&d)?;
    let m = &d.parts[0].mesh;
    let pick = |nz: f64| {
        m.tri_face
            .iter()
            .copied()
            .find(|&id| Support::pick(m, id).is_ok_and(|s| (s.frame[2][2] - nz).abs() < 0.001))
            .unwrap()
    };
    let mut c = start(&d, 1);
    c.input.params.direction = Direction::Two;
    assert!(c.face_pick(&d, 0, pick(0.), 0).is_err());
    c.face_pick(&d, 0, pick(1.), 0)?;
    c.face_pick(&d, 0, pick(-1.), 1)?;
    c.input.params.beyond = [2., -1.];
    let next = c.operation(&d)?;
    let (a, b) = next.parts[1].body()?.bounds()?;
    near(a[2], -4.);
    near(b[2], 7.);
    let mut invalid = next.clone();
    invalid.parts.remove(0);
    assert!(invalid.solve().is_err());
    c.input.params.start = 20.;
    assert!(c.operation(&d).is_err());
    let open = sketch(
        2,
        json!([["line",{"points":[[0,0],[10,10]],"connect":false}]]),
    );
    d.sketches[1] = open;
    let mut open = Command::new(&d, Some(1), None)?;
    assert!(open.profiles.is_empty() && open.operation(&d).is_err());
    Ok(())
}

#[test]
fn supplied_plate_two_through_holes() -> Result<()> {
    let d = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/extrusion.sldrcad"
    ))?;
    near(d.parts[0].volume, 25600.);
    let mut c = start(&d, 1);
    c.toggle(1);
    c.input.mode = Mode::Cut;
    c.input.params.direction = Direction::Symmetric;
    let next = reopen(&c.operation(&d)?)?;
    near(next.parts[0].volume, 25600. - 576. * std::f64::consts::PI);
    Ok(())
}

#[test]
fn ring_island_and_disjoint_selection() -> Result<()> {
    let mut d = doc();
    d.sketches[0] = sketch(
        1,
        json!([
            ["circle.center",{"center":[0,0],"radius":10,"connect":false}],
            ["circle.center",{"center":[0,0],"radius":4,"connect":false}],
            ["circle.center",{"center":[24,0],"radius":2,"connect":false}]
        ]),
    );
    let mut c = Command::new(&d, Some(0), None)?;
    assert!(c.operation(&d).is_err());
    assert_eq!(c.profiles.len(), 3);
    let ring = c
        .profiles
        .iter()
        .position(|v| !v.region.holes.is_empty())
        .unwrap();
    c.toggle(ring);
    let pi = std::f64::consts::PI;
    near(c.operation(&d)?.parts[0].volume, 840. * pi);
    c.toggle(c.profiles.iter().position(|v| v.area < 15.).unwrap());
    near(c.operation(&d)?.parts[0].volume, 880. * pi);
    c.input.selected = vec![0, 1, 2];
    let full = reopen(&c.operation(&d)?)?;
    near(full.parts[0].volume, 1040. * pi);
    Ok(())
}

#[test]
fn drafted_circle_round_trip_and_step() -> Result<()> {
    let mut d = doc();
    d.sketches[0] = sketch(
        1,
        json!([["circle.center",{"center":[0,0],"radius":50,"connect":false}]]),
    );
    for plane in 0..3 {
        d.sketches[0].plane = plane;
        for (dir, reverse, angle) in [
            (Direction::One, false, 5.),
            (Direction::One, true, -6.),
            (Direction::Symmetric, false, 3.),
            (Direction::Two, true, -4.),
        ] {
            let mut cmd = start(&d, 0);
            let p = &mut cmd.input.params;
            p.taper = angle;
            p.start = 5.;
            p.distance = [80., 20.];
            p.direction = dir;
            p.reverse = reverse;
            let v = |h: f64| {
                let r = 50. + h * angle.to_radians().tan();
                std::f64::consts::PI * h * (2500. + 50. * r + r * r) / 3.
            };
            let expected = match dir {
                Direction::One => v(80.),
                Direction::Two => v(80.) + v(20.),
                Direction::Symmetric => 2. * v(40.),
            };
            let next = cmd.operation(&d)?;
            assert_eq!(next.file_format(), "solidarcad.sketch/18");
            let restored = reopen(&next)?;
            let part = &restored.parts[0];
            assert!(
                (part.volume / expected - 1.).abs() < 1e-6,
                "{} vs {expected}",
                part.volume
            );
            assert!(solidarcad_step::step(part.body()?)?.contains("CONICAL_SURFACE"));
            let edit = Command::new(&restored, None, Some((0, None)))?;
            near(edit.input.params.taper, angle);
        }
    }
    let mut cmd = start(&d, 0);
    cmd.input.params.distance[0] = 80.;
    cmd.input.params.taper = -45.;
    assert!(cmd.operation(&d).is_err());
    Ok(())
}
#[test]
fn drafted_rectangle_and_boolean_tool() -> Result<()> {
    let d = doc();
    let mut cmd = start(&d, 0);
    cmd.input.params.taper = 4.;
    let with_body = cmd.operation(&d)?;
    let delta = 20. * 4f64.to_radians().tan();
    let v = 10. * (100. + 10. * delta + delta * delta / 3.);
    near(with_body.parts[0].volume, v);
    let mut tool = start(&with_body, 1);
    tool.input.mode = Mode::Cut;
    tool.input.params.distance[0] = 3.;
    tool.input.params.taper = -3.;
    let cut = reopen(&tool.operation(&with_body)?)?;
    assert!(cut.parts[0].volume < v && cut.parts[0].volume > v - 48.);
    Ok(())
}

#[test]
fn anchored_stop_reacquires_renumbered_face_during_load_and_after_local_cut() -> Result<()> {
    let d = doc();
    let d = start(&d, 0).operation(&d)?;
    let id = upper(&d);
    for mode in [Mode::Body, Mode::Cut] {
        let mut c = start(&d, 1);
        c.input.mode = mode;
        c.face_pick(&d, 0, id, 0)?;
        let result = c.operation(&d)?;
        let mut raw: serde_json::Value = serde_json::from_slice(&result.bytes()?)?;
        let limit = if mode == Mode::Cut {
            &mut raw["profiles"][0]["features"][0]["pull"]["limits"][0]
        } else {
            &mut raw["profiles"][1]["pull"]["limits"][0]
        };
        assert!(limit["anchor"]["witness"].is_array());
        limit["face"] = json!(u32::MAX);
        let tag = if mode == Mode::Cut { "cut" } else { "body" };
        if let Some(dir) = std::env::var_os("STOP_EXAMPLE") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::write(dir.join(format!("stop-{tag}.sldrcad")), result.bytes()?)?;
            std::fs::write(
                dir.join(format!("stop-{tag}-renumbered.sldrcad")),
                serde_json::to_vec(&raw)?,
            )?;
        }
        let loaded = File::restore(serde_json::from_value(raw)?)?;
        let spec = &loaded.parts.last().unwrap().spec;
        let p = if mode == Mode::Cut {
            spec.features[0].pull.as_ref()
        } else {
            spec.pull.as_ref()
        }
        .unwrap();
        assert_eq!(p.limits[0].as_ref().unwrap().face, id);
        near(
            loaded.parts.last().unwrap().volume,
            if mode == Mode::Body { 160. } else { 840. },
        );
    }
    Ok(())
}

#[test]
fn anchored_stop_tracks_target_pose_and_rejects_lost_patch() -> Result<()> {
    let d = doc();
    let d = start(&d, 0).operation(&d)?;
    let mut c = start(&d, 1);
    c.face_pick(&d, 0, upper(&d), 0)?;
    let mut linked = reopen(&c.operation(&d)?)?;
    let mut moved = linked.parts[0].spec.clone();
    moved.component.pose.t = [15., 2., 3.];
    linked.parts[0] = Rc::new(moved.make()?);
    linked.solve()?;
    near(linked.parts[1].volume, 208.);
    let mut shifted = reopen(&linked)?;
    shifted.sketches[0] = rect(1, 20., 30.);
    let original = shifted.parts[1].clone();
    assert!(shifted.solve().is_err());
    assert!(Rc::ptr_eq(&original, &shifted.parts[1]));
    Ok(())
}

#[test]
fn anchored_stop_old_file_keeps_ordinal_without_fabricating_a_witness() -> Result<()> {
    let d = doc();
    let d = start(&d, 0).operation(&d)?;
    let mut c = start(&d, 1);
    c.face_pick(&d, 0, upper(&d), 0)?;
    c.input.params.limits[0].as_mut().unwrap().anchor = None;
    let legacy = reopen(&c.operation(&d)?)?;
    assert_eq!(legacy.file_format(), "solidarcad.sketch/11");
    near(legacy.parts[1].volume, 160.);
    assert!(!legacy.parts[1].spec.anchored_limits());
    Ok(())
}

fn top_scene(camera: Camera, dpi: f32) -> view::Projection {
    let mut cam = camera;
    cam.look([0., 0., 1.]);
    view::Projection::new(cam, [951. / dpi, 685. / dpi], [0.; 3], [10.; 3])
}
fn pixel(scene: &view::Projection, point: [f32; 3]) -> [f32; 2] {
    let [x, y, _] = scene.point(point);
    [x, y]
}
#[test]
fn pull_pick_resolves_subpixel_edge_and_rejects_clip_plane() -> Result<()> {
    let d = doc();
    let d = start(&d, 0).operation(&d)?;
    for dpi in [1., 1.5, 2.] {
        for lens in [view::Lens::Parallel, view::Lens::Perspective] {
            let cam = Camera {
                lens,
                pan: [0.038, -0.05],
                ..Default::default()
            };
            let scene = top_scene(cam, dpi);
            let mut c = start(&d, 1);
            c.pick = Pick::End(0);
            let inside = pixel(&scene, [9.999, 4., 10.]);
            let outside = pixel(&scene, [10.001, 4., 10.]);
            assert!((inside[0] - outside[0]).abs() < 0.2);
            assert!(c.pick_surface(&d, &scene, cam.style, outside).is_err());
            assert!(c.pick == Pick::End(0) && c.input.params.limits[0].is_none());
            let cut = top_scene(
                Camera {
                    section: Some((2, 0.5, false)),
                    ..cam
                },
                dpi,
            );
            let err = c
                .pick_surface(&d, &cut, cam.style, pixel(&cut, [5.; 3]))
                .unwrap_err();
            assert!(err.to_string().contains("Сечение"), "{err}");
            c.pick_surface(&d, &scene, cam.style, inside)?;
            assert!(c.pick == Pick::Contours);
            assert_eq!(c.input.params.limits[0].as_ref().unwrap().face, upper(&d));
            near(c.operation(&d)?.parts[1].volume, 160.);
        }
    }
    Ok(())
}
#[test]
fn pull_pick_uses_clicked_patch_in_rotated_component_coordinates() -> Result<()> {
    let d = doc();
    let mut d = start(&d, 0).operation(&d)?;
    let pose = Pose::from_frame([[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.], [10., 0., 0.]]);
    let mut profile = d.parts[0].spec.clone();
    profile.component.pose = pose;
    d.parts[0] = Rc::new(profile.make()?);
    let cam = Camera::default();
    let scene = top_scene(cam, 1.5);
    for (x, remains) in [(0.5, true), (9.5, false)] {
        let q = pose.point([x, 3., 10.]);
        let mut c = start(&d, 1);
        c.pick = Pick::End(0);
        c.pick_surface(&d, &scene, cam.style, pixel(&scene, q.map(|v| v as f32)))?;
        let mut linked = reopen(&c.operation(&d)?)?;
        linked.sketches[0] = rect(1, 0., 8.);
        let result = linked.solve();
        assert_eq!(result.is_ok(), remains, "x={x}");
        if remains {
            near(linked.parts[1].volume, 160.);
        }
    }
    Ok(())
}
#[test]
fn pull_pick_target_obeys_visibility_and_selection_on_coplanar_faces() -> Result<()> {
    let d = doc();
    let d = start(&d, 0).operation(&d)?;
    let mut d = start(&d, 1).operation(&d)?;
    let cam = Camera::default();
    let scene = top_scene(cam, 2.);
    let mut c = start(&d, 1);
    let pos = pixel(&scene, [4., 4., 10.]);
    for (selected, hidden, expected) in
        [(0, None, 0), (1, None, 1), (1, Some(1), 0), (0, Some(0), 1)]
    {
        d.selected = Some(selected);
        d.hidden = hidden.into_iter().collect();
        c.pick = Pick::Target;
        c.input.target = None;
        c.pick_surface(&d, &scene, cam.style, pos)?;
        assert_eq!(c.input.target, Some(expected));
        assert!(c.pick == Pick::Contours);
    }
    Ok(())
}

fn auto(d: &Document, n: usize) -> Command {
    let mut c = Command::new(d, Some(n), None).unwrap();
    c.toggle(0);
    assert!(c.input.automatic);
    c
}

#[test]
fn automatic_extrusion_signed_sweep_on_both_faces_and_gap() -> Result<()> {
    let d = doc();
    let d = auto(&d, 0).operation(&d)?;
    let mut c = auto(&d, 1);
    for (offset, signed, mode, volume) in [
        (10., 4., Mode::Join, 1064.),
        (10., -4., Mode::Cut, 936.),
        (10., -12., Mode::Cut, 840.),
        (0., -3., Mode::Join, 1048.),
        (0., 3., Mode::Cut, 952.),
        (14., -2., Mode::Body, 1000.),
        (14., -4., Mode::Join, 1064.),
        (14., -6., Mode::Cut, 968.),
    ] {
        c.input.params.start = offset;
        c.input.params.set_distance(0, signed);
        c.refresh(&d);
        assert!(c.preview.is_some(), "{offset} / {signed} {}", c.error);
        assert!(c.input.mode == mode, "mode at {offset} / {signed}");
        let next = reopen(c.preview.as_ref().unwrap())?;
        near(next.parts[0].volume, volume);
        assert_eq!(next.parts.len(), if mode == Mode::Body { 2 } else { 1 });
        if mode == Mode::Body {
            near(next.parts[1].volume, 32.);
            assert!(next.parts[1].spec.component.group.is_empty());
        }
        near(d.parts[0].volume, 1000.);
    }
    c.input.params.set_distance(0, 0.);
    c.refresh(&d);
    assert!(c.preview.is_none() && !c.error.is_empty());
    c.input.params.set_distance(0, 5.);
    c.refresh(&d);
    assert_eq!(c.preview.unwrap().parts.len(), 2);
    Ok(())
}

#[test]
fn automatic_extrusion_hole_hidden_stock_and_manual_override() -> Result<()> {
    let mut d = doc();
    d.sketches[0] = sketch(
        1,
        json!([
            ["circle.center",{"center":[0,0],"radius":10,"connect":false}],
            ["circle.center",{"center":[0,0],"radius":4,"connect":false}]
        ]),
    );
    d.sketches[1] = rect(2, -1., 1.);
    let mut ring = auto(&d, 0);
    ring.input.selected = vec![
        ring.profiles
            .iter()
            .position(|v| !v.region.holes.is_empty())
            .unwrap(),
    ];
    let d = ring.operation(&d)?;
    let mut c = auto(&d, 1);
    c.input.params.set_distance(0, 5.);
    let mut both = c.operation(&d)?;
    assert!(c.input.mode == Mode::Body && both.parts.len() == 2);
    both.selected = Some(0);
    both.sketches.push(rect(9, -0.5, 0.5));
    let mut small = auto(&both, 2);
    small.input.params.set_distance(0, 2.);
    let result = small.operation(&both)?;
    assert!(small.input.mode == Mode::Cut && result.selected == Some(1));
    near(result.parts[1].volume, 18.);
    both.hidden.push(1);
    assert_eq!(small.operation(&both)?.parts.len(), 3);
    assert!(small.input.mode == Mode::Body);
    both.hidden.clear();
    small.input.automatic = false;
    small.input.mode = Mode::Component;
    for signed in [-4., 4.] {
        small.input.params.set_distance(0, signed);
        let manual = small.operation(&both)?;
        assert_eq!(manual.parts.len(), 3);
        assert_eq!(manual.parts[2].spec.component.group, small.input.name);
    }
    Ok(())
}

#[test]
fn automatic_extrusion_edit_reverses_against_original_stock() -> Result<()> {
    let d = doc();
    let mut d = auto(&d, 0).operation(&d)?;
    let mut frame = XY;
    frame[3][2] = 10.;
    d.sketches[1].mount = Some(frame);
    let joined = auto(&d, 1).operation(&d)?;
    near(joined.parts[0].volume, 1160.);
    let mut edit = Command::new(&joined, None, Some((0, Some(0))))?;
    edit.input.params.set_distance(0, -3.);
    let cut = reopen(&edit.operation(&joined)?)?;
    assert!(edit.input.mode == Mode::Cut);
    near(cut.parts[0].volume, 952.);
    let mut edit = Command::new(&cut, None, Some((0, Some(0))))?;
    edit.input.params.set_distance(0, 4.);
    let boss = reopen(&edit.operation(&cut)?)?;
    near(boss.parts[0].volume, 1064.);
    assert_eq!(boss.parts[0].spec.features.len(), 1);
    assert_eq!(
        boss.parts[0].spec.features[0].id,
        joined.parts[0].spec.features[0].id
    );
    Ok(())
}

fn stack() -> Result<Document> {
    let mut d = doc();
    for z in [0., 12., 24.] {
        let mut c = start(&d, 0);
        c.input.params.start = z;
        d = c.operation(&d)?;
    }
    Ok(d)
}

#[test]
fn multi_cut_tracks_hits_remembers_exclusions_and_validates() -> Result<()> {
    let d = stack()?;
    let mut c = auto(&d, 1);
    c.input.params.distance[0] = 34.;
    c.refresh(&d);
    assert_eq!(c.targets, [0, 1, 2]);
    assert!(c.input.mode == Mode::Cut);
    for p in &c.preview.as_ref().unwrap().parts {
        near(p.volume, 840.);
    }
    c.input.set_included(&d, 1, false);
    c.input.params.distance[0] = 12.;
    c.refresh(&d);
    assert_eq!(c.targets, [0]); // contact with the middle plate is not a cut
    c.input.params.distance[0] = 26.;
    c.refresh(&d);
    assert_eq!(c.targets, [0, 1, 2]);
    let result = c.preview.as_ref().unwrap();
    near(result.parts[0].volume, 840.);
    near(result.parts[1].volume, 1000.);
    near(result.parts[2].volume, 968.);
    for i in [0, 2] {
        c.input.set_included(&d, i, false);
    }
    c.refresh(&d);
    assert!(c.preview.is_none() && c.error.contains("хотя бы одно"));
    assert_eq!(c.targets, [0, 1, 2]);
    c.input.set_included(&d, 1, true);
    c.refresh(&d);
    near(c.preview.as_ref().unwrap().parts[1].volume, 840.);
    for p in &d.parts {
        near(p.volume, 1000.);
    }
    Ok(())
}

#[test]
fn multi_cut_explicit_hidden_and_group_edit_after_save() -> Result<()> {
    let mut d = stack()?;
    d.hidden = vec![1];
    let mut c = start(&d, 1);
    c.input.mode = Mode::Cut;
    c.input.params.distance[0] = 36.;
    let all = c.operation(&d)?;
    assert_eq!(all.hidden, [1]);
    near(all.parts[1].volume, 840.);
    c.input.set_included(&d, 1, false);
    let partial = reopen(&c.operation(&d)?)?;
    assert_eq!(partial.file_format(), "solidarcad.sketch/42");
    let mut e = Command::new(&partial, None, Some((2, Some(0))))?;
    e.refresh(&partial);
    assert_eq!(e.targets, [0, 1, 2]);
    assert!(!e.includes(&partial, 1));
    let before = e.preview.as_ref().unwrap();
    for i in 0..3 {
        near(before.parts[i].volume, partial.parts[i].volume);
    }
    e.input.set_included(&partial, 2, false);
    e.input.set_included(&partial, 1, true);
    e.input.params.distance[0] = 18.;
    let changed = reopen(&e.operation(&partial)?)?;
    near(changed.parts[0].volume, 840.);
    near(changed.parts[1].volume, 904.);
    near(changed.parts[2].volume, 1000.);
    assert!(changed.parts[2].spec.features.is_empty());
    assert_eq!(changed.parts[0].spec.features.len(), 1);
    assert_eq!(
        changed.parts[0].spec.features[0].id,
        partial.parts[0].spec.features[0].id
    );
    Ok(())
}

#[test]
fn multi_cut_uses_real_material_and_rolls_back_bad_targets() -> Result<()> {
    let mut d = stack()?;
    // The second plate has a pre-existing, larger through hole.
    d.sketches.push(rect(10, 1., 7.));
    let mut hole = start(&d, 2);
    hole.input.mode = Mode::Cut;
    hole.input.params.start = 12.;
    let d = hole.operation(&d)?;
    let mut c = auto(&d, 1);
    c.input.params.distance[0] = 34.;
    let result = c.operation(&d)?;
    assert_eq!(c.targets, [0, 2]);
    near(result.parts[1].volume, 640.);
    let mut d = doc();
    d = start(&d, 0).operation(&d)?;
    let mut small = start(&d, 1);
    small.input.params.start = 12.;
    let d = small.operation(&d)?;
    let mut cut = auto(&d, 1);
    cut.input.params.distance[0] = 25.;
    cut.refresh(&d);
    assert!(
        cut.preview.is_none() && cut.error.contains(&d.name(1)),
        "{}",
        cut.error
    );
    assert_eq!(cut.targets, [0, 1]);
    near(d.parts[0].volume, 1000.);
    cut.input.set_included(&d, 1, false);
    cut.refresh(&d);
    near(cut.preview.as_ref().unwrap().parts[0].volume, 840.);
    Ok(())
}

#[test]
fn multi_cut_tracks_component_frames_and_ignores_a_moved_blank() -> Result<()> {
    let mut d = stack()?;
    for (i, x) in [(1, 10.), (2, 30.)] {
        let mut spec = d.parts[i].spec.clone();
        spec.component.pose = Pose::from_frame([XY[1], [-1., 0., 0.], XY[2], [x, 0., 0.]]);
        d.parts[i] = Rc::new(spec.make()?);
    }
    let mut c = auto(&d, 1);
    c.input.params.distance[0] = 36.;
    let edited = reopen(&c.operation(&d)?)?;
    assert_eq!(c.targets, [0, 1]);
    near(edited.parts[0].volume, 840.);
    near(edited.parts[1].volume, 840.);
    near(edited.parts[2].volume, 1000.);
    let mut change = Command::new(&edited, None, Some((1, Some(0))))?;
    change.refresh(&edited);
    assert_eq!(change.targets, [0, 1]);
    change.input.params.distance[0] = 15.;
    let changed = reopen(&change.operation(&edited)?)?;
    near(changed.parts[0].volume, 840.);
    near(changed.parts[1].volume, 952.);
    Ok(())
}

#[test]
fn multi_join_explicit_crosses_three_solids_and_retains_exclusions() -> Result<()> {
    let d = stack()?;
    let mut c = start(&d, 1);
    c.input.mode = Mode::Join;
    c.input.params.distance[0] = 36.;
    c.refresh(&d);
    assert_eq!(c.targets, [0, 1, 2]);
    let all = c.preview.as_ref().unwrap_or_else(|| panic!("{}", c.error));
    assert_eq!(all.finished_parts().count(), 1);
    near(all.parts[all.selected.unwrap()].volume, 3096.);
    assert_eq!(all.hidden.len(), 2);
    c.input.set_included(&d, 1, false);
    c.input.params.distance[0] = 11.;
    c.refresh(&d);
    assert_eq!(c.targets, [0]);
    c.input.params.distance[0] = 36.;
    c.refresh(&d);
    let next = c.preview.as_ref().unwrap();
    assert_eq!(next.finished_parts().count(), 2);
    near(next.parts[1].volume, 1000.);
    near(next.parts[next.selected.unwrap()].volume, 2256.);
    assert!(next.parts[1].spec.features.is_empty());
    assert_eq!(d.finished_parts().count(), 3);
    for i in [0, 2] {
        c.input.set_included(&d, i, false);
    }
    c.refresh(&d);
    assert!(c.preview.is_none() && c.error.contains("хотя бы одно"));
    c.input.mode = Mode::Cut;
    c.refresh(&d);
    assert!(c.preview.is_some() && (0..3).all(|i| c.includes(&d, i)));
    c.input.mode = Mode::Join;
    c.refresh(&d);
    assert!(c.preview.is_none());
    Ok(())
}

#[test]
fn multi_join_reopen_reassign_release_and_rollback() -> Result<()> {
    let mut d = stack()?;
    d.selected = Some(0);
    let mut c = start(&d, 1);
    c.input.mode = Mode::Join;
    c.input.params.distance[0] = 36.;
    c.input.set_included(&d, 1, false);
    let partial = reopen(&c.operation(&d)?)?;
    assert_eq!(partial.file_format(), "solidarcad.sketch/43");
    assert_eq!(partial.hidden, [2]);
    assert!(partial.stored_hidden().is_empty());
    assert_eq!(partial.finished_parts().count(), 2);
    let mut edit = Command::new(&partial, None, Some((0, Some(0))))?;
    edit.refresh(&partial);
    assert_eq!(edit.targets, [0, 1, 2]);
    assert!(edit.includes(&partial, 2) && !edit.includes(&partial, 1));
    edit.input.set_included(&partial, 1, true);
    edit.input.set_included(&partial, 0, false);
    let joined = reopen(&edit.operation(&partial)?)?;
    assert_eq!(joined.selected, Some(1));
    assert_eq!(joined.hidden, [2]);
    assert_eq!(joined.finished_parts().count(), 2);
    near(joined.parts[0].volume, 1000.);
    near(joined.parts[1].volume, 2256.);
    let mut rollback = joined.clone();
    let mut spec = rollback.parts[1].spec.clone();
    spec.resume_at = Some(spec.features[0].id);
    rollback.parts[1] = Rc::new(spec.make()?);
    rollback.solve()?;
    assert_eq!(rollback.finished_parts().count(), 3);
    assert!(rollback.hidden.is_empty());
    Ok(())
}

#[test]
fn multi_join_shared_faces_contacts_and_transformed_components() -> Result<()> {
    let mut d = stack()?;
    let mut spec = d.parts[1].spec.clone();
    spec.component.pose = Pose::from_frame([XY[1], [-1., 0., 0.], XY[2], [10., 0., 0.]]);
    d.parts[1] = Rc::new(spec.make()?);
    d.selected = Some(1);
    let mut c = auto(&d, 1);
    c.input.params.start = 10.;
    for (depth, expected) in [(2., 2032.), (7., 2032.), (14., 3064.), (26., 3096.)] {
        c.input.params.distance[0] = depth;
        let next = reopen(&c.operation(&d)?)?;
        assert!(c.input.mode == Mode::Join);
        assert_eq!(next.selected, Some(1));
        near(next.parts[1].volume, expected);
    }
    d.sketches.push(rect(42, 10., 12.));
    let mut edge = start(&d, 2);
    edge.input.mode = Mode::Join;
    edge.refresh(&d);
    assert!(edge.preview.is_none() && edge.targets.is_empty());
    Ok(())
}

#[test]
fn multi_join_moves_as_one_solid_and_releases_at_current_pose() -> Result<()> {
    let mut d = stack()?;
    d.selected = Some(0);
    let mut c = start(&d, 1);
    c.input.mode = Mode::Join;
    c.input.params.distance[0] = 36.;
    let mut joined = c.operation(&d)?;
    let mut spec = joined.parts[0].spec.clone();
    spec.component.pose = Pose::from_frame([XY[1], [-1., 0., 0.], XY[2], [50., 10., 0.]]);
    joined.parts[0] = Rc::new(spec.make()?);
    joined.solve()?;
    let joined = reopen(&joined)?;
    near(joined.parts[0].volume, 3096.);
    near(joined.parts[0].body()?.bounds()?.0[0], 40.);
    let mut edit = Command::new(&joined, None, Some((0, Some(0))))?;
    edit.refresh(&joined);
    assert_eq!(edit.targets, [0, 1, 2]);
    edit.input.set_included(&joined, 1, false);
    let next = reopen(&edit.operation(&joined)?)?;
    assert_eq!(next.finished_parts().count(), 2);
    near(next.parts[1].body()?.bounds()?.0[0], 40.);
    near(next.parts[0].volume, 2256.);
    Ok(())
}

#[test]
fn revolution_angle_planes_component_and_reopen() -> Result<()> {
    for (plane, index, sign) in [(0, 2, 1.), (1, 1, -1.), (2, 0, 1.)] {
        let mut d = doc();
        d.sketches[0].plane = plane;
        let mut c = start(&d, 0);
        c.input.params.revolution = Some(Default::default());
        c.refresh(&d);
        assert!(c.preview.is_none() && c.needs_axis());
        for a in [0., 361., -400.] {
            c.set_turn(&d, "Ребро эскиза 1", a);
            assert!(c.operation(&d).is_err());
        }
        for a in [90., -90., 360., -360., 125.5] {
            c.set_turn(&d, "Ребро эскиза 1", a);
            c.input.mode = Mode::Component;
            c.input.name = "Ось".into();
            let next = c.operation(&d)?;
            assert_eq!(next.file_format(), "solidarcad.sketch/44");
            let next = reopen(&next)?;
            let p = &next.parts[0];
            assert_eq!(p.spec.component.group, "Ось");
            near(p.volume, 1000. * std::f64::consts::PI * a.abs() / 360.);
            if a.abs() == 90. {
                let (lo, hi) = p.body()?.bounds()?;
                near(hi[index], if a * sign > 0. { 10. } else { 0. });
                near(lo[index], if a * sign < 0. { -10. } else { 0. });
            }
            let edit = Command::new(&next, None, Some((0, None)))?;
            near(edit.spin_angle(), a);
        }
    }
    Ok(())
}

#[test]
fn revolution_body_edge_join_cut_edit() -> Result<()> {
    let source = doc();
    let stock = start(&source, 0).operation(&source)?;
    let delta = 32. * std::f64::consts::PI;
    for (angle, mode, volume) in [
        (90., Mode::Cut, 1000. - delta),
        (-90., Mode::Join, 1000. + delta),
    ] {
        let mut c = start(&stock, 1);
        c.input.automatic = true;
        c.input.params.revolution = Some(Default::default());
        c.ensure_axes(&stock);
        let edges = c.body_axes();
        assert_eq!(edges.len(), 4);
        let (name, [a, b]) = edges
            .iter()
            .find(|(_, ends)| ends.iter().all(|p| p[1].abs() < 1e-8))
            .unwrap();
        c.set_turn(&stock, name, angle * (b[0] - a[0]).signum());
        let next = c.operation(&stock)?;
        assert!(c.input.mode == mode);
        let next = reopen(&next)?;
        near(next.parts[0].volume, volume);
        let mut edit = Command::new(&next, None, Some((0, Some(0))))?;
        assert!(edit.is_revolve());
        edit.set_turn(&next, "Ось X эскиза", angle * 0.5);
        let changed = edit.operation(&next)?;
        near(changed.parts[0].volume, (1000. + volume) / 2.);
    }
    Ok(())
}

#[test]
fn revolution_datum_and_moved_component_axes() -> Result<()> {
    let source = doc();
    let mut stock = start(&source, 0);
    stock.input.mode = Mode::Component;
    let mut d = stock.operation(&source)?;
    let mut p = d.parts[0].spec.clone();
    p.component.pose.t[0] = 18.;
    d.parts[0] = Rc::new(p.make()?);
    let mut views = serde_json::to_value(&d.views)?;
    views["nodes"] = json!([
        {"name":"Опорная ось","key":"construct.axis.two_points",
         "args":{"a":{"point":[0,-1,0]},"b":{"point":[12,-1,0]}}},
        {"name":"Нормаль","key":"construct.axis.two_points",
         "args":{"a":{"point":[0,0,0]},"b":{"point":[0,0,10]}}}
    ]);
    d.views = serde_json::from_value(views)?;
    d.solve()?;
    assert_eq!(d.datum_axes().count(), 2);
    let mut c = start(&d, 1);
    c.set_turn(&d, "Опорная ось", 360.);
    let next = c.operation(&d)?;
    near(reopen(&next)?.parts[1].volume, 160. * std::f64::consts::PI);
    let edges = c.body_axes();
    let (name, _) = edges
        .iter()
        .find(|(_, ends)| ends.iter().all(|p| (p[0] - 18.).abs() < 1e-8))
        .expect("Ребро перемещённого компонента");
    c.set_turn(&d, name, 180.);
    near(
        c.operation(&d)?.parts[1].volume,
        224. * std::f64::consts::PI,
    );
    Ok(())
}

#[test]
fn revolution_sketch_axis_follows_source_and_rejects_crossing() -> Result<()> {
    let mut d = doc();
    let section = |y: f64| {
        sketch(
            2,
            json!([
                ["line",{"points":[[0,y],[10,y]],"construction":true}],
                ["rectangle.two_point",{"p0":[2,2],"p1":[6,6],"connect":false}]
            ]),
        )
    };
    d.sketches[1] = section(0.);
    let mut c = start(&d, 1);
    c.set_turn(&d, "Ребро эскиза 1", 180.);
    let mut next = c.operation(&d)?;
    near(next.parts[0].volume, 64. * std::f64::consts::PI);
    next.sketches[1] = section(-1.);
    next.solve()?;
    near(next.parts[0].volume, 80. * std::f64::consts::PI);
    next.sketches[1] = section(4.);
    assert!(next.solve().is_err());
    Ok(())
}

#[test]
fn planar_face_source_joins_cuts_and_edits_without_sketch() -> Result<()> {
    let d = doc();
    let mut stock = auto(&d, 0);
    stock.input.linked = false;
    let mut d = stock.operation(&d)?;
    d.sketches.clear();
    let mut c = Command::new(&d, None, None)?;
    c.select_face(&d, 0, upper(&d))?;
    assert_eq!(c.input.selected, vec![0]);
    near(c.profiles[0].area, 100.);
    for (len, volume) in [(4., 1400.), (-3., 700.)] {
        c.input.params.set_distance(0, len);
        let out = reopen(&c.operation(&d)?)?;
        near(out.parts[0].volume, volume);
        assert!(out.sketches.is_empty());
        let mut edit = Command::new(&out, None, Some((0, Some(0))))?;
        edit.input.params.set_distance(0, 2.);
        near(edit.operation(&out)?.parts[0].volume, 1200.);
    }
    Ok(())
}
#[test]
fn planar_face_source_keeps_circular_hole_and_pose() -> Result<()> {
    let profile = sketch(
        1,
        json!([
            ["circle.center",{"center":[0,0],"radius":10,"connect":false}],
            ["circle.center",{"center":[0,0],"radius":5,"connect":false}]
        ]),
    );
    let mut d = Document {
        sketches: vec![profile],
        ..Default::default()
    };
    let mut c = Command::new(&d, Some(0), None)?;
    c.toggle(
        c.profiles
            .iter()
            .position(|p| !p.region.holes.is_empty())
            .unwrap(),
    );
    d = c.operation(&d)?;
    let mut s = d.parts[0].spec.clone();
    s.component.pose.t = [15., 32., 7.];
    d.parts[0] = Rc::new(s.make()?);
    let mut c = Command::new(&d, None, None)?;
    let side = d.parts[0]
        .mesh
        .tri_face
        .iter()
        .copied()
        .find(|&id| Support::pick(&d.parts[0].mesh, id).is_err())
        .unwrap();
    assert!(c.select_face(&d, 0, side).is_err());
    c.select_face(&d, 0, upper(&d))?;
    assert_eq!(c.profiles[0].region.holes.len(), 1);
    c.input.automatic = false;
    c.input.mode = Mode::Component;
    c.input.params.set_distance(0, 4.);
    let out = reopen(&c.operation(&d)?)?;
    near(out.parts[1].volume, 300. * std::f64::consts::PI);
    let (a, b) = out.parts[1].world_box().unwrap();
    for (actual, expected) in a
        .into_iter()
        .zip([5., 22., 17.])
        .chain(b.into_iter().zip([25., 42., 21.]))
    {
        near(actual, expected);
    }
    Ok(())
}

#[test]
fn planar_face_selection_shares_plane_and_toggles_without_changing_stock() -> Result<()> {
    let source = doc();
    let mut stock = auto(&source, 0);
    stock.input.linked = false;
    let mut d = stock.operation(&source)?;
    let mut copy = d.parts[0].spec.clone();
    copy.model_id = d.next_id();
    copy.component.pose.t[0] += 30.;
    d.parts.push(Rc::new(copy.make()?));
    let mut c = Command::new(&d, None, None)?;
    let top = upper(&d);
    let other = d.parts[0].mesh.tri_face.iter().copied().find(|&id| id != top).unwrap();
    c.select_face(&d, 0, top)?;
    assert!(c.select_face(&d, 0, other).is_err());
    c.select_face(&d, 1, top)?;
    assert_eq!(c.input.selected.len(), 2);
    near(c.profiles[1].area, 100.);
    c.select_face(&d, 1, top)?;
    assert_eq!(c.input.selected, vec![0]);
    near(d.parts[0].volume, 1000.);
    near(d.parts[1].volume, 1000.);
    Ok(())
}
