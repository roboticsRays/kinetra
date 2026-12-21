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
#[test]
fn drag_device_and_label_on_third_sheet() -> Result<()> {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let ctx = Context::default();
    theme(&ctx);
    e.open_drawing(PROJECT);
    e.sheet.page = 2;
    let frame = |e: &mut Editor, events: Vec<Event>| {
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
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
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
    let mut shifts = Layout::new();
    shifts.insert(key.into(), [x - at[0], wire - at[1]]);
    let (trial, hits) = diagram.render(&c, &shifts)?;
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
        2,
        false,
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
        1,
        false,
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
