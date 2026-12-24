use super::*;

const PROJECT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/ArduinoDrawing/project.sldrproj"
);

fn center(sheet: &Sheet, key: &str) -> Pt {
    sheet
        .diagram
        .as_ref()
        .unwrap()
        .targets
        .iter()
        .find(|t| t.key == key)
        .unwrap()
        .bounds
        .center()
}
fn open_page(
    page: usize,
) -> Result<(
    tempfile::TempDir,
    Editor,
    Rect,
    impl Fn(&mut Editor, Vec<Event>) -> eframe::egui::FullOutput,
)> {
    // Concurrent editors of the same assembly must respect the team checkout.
    // Give each interaction test its own writable project and lock directory.
    let project = tempfile::tempdir()?;
    let source = std::path::Path::new(PROJECT).parent().unwrap();
    std::fs::create_dir(project.path().join("Arduino"))?;
    for file in [
        "project.sldrproj",
        "Сборка.sldrcad",
        "Фланец.sldrcad",
        "Arduino/Blink.ino",
        "Arduino/Blink.sldrcircuit",
        "Arduino/ServoKnob.ino",
        "Arduino/ServoKnob.sldrcircuit",
    ] {
        std::fs::copy(source.join(file), project.path().join(file))?;
    }
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let ctx = Context::default();
    theme(&ctx);
    e.open_drawing(&project.path().join("project.sldrproj").to_string_lossy());
    e.sheet.page = page;
    let frame = move |e: &mut Editor, events: Vec<Event>| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 960.))),
                events,
                ..Default::default()
            },
            |ctx| e.workbench(ctx),
        )
    };
    frame(&mut e, vec![]);
    let output = frame(&mut e, vec![]);
    let rect = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Rect(r)
                if r.fill == Color32::WHITE
                    && r.rect.width() > 300.
                    && (r.rect.aspect_ratio() - 210. / 297.).abs() < 0.01 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("electrical page");
    Ok((project, e, rect, frame))
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn drag_device_and_label_on_third_sheet() -> Result<()> {
    let (_project, mut e, rect, frame) = open_page(2)?;
    let drag = |e: &mut Editor, key: &str, delta: Pt| {
        let at = center(e.sheet.current().unwrap(), key);
        let scale = rect.width() / 210.;
        let p = rect.min + vec2(at[0] as f32, at[1] as f32) * scale;
        let to = p + vec2(delta[0] as f32, delta[1] as f32) * scale;
        let before = e.doc.drawing.clone();
        frame(e, vec![Event::PointerMoved(p), press(p, true)]);
        frame(e, vec![Event::PointerMoved(to)]);
        assert!(
            before == e.doc.drawing,
            "preview must not create undo records"
        );
        frame(e, vec![Event::PointerMoved(to), press(to, false)]);
        frame(e, vec![]);
    };
    let board = "M1:Сервопривод MG996R:body";
    let label = "M1:Сервопривод MG996R:name";
    let old = e.sheet.current().unwrap();
    let a = center(old, board);
    let b = center(old, label);
    let baseline = old.paths.clone();
    let sibling = e.sheet.cache.as_ref().unwrap().2.more[0].paths.clone();
    let scenes = e.code.circuits()?;
    drag(&mut e, board, [-22., 8.]);
    let moved = e.sheet.current().unwrap();
    assert_eq!(center(moved, board), [a[0] - 22., a[1] + 8.]);
    assert_eq!(center(moved, label), [b[0] - 22., b[1] + 8.]);
    assert_ne!(baseline, moved.paths);
    drag(&mut e, label, [3., -15.]);
    let moved = e.sheet.current().unwrap();
    assert_eq!(center(moved, label), [b[0] - 19., b[1] - 7.]);
    assert_eq!(center(moved, board), [a[0] - 22., a[1] + 8.]);
    let adjusted = e.doc.drawing.clone();
    let svg = moved.svg();
    assert_eq!(e.sheet.cache.as_ref().unwrap().2.more[0].paths, sibling);
    assert_eq!(e.code.circuits()?, scenes);
    let doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
    let reopened = Sheet::packet(
        &doc,
        &doc.drawing,
        &mut layout::Projections::default(),
        &e.code,
    )?;
    assert_eq!(reopened.more[1].svg(), svg);
    drag(&mut e, board, [0., 160.]);
    assert!(e.doc.drawing == adjusted, "the stamp is off limits");
    e.travel(false);
    frame(&mut e, vec![]);
    assert_eq!(
        center(e.sheet.current().unwrap(), label),
        [b[0] - 22., b[1] + 8.]
    );
    e.travel(false);
    frame(&mut e, vec![]);
    assert_eq!(e.sheet.current().unwrap().paths, baseline);
    e.travel(true);
    frame(&mut e, vec![]);
    e.travel(true);
    frame(&mut e, vec![]);
    assert!(adjusted == e.doc.drawing);
    let out = frame(&mut e, vec![]);
    let reset = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text().contains("Авторас") => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
        .expect("automatic placement");
    frame(&mut e, vec![Event::PointerMoved(reset), press(reset, true)]);
    frame(&mut e, vec![press(reset, false)]);
    assert!(e.doc.drawing.circuit_layouts.is_empty());
    assert_eq!(e.sheet.current().unwrap().paths, baseline);
    Ok(())
}

#[test]
fn reroute_around_caption_on_a_straight_wire() -> Result<()> {
    let scene = Scene::blink();
    let mut c = Settings::default();
    let sheet = create(&scene, "Blink", &c, 0, 1, 1)?;
    let diagram = sheet.diagram.as_ref().unwrap();
    let key = "R1:Резистор:value";
    let at = center(&sheet, key);
    let run = sheet
        .paths
        .iter()
        .flat_map(|(_, p)| p.windows(2))
        .filter(|p| p[0][1] == p[1][1] && p[0][1] > 30. && p[0][1] < 130.)
        .max_by(|a, b| {
            (a[1][0] - a[0][0])
                .abs()
                .total_cmp(&(b[1][0] - b[0][0]).abs())
        })
        .unwrap();
    let wire = run[0][1];
    let x = (run[0][0] + run[1][0]) * 0.5;
    let mut shifts = Layout::default();
    shifts.offsets.insert(key.into(), [x - at[0], wire - at[1]]);
    let (trial, hits, _) = diagram.render(&c, &shifts)?;
    let label = hits.iter().find(|t| t.key == key).unwrap();
    for (_, line) in &trial.paths {
        for p in line.windows(2) {
            let bounds = Bounds {
                lo: std::array::from_fn(|i| p[0][i].min(p[1][i])),
                hi: std::array::from_fn(|i| p[0][i].max(p[1][i])),
            };
            assert!(!label.bounds.overlaps(bounds), "wire through the label");
        }
    }
    assert_ne!(trial.paths, sheet.paths);
    c.circuit_layouts.insert("Blink".into(), shifts);
    let saved = create(&scene, "Blink", &c, 0, 1, 1)?;
    assert_eq!(trial.paths, saved.paths);
    assert_eq!(center(&saved, key), [x, wire]);
    Ok(())
}

#[test]
fn separate_crossing_and_tee_have_different_connectivity() -> Result<()> {
    let mut cross = Sheet::blank();
    let horizontal = [
        Terminal::new([35., 60.], Some(0), LEFT),
        Terminal::new([175., 60.], Some(0), RIGHT),
    ];
    let vertical = [
        Terminal::new([105., 15.], Some(1), UP),
        Terminal::new([105., 115.], Some(1), DOWN),
    ];
    routing::connect(
        &mut cross,
        &[horizontal[0], horizontal[1], vertical[0], vertical[1]],
        &[],
        &["x".into(), "y".into()],
        false,
        &BTreeMap::new(),
    )?;
    assert_eq!(
        cross.paths.len(),
        2,
        "a crossing must not create a junction"
    );
    assert_eq!(cross.paths[0].1, vec![[35., 60.], [175., 60.]]);
    assert_eq!(cross.paths[1].1, vec![[105., 15.], [105., 115.]]);
    let mut branched = Sheet::blank();
    routing::connect(
        &mut branched,
        &[
            horizontal[0],
            horizontal[1],
            Terminal::new([105., 115.], Some(0), DOWN),
        ],
        &[],
        &["branch".into()],
        false,
        &BTreeMap::new(),
    )?;
    assert!(
        branched
            .paths
            .iter()
            .any(|(_, p)| p == &[[105., 60.], [105., 115.]])
    );
    assert!(
        branched
            .paths
            .iter()
            .any(|(_, p)| p.len() > 8 && p.iter().all(|[x, y]| (x - 105.).hypot(y - 60.) <= 0.81))
    );
    Ok(())
}

#[test]
fn rotate_and_edit_wires_on_paper() -> Result<()> {
    let (_project, mut e, rect, frame) = open_page(1)?;
    let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * (rect.width() / 210.);
    let pointer = |e: &mut Editor, a: Pt, b: Pt| {
        let old = e.doc.drawing.clone();
        frame(e, vec![Event::PointerMoved(pos(a)), press(pos(a), true)]);
        frame(e, vec![Event::PointerMoved(pos(b))]);
        assert!(old == e.doc.drawing);
        frame(e, vec![Event::PointerMoved(pos(b)), press(pos(b), false)]);
        frame(e, vec![]);
    };
    let key = |e: &mut Editor, key: Key| {
        for pressed in [true, false] {
            frame(
                e,
                vec![Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
    };
    let scenes = e.code.circuits()?;
    let sibling = e.sheet.cache.as_ref().unwrap().2.more[1].paths.clone();
    let old = e.sheet.current().unwrap();
    let wire = old
        .diagram
        .as_ref()
        .unwrap()
        .wires
        .iter()
        .find(|w| w.points.len() == 2 && w.points[0][0] == w.points[1][0])
        .unwrap()
        .clone();
    let middle = [
        wire.points[0][0],
        (wire.points[0][1] + wire.points[1][1]) / 2.,
    ];
    let x = middle[0] - 14.;
    let mid = [x, middle[1]];
    let a = [x, wire.points[0][1]];
    let b = [x, wire.points[1][1]];
    let path = |e: &Editor| {
        e.sheet
            .current()
            .unwrap()
            .diagram
            .as_ref()
            .unwrap()
            .wires
            .iter()
            .find(|w| w.key == wire.key)
            .unwrap()
            .points
            .clone()
    };
    pointer(&mut e, middle, mid);
    assert_eq!(path(&e), vec![wire.points[0], a, b, wire.points[1]]);
    let two = e.doc.drawing.clone();
    pointer(&mut e, mid, [12., mid[1]]);
    assert!(
        two == e.doc.drawing,
        "an invalid drop must not replace the route"
    );
    let temp = pos([x - 9., mid[1]]);
    frame(
        &mut e,
        vec![Event::PointerMoved(pos(mid)), press(pos(mid), true)],
    );
    frame(&mut e, vec![Event::PointerMoved(temp)]);
    key(&mut e, Key::Escape);
    frame(&mut e, vec![press(temp, false)]);
    assert!(two == e.doc.drawing, "escape must cancel the preview");
    pointer(&mut e, mid, mid);
    pointer(&mut e, mid, mid);
    assert_eq!(path(&e), vec![wire.points[0], a, mid, b, wire.points[1]]);
    let moved = [x - 9., mid[1] + 2.];
    pointer(&mut e, mid, moved);
    assert!(path(&e).contains(&moved));
    key(&mut e, Key::Delete);
    assert!(
        two == e.doc.drawing,
        "delete should release the temporary elbows"
    );
    e.travel(false);
    frame(&mut e, vec![]);
    assert!(path(&e).contains(&moved));
    e.travel(false);
    frame(&mut e, vec![]);
    assert!(path(&e).contains(&mid));
    e.travel(false);
    frame(&mut e, vec![]);
    assert!(two == e.doc.drawing);
    let r = "R1:Резистор:body";
    let p = center(e.sheet.current().unwrap(), r);
    pointer(&mut e, p, p);
    key(&mut e, Key::R);
    assert_eq!(e.doc.drawing.circuit_layouts["Blink"].turns[r], 1);
    let points = path(&e);
    assert_ne!(points[0], wire.points[0]);
    assert!(points.contains(&a) && points.contains(&b));
    assert_eq!(points.last(), wire.points.last());
    assert_eq!(e.sheet.cache.as_ref().unwrap().2.more[1].paths, sibling);
    assert_eq!(e.code.circuits()?, scenes);
    let doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
    let reopened = Sheet::packet(
        &doc,
        &doc.drawing,
        &mut layout::Projections::default(),
        &e.code,
    )?;
    assert_eq!(e.sheet.current().unwrap().svg(), reopened.more[0].svg());
    for _ in 0..3 {
        key(&mut e, Key::R);
    }
    assert!(two == e.doc.drawing);
    Ok(())
}

#[test]
fn quarter_turns_keep_pins_and_captions_attached() -> Result<()> {
    let c = Settings::default();
    let sheet = create(&Scene::blink(), "Blink", &c, 0, 1, 1)?;
    let d = sheet.diagram.as_ref().unwrap();
    let board = "A1:Arduino Uno R3:body";
    let mut layout = Layout::default();
    layout
        .offsets
        .insert("A1:Arduino Uno R3:name".into(), [1., 0.]);
    for turn in 1..4 {
        layout.turns.insert(board.into(), turn);
        let (page, targets, wires) = d.render(&c, &layout)?;
        assert_eq!(wires.len(), d.wires.len());
        let b = targets.iter().find(|t| t.key == board).unwrap().bounds;
        let width = b.hi[0] - b.lo[0];
        let height = b.hi[1] - b.lo[1];
        assert_eq!(if turn == 2 { width } else { height }, 55.);
        assert!(
            page.texts
                .iter()
                .any(|(_, _, text, v)| text == "Конт." && *v == (turn % 2 != 0))
        );
        assert!(
            page.texts
                .iter()
                .any(|(_, _, text, v)| text == "Arduino Uno R3" && !*v)
        );
        for w in wires {
            assert!(
                w.points
                    .windows(2)
                    .all(|p| p[0] != p[1] && (p[0][0] == p[1][0] || p[0][1] == p[1][1]))
            );
            if w.key.contains("A1.") {
                let start = w.points[0];
                assert!(b.pad(2.001).inside(start) && !b.pad(1.999).inside(start));
            }
        }
    }
    Ok(())
}

#[test]
fn moving_a_branch_slides_the_tee_without_bending_the_trunk() -> Result<()> {
    let mut sheet = Sheet::blank();
    let pins = [
        Terminal::new([35., 60.], Some(0), LEFT),
        Terminal::new([175., 60.], Some(0), RIGHT),
        Terminal::new([105., 115.], Some(0), DOWN),
    ];
    let route = BTreeMap::from([("net#2".into(), vec![[125., 60.], [125., 115.]])]);
    let wires = routing::connect(&mut sheet, &pins, &[], &["net".into()], false, &route)?;
    assert_eq!(wires[0].points, vec![[35., 60.], [175., 60.]]);
    assert_eq!(
        wires[1].points,
        vec![[125., 60.], [125., 115.], [105., 115.]]
    );
    assert!(
        sheet
            .paths
            .iter()
            .any(|(_, p)| p.len() > 8 && p.iter().all(|[x, y]| (x - 125.).hypot(y - 60.) <= 0.81))
    );
    for bad in [[35., 60.], [215., 80.], [0., 0.]] {
        let route = BTreeMap::from([("net#2".into(), vec![bad])]);
        assert!(
            routing::connect(
                &mut Sheet::blank(),
                &pins,
                &[],
                &["net".into()],
                false,
                &route
            )
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn open_legacy_and_routed_examples() -> Result<()> {
    for name in ["Layout.sldrcad", "Wires.sldrcad"] {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.open_drawing(&PROJECT.replace("project.sldrproj", name));
        e.prepare_sheet();
        let sheet = &e.sheet.cache.as_ref().expect("two Arduino pages").2;
        assert_eq!(sheet.more.len(), 1);
        for page in [sheet, &sheet.more[0]] {
            let d = page.diagram.as_deref().unwrap();
            assert!(!d.stale, "{} in {name}", d.name);
            let layout = &e.doc.drawing.circuit_layouts[&d.name];
            assert!(!layout.offsets.is_empty());
            assert_eq!(layout.routes.is_empty(), name == "Layout.sldrcad");
            assert_eq!(layout.turns.is_empty(), name == "Layout.sldrcad");
            if d.name == "ServoKnob" {
                let mut turned = Layout::default();
                turned.turns.insert("M1:Сервопривод MG996R:body".into(), 3);
                let (paper, _, _) = d.render(&e.doc.drawing, &turned)?;
                assert!(paper.texts.iter().any(|(_, _, s, v)| s == "M" && !*v));
                assert!(paper.texts.iter().any(|(_, _, s, v)| s == "SIG" && *v));
            }
            for (key, points) in &layout.routes {
                let Some(w) = d.wires.iter().find(|w| w.key == *key) else {
                    panic!("Missing {key} among {:?}", d.wires);
                };
                assert!(points.iter().all(|p| w.points.contains(p)));
            }
        }
    }
    Ok(())
}
