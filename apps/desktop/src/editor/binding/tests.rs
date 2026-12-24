use super::*;

fn editor() -> Result<Editor> {
    let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
    e.navigate(WorkspaceMode::Model);
    e.doc = Document::default();
    let mut s = Profile {
        model_id: 1,
        tool: Tool::Rect,
        points: vec![[0., 0.], [40., 20.]],
        depth: 10.,
        ..Default::default()
    };
    let raw = s.make()?;
    let mesh = raw.local();
    let key = (0..mesh.edges.len())
        .filter_map(|i| detail::EdgeKey::from(mesh, i).ok())
        .find(|e| topology::same(e.mid, [20., 20., 10.]))
        .unwrap();
    s.insert_detail(Detail {
        id: 0,
        after: 0,
        disabled: false,
        expressions: Default::default(),
        kind: Kind::Finish {
            round: false,
            edges: vec![key],
            size: 2.,
            options: Default::default(),
        },
    });
    e.doc.parts.push(Rc::new(s.make()?));
    e.doc.selected = Some(0);
    e.doc.solve()?;
    Ok(e)
}
fn missing(e: &mut Editor) -> Result<()> {
    let mut s = e.doc.parts[0].spec.clone();
    s.tool = Tool::Poly;
    s.points = vec![[0., 0.], [40., 0.], [40., 12.], [0., 20.]];
    let mut d = e.doc.clone();
    let err = d.edit_profile(0, s).err().ok_or("Ожидалась потеря ребра")?;
    let issue = failure(&*err).unwrap_or_else(|| panic!("{err}"));
    assert_eq!(issue.slot, Slot::Edge(0));
    assert_eq!(issue.key, [1, e.doc.parts[0].spec.details[0].id]);
    e.offer_binding(&*err);
    assert!(e.binding.is_some(), "{}", e.message);
    Ok(())
}
fn pick_at(p: &mut Picker, pt: [f32; 3]) -> Result<Pick> {
    p.camera = Camera {
        yaw: 0.,
        tilt: 0.,
        ..Default::default()
    };
    let (a, b) = p.scene.body_bounds(None).unwrap();
    let proj = view::Projection::new(p.camera, [800., 640.], a, b);
    let r = Rect::from_min_size(pos2(52., 9.), vec2(800., 640.));
    let [x, y, _] = proj.point(pt);
    Ok(p.pick(proj, r, r.min + vec2(x, y)).ok_or("Нет попадания")?)
}
#[test]
fn timeline_repair_edge_in_trial_with_undo_and_save() -> Result<()> {
    let mut e = editor()?;
    let old = e.doc.bytes()?;
    let id = e.doc.parts[0].spec.details[0].id;
    missing(&mut e)?;
    let mut p = e.binding.take().unwrap();
    assert_eq!(e.doc.bytes()?, old);
    assert!(e.undo.is_empty());
    assert!(p.scene.parts[0].spec.last_active().is_none());
    assert!((p.scene.parts[0].volume - 6400.).abs() < 1e-4);
    assert!(pick_at(&mut p, [20., 6., 10.]).is_err());
    p.selected = Some(pick_at(&mut p, [20., 0.1, 10.])?);
    e.finish_binding(&p)?;
    assert_eq!(e.undo.len(), 1);
    let check = |doc: &Document| {
        let p = &doc.parts[0];
        assert!((p.volume - 6320.).abs() < 1e-4, "{}", p.volume);
        assert_eq!(p.spec.details.len(), 1);
        assert_eq!(p.spec.details[0].id, id);
    };
    check(&e.doc);
    check(&File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?);
    e.travel(false);
    assert_eq!(e.doc.bytes()?, old);
    e.travel(true);
    check(&e.doc);
    Ok(())
}
#[test]
fn timeline_repair_cancel_preserves_original_and_draft() -> Result<()> {
    let mut e = editor()?;
    let old = e.doc.bytes()?;
    e.edit(Some(0), Tool::Rect);
    missing(&mut e)?;
    let ctx = Context::default();
    let input = RawInput {
        events: vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| e.workbench(ctx));
    assert!(e.binding.is_none() && e.draft.is_some());
    assert_eq!(e.doc.bytes()?, old);
    assert!(e.undo.is_empty());
    Ok(())
}
#[test]
fn timeline_repair_face_keeps_feature_and_rebuilds_following_cut() -> Result<()> {
    let mut e = editor()?;
    e.doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/face-demo.sldrcad"
    ))?;
    let mut s = e.doc.parts[0].spec.clone();
    let (v, id) = (e.doc.parts[0].volume, s.features[0].id);
    s.features[0].frame[3][2] += 123.;
    s.features[0].outer_support = false;
    s.features[0].reserve = None;
    let err = e.replace_part(0, s).unwrap_err();
    let mut p = e.binding.take().unwrap_or_else(|| panic!("{err}"));
    assert_eq!(p.issue.slot, Slot::Face);
    p.selected = Some(pick_at(&mut p, [0., 0., 0.])?);
    e.finish_binding(&p)?;
    assert!((e.doc.parts[0].volume - v).abs() < 0.001);
    let s = &e.doc.parts[0].spec;
    assert_eq!(s.features[0].id, id);
    assert_eq!(s.features.len(), 2);
    Ok(())
}

#[test]
fn timeline_manual_repair_parked_step_replays_to_end_only_on_apply() -> Result<()> {
    let mut e = editor()?;
    e.doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/face-demo.sldrcad"
    ))?;
    let s = &e.doc.parts[0].spec;
    let key = [s.model_id, s.features[0].id];
    let last = s.features[1].id;
    let volume = e.doc.parts[0].volume;
    let n = e.doc.build_range().1;
    e.roll_build(0)?;
    let parked = e.doc.bytes()?;
    e.replace_binding(key, Slot::Face);
    let mut p = e.binding.take().expect("Ожидался выбор грани");
    assert_eq!(parked, e.doc.bytes()?);
    p.selected = Some(pick_at(&mut p, [0., 0., 10.])?);
    e.finish_binding(&p)?;
    assert_eq!(e.doc.build_range(), (Some(n), n));
    let body = &e.doc.parts[0];
    assert_eq!(body.spec.features[1].id, last);
    assert!((body.volume - volume).abs() < 0.001);
    e.travel(false);
    assert_eq!(parked, e.doc.bytes()?);
    Ok(())
}
