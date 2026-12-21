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
        view: 1,
        metric: Metric::Linear {
            a: [-45., 0.],
            b: [45., 0.],
            vertical: false,
        },
        offset: [0., 20.],
    });
    c.measurements.push(Dimension {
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
    click(&mut e, pos(f.point(1, [15., 0.])));
    click(&mut e, pos(f.point(1, [74., 44.])));
    assert_eq!(e.doc.drawing.measurements.len(), 2, "{}", e.message);
    assert_eq!(e.doc.drawing.measurements[1].caption(1), "Ø30");
    button(&mut e, "Линия");
    click(&mut e, pos([311., 150.]));
    click(&mut e, pos([348., 167.]));
    assert_eq!(e.doc.drawing.lines.len(), 1);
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
