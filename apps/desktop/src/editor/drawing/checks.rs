use super::*;

fn sample(name: &str) -> Document {
    File::load(&format!(
        "{}/../../examples/{name}.sldrcad",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[test]
fn fonts_are_portable_and_sizes_are_cap_heights() {
    for font in [Lettering::A, Lettering::B] {
        let mut sheet = Sheet::blank();
        sheet.font = font;
        let s = "Плита № 1 · Ø6 ±0,1 · 45° × ⌀";
        sheet.text(70., 35., 3.5, s);
        sheet.cell(80., 55., 12., 5., s);
        assert!((font.width(s, sheet.texts[1].1) - 12.).abs() < 1e-5);
        let svg = sheet.svg();
        assert!(svg.contains("data:font/ttf;base64,") && svg.contains(font.name()));
        let bytes = sheet.pdf().unwrap();
        assert!(bytes.windows(font.bytes().len()).any(|p| p == font.bytes()));
        let face = font.face();
        let h = face
            .glyph_bounding_box(face.glyph_index('Н').unwrap())
            .unwrap()
            .y_max as f64;
        assert_eq!(h, font.cap());
    }
}

#[test]
fn flange_holes_pitch_and_drawing_roundtrip() -> Result<()> {
    let mut doc = sample("flange");
    let s = Sheet::build(&doc, &doc.drawing)?;
    for text in ["8×Ø10", "Ø110", "Ø90", "Ø30", "44", "12", "22"] {
        assert_eq!(
            s.labels.iter().filter(|l| l.text == text).count(),
            1,
            "{text}"
        );
    }
    assert!(s.labels.iter().all(|l| l.text != "110"));
    let c = &mut doc.drawing;
    c.font = Lettering::A;
    c.placement.shift = [7., -2.];
    c.placement.spacing = [33., 38.];
    c.adjustment(Tag::Diameter(1, 30000)).hidden = true;
    c.measurements.push(Dimension {
        links: [None; 2],
        lost: false,
        view: 1,
        metric: Metric::Linear {
            a: [-45., 0.],
            b: [45., 0.],
            vertical: false,
        },
        offset: [0., 20.],
    });
    c.measurements.push(Dimension {
        links: [None; 2],
        lost: false,
        view: 1,
        metric: Metric::Circle {
            center: [0.; 2],
            radius: 24.,
            radial: true,
        },
        offset: [65., -40.],
    });
    for pen in 0..PENS.len() {
        let y = 120. + pen as f64 * 8.;
        c.lines.push(PaperLine {
            a: [305., y],
            b: [360., y],
            pen: pen as u8,
        });
    }
    let restored = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    assert!(restored.drawing == doc.drawing);
    let mut c = restored.drawing.clone();
    c.scale = 6;
    let s = Sheet::build(&restored, &c)?;
    assert_eq!(s.frame.unwrap().s, 0.5);
    assert!(
        s.labels
            .iter()
            .any(|l| l.text == "90" && l.tag == Tag::Manual(0))
    );
    assert!(s.labels.iter().any(|l| l.text == "R24"));
    assert!(s.labels.iter().all(|l| l.text != "Ø30" && l.text != "Ø48"));
    let svg = s.svg();
    let pdf = s.pdf()?;
    let pdf = String::from_utf8_lossy(&pdf);
    for (i, p) in PENS.iter().enumerate() {
        assert!(s.paths.iter().any(|l| l.0 == i as u8));
        if !p.dash().is_empty() {
            assert!(pdf.contains(&format!("{} w [{}] 0 d", p.width, p.dash())));
            assert!(svg.contains(&format!("stroke-dasharray=\"{}\"", p.dash())));
        }
    }
    Ok(())
}

#[test]
fn projection_alignment_and_cut_remain_linked() -> Result<()> {
    let d = sample("section");
    let mut c = d.drawing.clone();
    c.placement.spacing = [42., 37.];
    c.placement.shift = [-7., 2.];
    let s = Sheet::build(&d, &c)?;
    let f = s.frame.unwrap();
    assert_eq!(f.point(0, [3., 5.])[0], f.point(1, [3., 2.])[0]);
    assert_eq!(f.point(0, [3., 5.])[1], f.point(2, [-2., 5.])[1]);
    assert_eq!(f.side - f.r, 42.);
    for i in 0..3 {
        let p = [2., 4.];
        assert!(dimensions::distance(f.model(i, f.point(i, p)), p) < 1e-6);
    }
    c.placement.top_view = false;
    c.placement.left_view = false;
    assert!(Sheet::build(&d, &c)?.frame.unwrap().visible[1]);
    c.cut.mode = 0;
    let s = Sheet::build(&d, &c)?;
    assert_eq!(s.frame.unwrap().visible, [true, false, false]);
    assert!(s.snaps.iter().all(|(i, _)| *i == 0));
    assert!(s.labels.iter().all(|l| l.text != "64"));
    Ok(())
}

#[test]
fn shared_hole_and_pin_pattern_gets_one_pitch_dimension() -> Result<()> {
    let d = sample("mated");
    let s = Sheet::build(&d, &d.drawing)?;
    assert_eq!(s.labels.iter().filter(|l| l.text == "Ø36").count(), 1);
    for (i, a) in s.labels.iter().enumerate() {
        for b in &s.labels[..i] {
            assert!(
                (0..2).any(|k| (b.at[k] - a.at[k]).abs() > a.half[k] + b.half[k]),
                "{} / {}",
                a.text,
                b.text
            );
        }
    }
    Ok(())
}

#[test]
fn workbench_places_moves_and_undoes_a_dimension() -> Result<()> {
    exercise_sheet_tools(SheetExercise::Standard)
}

#[test]
fn workbench_traces_and_drags_compound_sections() -> Result<()> {
    exercise_sheet_tools(SheetExercise::Compound)
}

#[test]
fn workbench_draws_and_edits_local_sections() -> Result<()> {
    exercise_sheet_tools(SheetExercise::Local)
}
enum SheetExercise {
    Standard,
    Compound,
    Local,
}

fn exercise_sheet_tools(scenario: SheetExercise) -> Result<()> {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let ctx = Context::default();
    theme(&ctx);
    e.open_drawing(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/flange.sldrcad"
    ));
    let frame = |e: &mut Editor, events: Vec<Event>| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.))),
                events,
                ..Default::default()
            },
            |ctx| e.workbench(ctx),
        )
    };
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let click = |e: &mut Editor, p: Pos2| {
        frame(e, vec![Event::PointerMoved(p), press(p, true)]);
        frame(e, vec![press(p, false)]);
    };
    let button = |e: &mut Editor, text: &str| {
        frame(e, vec![]);
        let out = frame(e, vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() * 0.5),
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing tool {text}"));
        click(e, pos);
    };
    button(&mut e, "Размер");
    let out = frame(&mut e, vec![]);
    let rect = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Rect(r)
                if r.fill == Color32::WHITE
                    && r.rect.width() > 400.
                    && (r.rect.aspect_ratio() - 420. / 297.).abs() < 0.01 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("paper");
    let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * (rect.width() / 420.);
    let f = e.sheet.cache.as_ref().unwrap().2.frame.unwrap();
    let drag = |e: &mut Editor, a: Pos2, b: Pos2| {
        frame(e, vec![Event::PointerMoved(a), press(a, true)]);
        frame(e, vec![Event::PointerMoved(b)]);
        frame(e, vec![press(b, false)]);
    };
    if matches!(scenario, SheetExercise::Local) {
        let at = |q| pos(f.point(0, q));
        button(&mut e, "Местный");
        for q in [[34., 2.], [40., 16.], [53., 15.], [58., -2.], [38., -3.]] {
            click(&mut e, at(q));
        }
        button(&mut e, "Замкнуть границу");
        assert_eq!(
            e.doc.drawing.local_cuts.len(),
            1,
            "{} / {}",
            e.sheet.edit.hint(),
            e.message
        );
        let before = e.doc.drawing.clone();
        let initial = &before.local_cuts[0];
        assert_eq!(initial.view, 0);
        assert!((initial.depth - 55.).abs() < 1e-5);
        let p = at(initial.points[1]);
        let to = at([35., 19.]);
        frame(&mut e, vec![Event::PointerMoved(p), press(p, true)]);
        frame(&mut e, vec![Event::PointerMoved(to)]);
        assert!(e.doc.drawing == before, "preview modified the document");
        frame(&mut e, vec![press(to, false)]);
        assert!(
            dimensions::distance(e.doc.drawing.local_cuts[0].points[1], [35., 19.]) < 0.05,
            "{} / {}",
            e.sheet.edit.hint(),
            e.message
        );
        e.travel(false);
        frame(&mut e, vec![]);
        assert!(e.doc.drawing == before);
        let path = &e.sheet.current().unwrap().art.locals[0].boundary;
        let halfway = path
            .wave
            .iter()
            .copied()
            .max_by(|a, b| {
                let nearest = |p| {
                    path.anchors
                        .iter()
                        .map(|&q| dimensions::distance(q, p))
                        .fold(f64::INFINITY, f64::min)
                };
                nearest(*a).total_cmp(&nearest(*b))
            })
            .unwrap();
        for _ in 0..2 {
            click(&mut e, pos(halfway));
        }
        assert_eq!(
            e.doc.drawing.local_cuts[0].points.len(),
            6,
            "{} / {}",
            e.sheet.edit.hint(),
            e.message
        );
        button(&mut e, "Удалить точку");
        assert!(e.doc.drawing == before);
        button(&mut e, "Местный");
        let p = at([-30., 14.]);
        frame(&mut e, vec![Event::PointerMoved(p), press(p, true)]);
        for q in [
            [-27., 25.],
            [-23., 39.],
            [-7., 38.],
            [-6., 22.],
            [-10., 12.],
            [-25., 12.],
            [-30., 14.],
        ] {
            frame(&mut e, vec![Event::PointerMoved(at(q))]);
        }
        frame(&mut e, vec![press(p, false)]);
        assert_eq!(
            e.doc.drawing.local_cuts.len(),
            2,
            "{} / {}",
            e.sheet.edit.hint(),
            e.message
        );
        assert!(e.doc.drawing.local_cuts[1].points.len() >= 3);
        button(&mut e, "Удалить с листа");
        assert!(e.doc.drawing == before);
        e.travel(false);
        assert_eq!(e.doc.drawing.local_cuts.len(), 2);
        return Ok(());
    }
    if matches!(scenario, SheetExercise::Compound) {
        let centre = pos([310., 170.]);
        let key = |e: &mut Editor, key: Key| {
            for pressed in [true, false] {
                frame(
                    e,
                    vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
        };
        button(&mut e, "Ступенчатый");
        for q in [[-49., 0.], [-21., 0.], [-21., 18.]] {
            click(&mut e, pos(f.point(1, q)));
        }
        key(&mut e, Key::Backspace);
        for q in [[-21., 31.8198], [31.8198, 31.8198]] {
            click(&mut e, pos(f.point(1, q)));
        }
        key(&mut e, Key::Enter);
        click(&mut e, pos(f.point(1, [-35., 12.])));
        click(&mut e, centre);
        assert_eq!(
            e.doc.drawing.cuts.len(),
            1,
            "{} / {}",
            e.sheet.edit.hint(),
            e.message
        );
        let initial = e.doc.drawing.cuts[0].clone();
        assert_eq!(initial.kind, placed::Kind::Stepped);
        let original = e.sheet.current().unwrap().svg();
        let from = pos(f.point(1, initial.bends[1]));
        drag(&mut e, from, pos(f.point(1, [8., 22.])));
        let updated = &e.doc.drawing.cuts[0];
        assert!(
            updated.bends[0][0] > 0.,
            "{} / {}",
            e.sheet.edit.hint(),
            e.message
        );
        assert_eq!(updated.bends[0][0], updated.bends[1][0]);
        assert_eq!(updated.bends[1][1], updated.b[1]);
        assert!(e.sheet.current().unwrap().svg() != original);
        e.travel(false);
        assert!(e.doc.drawing.cuts[0] == initial);
        e.travel(false);
        frame(&mut e, vec![]);
        button(&mut e, "Ломаный");
        for q in [[-45., 0.], [0., 0.], [31.8198, 31.8198], [31.8198, 31.8198]] {
            click(&mut e, pos(f.point(1, q)));
        }
        click(&mut e, pos(f.point(1, [-35., 12.])));
        click(&mut e, centre);
        assert_eq!(
            e.doc.drawing.cuts.len(),
            1,
            "{} / {}",
            e.sheet.edit.hint(),
            e.message
        );
        let initial = e.doc.drawing.cuts[0].clone();
        assert_eq!(initial.kind, placed::Kind::Broken);
        drag(
            &mut e,
            pos(f.point(1, [0., 0.])),
            pos(f.point(1, [7., -4.])),
        );
        assert!(
            dimensions::distance(e.doc.drawing.cuts[0].bends[0], initial.bends[0]) > 3.,
            "{} / {}",
            e.sheet.edit.hint(),
            e.message
        );
        e.travel(false);
        assert!(e.doc.drawing.cuts[0] == initial);
        return Ok(());
    }
    for q in [[-45., 0.], [45., 0.], [0., -37.]] {
        click(&mut e, pos(f.point(1, q)));
    }
    assert_eq!(e.doc.drawing.measurements.len(), 1, "{}", e.message);
    assert_eq!(e.doc.drawing.measurements[0].caption(1), "90");
    button(&mut e, "Выбор");
    let at = e
        .sheet
        .cache
        .as_ref()
        .unwrap()
        .2
        .labels
        .iter()
        .find(|l| l.tag == Tag::Manual(0))
        .unwrap()
        .at;
    let p = pos(at);
    let to = p + vec2(6., -14.);
    let old = e.doc.drawing.clone();
    frame(&mut e, vec![Event::PointerMoved(p), press(p, true)]);
    frame(&mut e, vec![Event::PointerMoved(to)]);
    frame(&mut e, vec![press(to, false)]);
    assert!(e.doc.drawing != old, "drag");
    e.travel(false);
    frame(&mut e, vec![]);
    assert!(e.doc.drawing == old && e.sheet.cache.is_some());
    button(&mut e, "Диаметр");
    // The central bore is shared by three bodies. Select a mounting hole
    // with an unambiguous owner for the associative diameter.
    click(&mut e, pos(f.point(1, [50., 0.])));
    click(&mut e, pos(f.point(1, [74., 44.])));
    assert_eq!(
        e.doc.drawing.measurements.len(),
        2,
        "{} / {}",
        e.message,
        e.sheet.edit.hint()
    );
    assert_eq!(e.doc.drawing.measurements[1].caption(1), "Ø10");
    button(&mut e, "Линия");
    click(&mut e, pos([311., 150.]));
    click(&mut e, pos([348., 167.]));
    assert_eq!(e.doc.drawing.lines.len(), 1);
    button(&mut e, "Фрагмент");
    click(&mut e, pos(f.point(1, [45., 0.])));
    let at = pos([310., 180.]);
    click(&mut e, at);
    assert_eq!(e.doc.drawing.details.len(), 1, "{}", e.message);
    let initial = e.doc.drawing.details[0];
    assert!(dimensions::distance(initial.center, [45., 0.]) < 0.01);
    let to = pos([345., 184.]);
    frame(&mut e, vec![Event::PointerMoved(at), press(at, true)]);
    frame(&mut e, vec![Event::PointerMoved(to)]);
    frame(&mut e, vec![press(to, false)]);
    assert!(
        dimensions::distance(e.doc.drawing.details[0].at, [345., 184.]) < 0.01,
        "{}",
        e.message
    );
    e.travel(false);
    assert!(e.doc.drawing.details[0] == initial);
    e.travel(false);
    assert!(e.doc.drawing.details.is_empty());
    // Place without replacing the source projection. A rejected drop over
    // the stamp must keep the placement tool alive.
    button(&mut e, "Разрез");
    for q in [[-45., 0.], [45., 0.], [0., 30.]] {
        click(&mut e, pos(f.point(1, q)));
    }
    assert!(
        e.sheet.edit.hint().contains("центр нового вида"),
        "{}",
        e.sheet.edit.hint()
    );
    click(&mut e, pos([315., 260.]));
    assert!(e.doc.drawing.cuts.is_empty());
    let centre = pos([310., 170.]);
    click(&mut e, centre);
    assert_eq!(
        e.doc.drawing.cuts.len(),
        1,
        "{} / {}",
        e.sheet.edit.hint(),
        e.message
    );
    let cut = &e.doc.drawing.cuts[0];
    assert_eq!(cut.view, 1);
    assert!(!cut.reverse && !cut.slice && cut.a[1].abs() < 0.001 && cut.b[1].abs() < 0.001);
    assert_eq!(e.doc.drawing.cut.mode, 0);
    let to = pos([325., 180.]);
    drag(&mut e, centre, to);
    assert!(
        dimensions::distance(e.doc.drawing.cuts[0].at, [325., 180.]) < 0.01,
        "{}",
        e.message
    );
    button(&mut e, "Сменить направление");
    assert!(e.doc.drawing.cuts[0].reverse);
    let tip = e.sheet.current().unwrap().art.cuts[0].markers.tips[0];
    drag(&mut e, pos(tip), pos([tip[0], tip[1] + 4.]));
    assert!(
        (e.doc.drawing.cuts[0].a[1] + 4.).abs() < 0.01,
        "{}",
        e.message
    );
    e.travel(false);
    assert!(e.doc.drawing.cuts[0].a[1].abs() < 0.001);
    button(&mut e, "Сечение");
    drag(
        &mut e,
        pos(f.point(1, [0., -45.])),
        pos(f.point(1, [0., 45.])),
    );
    click(&mut e, pos(f.point(1, [30., 0.])));
    click(&mut e, pos([308., 100.]));
    assert_eq!(
        e.doc.drawing.cuts.len(),
        2,
        "{} / {}",
        e.sheet.edit.hint(),
        e.message
    );
    assert!(e.doc.drawing.cuts[1].slice && e.doc.drawing.cuts[1].reverse);
    button(&mut e, "Удалить с листа");
    assert_eq!(e.doc.drawing.cuts.len(), 1);
    e.travel(false);
    assert_eq!(e.doc.drawing.cuts.len(), 2);
    Ok(())
}

#[test]
fn centers_and_isolated_ends() -> Result<()> {
    let doc = sample("support");
    let s = Sheet::build(&doc, &doc.drawing)?;
    assert_eq!(
        s.labels
            .iter()
            .filter(|l| matches!(l.tag, Tag::Centers(1, ..)))
            .count(),
        2
    );
    for (i, label) in s.labels.iter().enumerate() {
        if matches!(label.tag, Tag::Diameter(0, _) | Tag::Pitch(0, _)) {
            assert!(label.at[1] < s.frame.unwrap().t - 10., "{}", label.text);
        }
        for other in &s.labels[..i] {
            assert!(
                (0..2).any(
                    |j| (label.at[j] - other.at[j]).abs() > label.half[j] + other.half[j] + 0.5
                ),
                "{} and {}",
                label.text,
                other.text
            );
        }
    }
    let ends = PaperLine {
        a: [35., 50.],
        b: [300., 50.],
        pen: 6,
    }
    .paths();
    assert_eq!(ends.len(), 2);
    assert_eq!(ends[0][0], [35., 50.]);
    assert_eq!(ends[1][1], [300., 50.]);
    Ok(())
}

#[test]
fn arduino_packet_and_sheet_navigation() -> Result<()> {
    let source = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/ArduinoDrawing/project.sldrproj"
    );
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    e.open_drawing(source);
    let first = e.sheet.current().expect("assembly");
    assert!(first.frame.is_some() && first.more.len() == 2);
    assert_eq!(first.more[0].circuit.as_deref(), Some("Blink"));
    assert_eq!(first.more[1].circuit.as_deref(), Some("ServoKnob"));
    for (i, s) in std::iter::once(first).chain(&first.more).enumerate() {
        let has = |value: &str| s.texts.iter().any(|t| t.2 == value);
        assert!(has(&format!("Лист {}", i + 1)) && has("Листов 3"));
        if i > 0 {
            let code = if i == 1 {
                "РБТ.00.000 Э3"
            } else {
                "РБТ.00.000 Э3.1"
            };
            assert!(s.frame.is_none() && has(code) && !has("Сборочный чертеж"));
        }
    }
    assert!(first.more[0].texts.iter().any(|t| t.2 == "330 Ом"));
    let data = first.pdf()?;
    let pdf = String::from_utf8_lossy(&data);
    assert!(pdf.contains("/Count 3"));
    assert_eq!(pdf.matches("/MediaBox [0 0 595.").count(), 2);
    assert_eq!(pdf.matches("/MediaBox [0 0 1190.").count(), 1);

    let ctx = Context::default();
    theme(&ctx);
    let frame = |e: &mut Editor, events: Vec<Event>| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.))),
                events,
                ..Default::default()
            },
            |ctx| e.workbench(ctx),
        )
    };
    let click = |e: &mut Editor, label: &str| {
        frame(e, vec![]);
        let out = frame(e, vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().contains(label) => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"));
        for pressed in [true, false] {
            frame(
                e,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    };
    click(&mut e, "ServoKnob");
    assert_eq!(
        e.sheet.current().unwrap().circuit.as_deref(),
        Some("ServoKnob")
    );
    click(&mut e, "Редактировать схему");
    assert_eq!(e.code.controller_title(), "Arduino Nano");
    e.navigate(WorkspaceMode::Drawing);
    click(&mut e, "Схемы Arduino");
    assert!(
        e.sheet.current().unwrap().more.is_empty() && e.sheet.current().unwrap().frame.is_some()
    );
    click(&mut e, "Схемы Arduino");
    click(&mut e, "Лист с проекциями");
    let s = e.sheet.current().unwrap();
    assert_eq!(s.circuit.as_deref(), Some("Blink"));
    assert_eq!(s.more.len(), 1);
    let empty = Document::default();
    let standalone = Sheet::packet(
        &empty,
        &empty.drawing,
        &mut layout::Projections::default(),
        &e.code,
    )?;
    assert_eq!(standalone.circuit.as_deref(), Some("Blink"));
    assert_eq!(standalone.more.len(), 1);
    e.doc.drawing.spec = true;
    e.prepare_sheet();
    assert!(e.sheet.current().unwrap().circuit.is_none());
    Ok(())
}

#[test]
fn all_arduino_examples_fit_one_sheet_each() -> Result<()> {
    let mut n = 0;
    for dir in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"))? {
        let dir = dir?;
        let path = dir
            .path()
            .join(dir.file_name())
            .with_extension("sldrcircuit");
        if !path.is_file() {
            continue;
        }
        let scene = solidarcad_firmware::Scene::decode(&std::fs::read_to_string(&path)?)?;
        let sheet = electrical::create(&scene, "Проверка", &Settings::default(), 0, 1, 1)?;
        assert!(sheet.more.is_empty());
        assert!(
            sheet
                .paths
                .iter()
                .flat_map(|(_, p)| p)
                .all(|[x, y]| *x >= 20. && *x <= sheet.w - 5. && *y >= 5. && *y <= sheet.h - 5.),
            "{}",
            path.display()
        );
        sheet
            .pdf()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        n += 1;
    }
    assert!(n >= 18);
    Ok(())
}

#[test]
fn mechanical_frame_typography_and_enlargement_roundtrip() -> Result<()> {
    let doc = sample("eskd-housing");
    let c = &doc.drawing;
    let s = Sheet::build(&doc, c)?;
    assert!(!s.art.arrows.is_empty());
    assert!(s.art.reversed.is_some());
    assert!(s.art.frame_end > 30);
    assert!(!s.art.hatch.is_empty());
    assert_eq!(s.texts.iter().filter(|t| t.2 == c.code).count(), 2);
    assert!(s.texts.iter().any(|t| t.2.starts_with("Б (")));
    assert!(s.texts.iter().any(|t| t.2 == c.material && !t.2.is_empty()));
    let detail = c.details[0];
    let detail_edges = |sheet: &Sheet| {
        sheet
            .paths
            .iter()
            .filter(|(k, path)| {
                *k == 1
                    && path
                        .iter()
                        .all(|p| dimensions::distance(*p, detail.at) <= detail.size() + 0.001)
            })
            .count()
    };
    assert!(detail_edges(&s) > 1);
    assert!(s.paths.iter().any(|(pen, pts)| {
        *pen == 3
            && pts
                .iter()
                .all(|p| dimensions::distance(*p, detail.at) <= detail.size() + 0.001)
    }));
    let svg = s.svg();
    assert!(svg.contains("skewX(-15)") && svg.contains("rotate(180)") && svg.contains("#006494"));
    let data = s.pdf()?;
    let pdf = String::from_utf8_lossy(&data);
    assert!(pdf.contains("0.2679492") && pdf.contains("0 0.392157 0.580392 RG"));
    let saved = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    assert_eq!(Sheet::build(&saved, &saved.drawing)?.svg(), svg);
    let mut plain = c.clone();
    plain.finish.inclined = false;
    plain.finish.duplicate = false;
    plain.finish.registers = false;
    plain.finish.blue = false;
    plain.details.clear();
    let simple = Sheet::build(&doc, &plain)?;
    assert!(simple.art.reversed.is_none());
    assert_eq!(detail_edges(&simple), 0);
    assert!(!simple.svg().contains("skewX") && !simple.svg().contains("#006494"));
    assert_eq!(s.frame.unwrap().s, simple.frame.unwrap().s);
    Ok(())
}

#[test]
fn balanced_layout_uses_lower_left_and_clear_dimension_lanes() -> Result<()> {
    let doc = sample("support");
    let s = Sheet::build(&doc, &doc.drawing)?;
    let f = s.frame.unwrap();
    assert_eq!(f.s, 1.);
    let [_, [r, b]] = f.bounds(1);
    assert!(b > s.h - 60. && r + 25. < s.w - 190.);
    let doc = sample("flange");
    let s = Sheet::build(&doc, &doc.drawing)?;
    let f = s.frame.unwrap();
    assert!(
        s.labels
            .iter()
            .any(|l| matches!(l.tag, Tag::Diameter(1, _)) && l.at[1] < f.t - 4.)
    );
    assert!(s.paths.iter().any(|(k, p)| *k == 3
        && p.len() == 2
        && (p[0][0] - (f.l + f.r) * 0.5).abs() < 0.01
        && p[0][1] < f.t));
    Ok(())
}

#[test]
fn separate_sections_keep_source_views_and_direction() -> Result<()> {
    let doc = sample("eskd-cuts");
    let mut c = doc.drawing.clone();
    let mut cache = layout::Projections::default();
    let s = Sheet::compose(&doc, &c, &mut cache, 1)?;
    assert_eq!(s.art.cuts.len(), 3);
    for hit in &s.art.cuts {
        assert!(
            s.paths[hit.paths.clone()].iter().any(|(pen, _)| *pen == 3),
            "missing axis {}",
            hit.index
        );
    }
    for title in ["А–А", "Б–Б (2:1)", "В–В (2:1)"] {
        assert!(s.texts.iter().any(|t| t.2 == title), "{title}");
    }
    let untouched = doc.bytes()?;
    let restored = File::restore(serde_json::from_slice(&untouched)?)?;
    assert_eq!(s.svg(), Sheet::build(&restored, &restored.drawing)?.svg());
    let mut plain = c.clone();
    plain.cuts.clear();
    let plain = Sheet::compose(&doc, &plain, &mut cache, 1)?;
    assert_eq!(
        s.paths[s.art.views[1].clone()],
        plain.paths[plain.art.views[1].clone()]
    );
    c.cuts.truncate(2);
    c.cuts[1].scale = 0;
    c.cuts[1].slice = false;
    let first = cache.cuts.get(&doc, &c, &c.cuts[1])?;
    c.cuts[1].at = [282., 175.];
    let moved = cache.cuts.get(&doc, &c, &c.cuts[1])?;
    assert!(Rc::ptr_eq(&first, &moved));
    let before = Sheet::compose(&doc, &c, &mut cache, 1)?;
    c.cuts[1].reverse = true;
    let after = Sheet::compose(&doc, &c, &mut cache, 1)?;
    let width = |s: &Sheet| {
        let box2 = s.art.cuts[1].bounds;
        box2.b[0] - box2.a[0]
    };
    // Looking right includes the flange. Looking left stops at the smaller
    // shoulder. A plane-only section shows the wall and the axial bore.
    assert!((width(&before) - 40.).abs() < 0.01, "{}", width(&before));
    assert!((width(&after) - 72.).abs() < 0.01, "{}", width(&after));
    c.cuts[1].slice = true;
    let slice = cache.cuts.get(&doc, &c, &c.cuts[1])?;
    assert!(slice.behind.is_none());
    assert_eq!(slice.faces[0].0.len(), 2);
    let moved = Sheet::compose(&doc, &c, &mut cache, 1)?;
    assert!((width(&moved) - 40.).abs() < 0.01);
    c.placement.shift[0] += 6.;
    let shifted = Sheet::compose(&doc, &c, &mut cache, 1)?;
    assert_ne!(
        shifted.art.cuts[1].markers.tips,
        moved.art.cuts[1].markers.tips
    );
    assert_eq!(shifted.art.cuts[1].bounds.a, moved.art.cuts[1].bounds.a);
    c.placement.top_view = false;
    let hidden = Sheet::compose(&doc, &c, &mut cache, 1)?;
    assert_eq!(hidden.art.cuts.len(), 1);
    assert_eq!(hidden.art.cuts[0].index, 1);
    assert_eq!(untouched, doc.bytes()?);
    Ok(())
}

#[test]
fn oblique_lines_on_all_three_projections_and_invalid_drops() -> Result<()> {
    let doc = sample("pattern");
    let mut c = Settings::default();
    let mut cache = layout::Projections::default();
    let s = Sheet::compose(&doc, &c, &mut cache, 1)?;
    let mut cut = placed::PlacedCut {
        kind: placed::Kind::Straight,
        bends: vec![],
        view: 1,
        a: [-35., -12.],
        b: [35., 12.],
        at: [310., 175.],
        slice: true,
        hidden: false,
        reverse: false,
        scale: 0,
        gap: 2.5,
    };
    for (i, a, b) in [
        (0, [-38., 2.], [38., 8.]),
        (1, [-35., -12.], [35., 12.]),
        (2, [-25., 3.], [25., 7.]),
    ] {
        cut.view = i;
        cut.a = a;
        cut.b = b;
        for reverse in [false, true] {
            cut.reverse = reverse;
            let g = cache.cuts.get(&doc, &c, &cut)?;
            assert!(!g.faces.is_empty() && g.behind.is_none());
            let m = cut.markers(s.frame.unwrap())?;
            let [u, v] = m.look;
            assert!((u * (b[0] - a[0]) - v * (b[1] - a[1])).abs() < 1e-6);
        }
    }
    cut.view = 1;
    cut.a = [-35., -12.];
    cut.b = [35., 12.];
    cut.reverse = false;
    c.cuts.push(cut.clone());
    let placed = Sheet::compose(&doc, &c, &mut cache, 1)?;
    assert!(placed.art.cuts[0].bounds.fits(&placed, [0.; 2]));
    assert!(!placed.art.cuts[0].bounds.fits(&placed, [0., 90.]));
    c.cuts[0].at = [310., 268.];
    assert!(Sheet::compose(&doc, &c, &mut cache, 1).is_err());
    c.cuts[0].a = cut.b;
    assert!(Sheet::compose(&doc, &c, &mut cache, 1).is_err());
    c.cuts[0].view = 5;
    assert!(Sheet::compose(&doc, &c, &mut cache, 1).is_err());
    Ok(())
}

#[test]
fn diametral_plane_through_ring_seams() -> Result<()> {
    // All seam vertices of the concentric shoulders lie on y=0, but
    // neither cap lies in the cutting plane. No epsilon shift is needed.
    let doc = sample("flange");
    let cut = section::Cut {
        mode: 2,
        view: 0,
        level: 0.,
        gap: 2.5,
    };
    let slice = section::geometry(&doc, &doc.drawing, &cut, None, None)?;
    let widths: Vec<_> = slice
        .faces
        .iter()
        .filter_map(|(rings, _)| {
            let y = rings
                .iter()
                .flatten()
                .map(|p| p[1])
                .fold(f64::INFINITY, f64::min);
            if y < 11.99 {
                return None;
            }
            let (lo, hi) = rings
                .iter()
                .flatten()
                .map(|p| p[0])
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                    (a.min(x), b.max(x))
                });
            Some(hi - lo)
        })
        .collect();
    for wall in [17., 9.] {
        assert_eq!(
            widths.iter().filter(|&&w| (w - wall).abs() < 0.001).count(),
            2,
            "{widths:?}"
        );
    }
    let mut c = doc.drawing.clone();
    c.cut = cut;
    c.cut.mode = 1;
    let s = Sheet::build(&doc, &c)?;
    assert!(!s.art.hatch.is_empty());
    Ok(())
}

#[test]
fn compound_sections_preserve_lengths_holes_and_revisions() -> Result<()> {
    let doc = sample("eskd-compound");
    let mut c = doc.drawing.clone();
    let mut cache = layout::Projections::default();
    let s = Sheet::compose(&doc, &c, &mut cache, 1)?;
    assert_eq!(s.art.cuts.len(), 2);
    assert_eq!(s.art.cuts[0].markers.corners.len(), 2);
    assert_eq!(s.art.cuts[1].markers.corners.len(), 1);
    assert_eq!(s.paths.iter().filter(|(pen, _)| *pen == 6).count(), 7);
    let restored = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    assert_eq!(s.svg(), Sheet::build(&restored, &restored.drawing)?.svg());
    let step = &c.cuts[0];
    let g = cache.cuts.get(&doc, &c, step)?;
    let dir = s.art.cuts[1].markers.look;
    let end = s.art.cuts[1].markers.end_look;
    assert!((dir[0] * end[1] - dir[1] * end[0]).abs() > 0.4);
    let mut changed = step.clone();
    changed.at = [310., 80.];
    changed.gap = 3.;
    assert!(std::rc::Rc::ptr_eq(
        &g,
        &cache.cuts.get(&doc, &c, &changed)?
    ));
    changed.set_vertex(1, [-22., -25.]);
    assert!(!std::rc::Rc::ptr_eq(
        &g,
        &cache.cuts.get(&doc, &c, &changed)?
    ));
    let range = |g: &section::Geometry| {
        let coords = g
            .faces
            .iter()
            .flat_map(|(rings, _)| rings.iter().flatten().map(|p| p[0]));
        coords.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], x| {
            [a.min(x), b.max(x)]
        })
    };
    let [lo, hi] = range(&g);
    assert!(
        (lo + (55f64.powi(2) - 22.5f64.powi(2)).sqrt()).abs() < 0.05 && (hi - 55.).abs() < 0.05,
        "{lo} {hi}"
    );
    let broken = cache.cuts.get(&doc, &c, &c.cuts[1])?;
    let rear = broken.behind.as_ref().unwrap();
    // In the unfolded view the top and bottom lips bridge the full Ø10
    // opening, even where HLR split an edge at the seam of a cylinder.
    for y in [0., 12.] {
        for j in 1..100 {
            let p = [-50. + j as f64 / 10., y];
            assert!(
                rear.paths
                    .iter()
                    .filter(|(hidden, _)| !*hidden)
                    .flat_map(|(_, path)| path.windows(2))
                    .any(|ab| interaction::segment_distance(p, ab[0], ab[1]) < 1e-4),
                "missing lip at {p:?}"
            );
        }
    }
    c.cuts[1].slice = true;
    for reverse in [true, false] {
        c.cuts[1].reverse = reverse;
        let g = cache.cuts.get(&doc, &c, &c.cuts[1])?;
        assert!(g.behind.is_none());
        let [lo, hi] = range(&g);
        assert!(
            (lo + 55.).abs() < 0.05 && (hi - 55.).abs() < 0.05,
            "{lo} {hi}"
        );
        for x in [-45., 45.] {
            assert!(
                g.axes
                    .iter()
                    .any(|&(vertical, at, _)| vertical && (at - x).abs() < 0.01),
                "Missing through bore {x} {:?}",
                g.axes
            );
        }
    }
    Ok(())
}

#[test]
fn stepped_paths_are_continuous_on_each_source_view() -> Result<()> {
    let doc = sample("pattern");
    let c = Settings::default();
    let mut cache = layout::Projections::default();
    let s = Sheet::compose(&doc, &c, &mut cache, 1)?;
    for (view, a, b, bends) in [
        (
            1,
            [-48., 0.],
            [48., -9.],
            vec![[-10., 0.], [-10., 7.], [8., 7.], [8., -9.]],
        ),
        (0, [-48., 2.], [48., 8.], vec![[0., 2.], [0., 8.]]),
        (2, [-25., 3.], [25., 7.], vec![[0., 3.], [0., 7.]]),
        (1, [5., -28.], [-5., 28.], vec![[5., 0.], [-5., 0.]]),
    ] {
        for reverse in [false, true] {
            let cut = placed::PlacedCut {
                view,
                a,
                b,
                bends: bends.clone(),
                kind: placed::Kind::Stepped,
                reverse,
                slice: true,
                ..Default::default()
            };
            let m = cut.markers(s.frame.unwrap())?;
            assert_eq!(m.look, m.end_look);
            let g = cache.cuts.get(&doc, &c, &cut)?;
            assert!(!g.faces.is_empty());
            if view == 1 && a[0] < 0. {
                for edge in g
                    .contours
                    .as_ref()
                    .unwrap()
                    .iter()
                    .flat_map(|p| p.windows(2))
                {
                    assert!(
                        ![8., 10.]
                            .iter()
                            .any(|&x| (edge[0][0].abs() - x).abs() < 1e-6
                                && (edge[0][0] - edge[1][0]).abs() < 1e-6),
                        "false seam {edge:?}"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn compound_paths_reject_degenerate_steps_and_self_intersections() {
    let mut cut = placed::PlacedCut {
        kind: placed::Kind::Stepped,
        a: [0., 0.],
        bends: vec![[0., 4.], [1., 4.]],
        b: [1., 10.],
        ..Default::default()
    };
    cut.set_vertex(2, [3., 6.]);
    assert_eq!(cut.bends, [[0., 6.], [3., 6.]]);
    assert_eq!(cut.b, [3., 10.]);
    assert!(cut.validate().is_ok());
    cut.b = [3., 1.];
    assert!(cut.validate().is_err());
    cut.bends.pop();
    assert!(cut.validate().is_err());
    cut.kind = placed::Kind::Broken;
    cut.bends = vec![[4., 4.], [0., 4.]];
    cut.b = [4., 0.];
    assert!(cut.validate().is_err());
    cut.b = [0., 4.];
    assert!(cut.validate().is_err());
    cut.b = [-1., 2.];
    assert!(cut.validate().is_ok());
}

#[test]
fn local_cut_export_clips_real_rings_and_preserves_other_views() -> Result<()> {
    let doc = sample("eskd-local");
    let mut c = doc.drawing.clone();
    let mut projections = layout::Projections::default();
    let s = Sheet::compose(&doc, &c, &mut projections, 1)?;
    let f = s.frame.unwrap();
    let restored = File::restore(serde_json::from_slice(&doc.bytes()?)?)?;
    assert_eq!(s.svg(), Sheet::build(&restored, &restored.drawing)?.svg());
    assert_eq!(s.art.locals.len(), 2);
    assert!(!s.paths.iter().any(|(pen, _)| *pen == 6));
    let wave: Vec<_> = s.paths[s.art.views[0].clone()]
        .iter()
        .filter(|(pen, _)| *pen == 7)
        .collect();
    assert!(wave.len() >= 2);
    for (_, path) in wave {
        for &p in path {
            let [x, y] = f.model(0, p);
            assert!(
                (-0.01..=148.01).contains(&x) && y.abs() <= 36.01,
                "wave outside housing {x} {y}"
            );
        }
    }
    for hit in &s.art.locals {
        assert!(!hit.hatch.is_empty());
        for (pen, path) in &s.paths[hit.hatch.clone()] {
            assert_eq!(*pen, 0);
            let p = path[0];
            let q = path[1];
            let mid = [(p[0] + q[0]) / 2., (p[1] + q[1]) / 2.];
            assert!(hit.boundary.contains(mid));
            let [x, y] = f.model(0, mid);
            assert!(y.abs() >= 8.999, "hatching inside through bore at {x},{y}");
        }
    }
    let mut plain = c.clone();
    plain.local_cuts.clear();
    let reference = Sheet::compose(&doc, &plain, &mut projections, 1)?;
    for v in [1, 2] {
        assert_eq!(
            s.paths[s.art.views[v].clone()],
            reference.paths[reference.art.views[v].clone()]
        );
    }
    let left = &s.art.locals[0];
    let right = &s.art.locals[1];
    let g = projections.cuts.local(&doc, &c, 0, 0.)?;
    c.local_cuts[0].depth = 30.;
    let changed = Sheet::compose(&doc, &c, &mut projections, 1)?;
    assert_ne!(
        s.paths[left.hatch.clone()],
        changed.paths[changed.art.locals[0].hatch.clone()]
    );
    assert_eq!(
        s.paths[right.hatch.clone()],
        changed.paths[changed.art.locals[1].hatch.clone()]
    );
    assert!(std::rc::Rc::ptr_eq(
        &g,
        &projections.cuts.local(&doc, &c, 0, 0.)?
    ));
    c.local_cuts[0].depth = 72.;
    assert!(Sheet::compose(&doc, &c, &mut projections, 1).is_err());
    c.local_cuts[0] = c.local_cuts[1].clone();
    assert!(Sheet::compose(&doc, &c, &mut projections, 1).is_err());
    Ok(())
}

#[test]
fn local_depth_follows_each_projection_and_scale() -> Result<()> {
    let doc = sample("pattern");
    let mut c = Settings::default();
    let mut projections = layout::Projections::default();
    let f = Sheet::compose(&doc, &c, &mut projections, 1)?
        .frame
        .unwrap();
    for (view, points) in [
        (0, vec![[8., -2.], [8., 12.], [27., 12.], [27., -2.]]),
        (1, vec![[5., -12.], [5., 12.], [28., 12.], [28., -12.]]),
        (2, vec![[7., -2.], [8., 13.], [26., 12.], [27., -2.]]),
    ] {
        let mut cut = local::LocalCut::new(f, view, points[0]);
        cut.points = points;
        if view == 1 {
            cut.depth = 3.;
        }
        c.local_cuts.push(cut);
    }
    let s = Sheet::compose(&doc, &c, &mut projections, 1)?;
    assert_eq!(s.art.locals.len(), 3);
    for h in &s.art.locals {
        assert!(!h.hatch.is_empty(), "empty hatch {}", h.view);
        let v = h.view;
        let expected = if v == 1 { 7. } else { 0. };
        let geometry = section::geometry(
            &doc,
            &c,
            &section::Cut {
                mode: 1,
                view: v,
                level: expected,
                gap: 2.5,
            },
            None,
            None,
        )?;
        let aligned =
            projections
                .cuts
                .local(&doc, &c, v, if v == 1 { -expected } else { expected })?;
        let area = |g: &section::Geometry| {
            g.faces
                .iter()
                .flat_map(|(rings, _)| rings)
                .map(|r| {
                    r.windows(2)
                        .map(|p| p[0][0] * p[1][1] - p[1][0] * p[0][1])
                        .sum::<f64>()
                        .abs()
                })
                .sum::<f64>()
        };
        assert!((area(&geometry) - area(&aligned)).abs() < 0.01);
    }
    c.scale = 6;
    let scaled = Sheet::compose(&doc, &c, &mut projections, 1)?;
    for h in &scaled.art.locals {
        for (q, &p) in c.local_cuts[h.index].points.iter().zip(&h.boundary.anchors) {
            assert!(dimensions::distance(*q, scaled.frame.unwrap().model(h.view, p)) < 1e-6);
        }
    }
    c.placement.top_view = false;
    assert_eq!(
        Sheet::compose(&doc, &c, &mut projections, 1)?
            .art
            .locals
            .len(),
        2
    );
    Ok(())
}
