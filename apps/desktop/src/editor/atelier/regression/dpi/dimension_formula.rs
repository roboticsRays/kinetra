use super::*;
use solidcraft_engine::doc::expr::Kind;

#[test]
fn team_panel_opens_from_project_tabs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Общие параметры");
    for name in [
        "project.sldrproj",
        "Сборка.sldrcad",
        "Планка.sldrcad",
        "Пластина.sldrcad",
        "Параметры проекта.xlsx",
    ] {
        std::fs::copy(input.join(name), root.join(name))?;
    }
    let mut w = Workbench::new(6, 100, [1440, 900]);
    if std::env::var_os("SKETCH_INPUT_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    let path = root.join("project.sldrproj").display().to_string();
    w.editor.load_workspace(&path, &path)?;
    for _ in 0..4 {
        w.frame(vec![]);
    }
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Команда"));
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let out = w.frame(vec![]);
    w.visible(&out, "Командная работа");
    w.visible(&out, "Проверить сейчас");
    w.visible(&out, "Автосохранение моделей");
    w.visible(&out, "Показать меня");
    w.save_frame("team-panel", 100, [1440, 900]);
    w.click(w.visible(&out, "Закрепить за собой"));
    w.frame(vec![]);
    let mut viewer = Workbench::new(6, 100, [1440, 900]);
    viewer.editor.load_workspace(&path, &path)?;
    assert!(viewer.editor.edit_owner().is_some());
    if std::env::var_os("SKETCH_INPUT_CAPTURE").is_some() {
        viewer.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        viewer.frame(vec![]);
    }
    let out = viewer.frame(vec![]);
    viewer.visible(&out, "Только просмотр");
    viewer.save_frame("team-viewer", 100, [1440, 900]);
    let panel = w.frame(vec![]);
    w.click(w.visible(&panel, "Инструкция со скриншотами"));
    let guide = w.frame(vec![]);
    w.visible(&guide, "Справка · Командная работа");
    w.visible(&guide, "1 из 6");
    assert!(viewer.editor.edit_owner().is_some());
    Ok(())
}

#[test]
fn shared_project_picker_rebuilds_another_part_from_the_grid() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let source = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketch-parameters.sldrcad"
    );
    std::fs::write(
        root.join("project.sldrproj"),
        r#"{"format":"solidarcad.project/1","assembly":"Сборка.sldrcad"}"#,
    )?;
    std::fs::write(root.join("Сборка.sldrcad"), Document::default().bytes()?)?;
    for n in ["Основа.sldrcad", "Крышка.sldrcad"] {
        std::fs::copy(source, root.join(n))?;
    }
    let mut w = Workbench::new(6, 100, [1440, 900]);
    if std::env::var_os("SKETCH_INPUT_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    let path = root.join("Основа.sldrcad").display().to_string();
    w.editor.load_workspace(&path, &path)?;
    w.editor.parameter_panel = Some(w.editor.doc.variables.clone());
    for _ in 0..4 {
        w.frame(vec![]);
    }
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Общие параметры проекта…"));
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Крышка.sldrcad"));
    w.save_frame("shared-setup", 100, [1440, 900]);
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Связать и перестроить"));
    assert!(w.editor.shared_member(), "{}", w.editor.message);
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Сохранить проект"));
    assert!(
        root.join("Параметры проекта.xlsx").is_file(),
        "{}",
        w.editor.message
    );
    let id = Id::new(("document_parameter", 1u64, "expression"));
    w.click(w.ctx.read_response(id).unwrap().rect.center());
    w.key(Key::A, true);
    w.frame(vec![Event::Text("100".into())]);
    let out = w.frame(vec![]);
    w.save_frame("shared-edit", 100, [1440, 900]);
    w.click(w.visible(&out, "Перестроить всё"));
    assert!(w.editor.parameter_panel.is_none(), "{}", w.editor.message);
    w.editor.switch_tab("Крышка.sldrcad")?;
    assert!((w.editor.doc.parts[0].volume - 50000.).abs() < 1e-4);
    Ok(())
}

#[test]
fn parameter_plate_opens_with_clickable_diameters() -> Result<()> {
    let mut w = Workbench::new(6, 100, [1440, 900]);
    w.editor.doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/parameter-formulas.sldrcad"
    ))?;
    w.editor.open_first_sketch();
    if std::env::var_os("SKETCH_INPUT_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    w.save_frame("parameter-plate", 100, [1440, 900]);
    let out = w.frame(vec![]);
    for label in ["Ø12 мм", "Ø16 мм", "Ø28 мм"] {
        w.visible(&out, label);
    }
    Ok(())
}

#[test]
fn parameter_grid_create_edit_rename_and_recalculate() -> Result<()> {
    let mut w = Workbench::new(6, 100, [1440, 900]);
    w.editor.parameter_panel = Some(w.editor.doc.variables.clone());
    if std::env::var_os("SKETCH_INPUT_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    let edit = |w: &mut Workbench, id: u64, field: &str, text: &str| {
        w.frame(vec![]);
        let response = w
            .ctx
            .read_response(Id::new(("document_parameter", id, field)))
            .unwrap();
        w.click(response.rect.center());
        w.key(Key::A, true);
        w.frame(vec![Event::Text(text.into())]);
        w.frame(vec![]);
    };
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "+ Параметр"));
    edit(&mut w, 3, "name", "Сумма");
    edit(&mut w, 3, "expression", "W + H");
    edit(&mut w, 1, "expression", "100");
    let out = w.frame(vec![]);
    w.visible(&out, "150.0000");
    w.click(w.visible(&out, "Перестроить всё"));
    assert!(w.editor.parameter_panel.is_none(), "{}", w.editor.message);
    assert!((w.editor.doc.parts[0].volume - 50000.).abs() < 1e-4);
    w.editor.parameter_panel = Some(w.editor.doc.variables.clone());
    edit(&mut w, 1, "name", "Ширина");
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Перестроить всё"));
    assert_eq!(w.editor.doc.variables[2].expression, "Ширина + H");
    w.editor.parameter_panel = Some(w.editor.doc.variables.clone());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w.save_frame("parameter-grid", 100, [1440, 900]);
    Ok(())
}

#[test]
fn create_dimension_from_two_existing_labels() {
    let mut w = Workbench::new(9, 100, [1440, 900]);
    if std::env::var_os("SKETCH_INPUT_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    let mut d = sketch();
    for (i, x) in [-40, 0, 40].into_iter().enumerate() {
        add(
            &mut d,
            "circle.center",
            json!({"center":[x,0],"radius":6+i*2}),
        );
        if i < 2 {
            add(
                &mut d,
                "dimension",
                json!({"entities":[format!("c{}",i+1)],"type":"diameter","value":12+i*4,"text_at":[x,20]}),
            );
        }
    }
    let studio = d.studio.as_mut().unwrap();
    studio.choose("dimension");
    studio.kind = "diameter".into();
    w.editor.draft = Some(d);
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w.editor.draft.as_mut().unwrap().fit();
    w.frame(vec![]);
    w.click(w.point(40., -10.));
    assert_eq!(w.a().picks, ["c3"]);
    assert_eq!(w.a().fields(), ["size"]);
    let out = w.frame(vec![]);
    let first = w.visible(&out, "Ø12 мм");
    w.save_frame("formula-new", 100, [1440, 900]);
    w.click(first);
    w.save_frame("formula-new-click", 100, [1440, 900]);
    assert_eq!(
        w.a().expression("size"),
        "d1",
        "{first:?} {:?} {:?} {}",
        w.a().picks,
        w.a().entry.caret,
        w.a().report
    );
    w.frame(vec![Event::Text("+".into())]);
    assert_eq!(w.a().expression("size"), "d1+");
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Ø16 мм"));
    assert_eq!(w.a().expression("size"), "d1+d2");
    assert_eq!(w.a().picks, ["c3"]);
    w.key(Key::Enter, false);
    assert_eq!(
        w.b()
            .replay()
            .unwrap()
            .doc
            .eval("d3", Kind::Length)
            .unwrap(),
        28.
    );
}

#[test]
fn click_two_dimension_labels_and_replay_the_sum() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(9, pct, size);
        if std::env::var_os("SKETCH_INPUT_CAPTURE").is_some() {
            w.capture = Some(Atlas::default());
        }
        let mut d = sketch();
        for (i, diameter) in [12, 16, 20].into_iter().enumerate() {
            let x = [-40, 0, 40][i];
            add(
                &mut d,
                "circle.center",
                json!({"center":[x,0],"radius":diameter/2}),
            );
            add(
                &mut d,
                "dimension",
                json!({"entities":[format!("c{}",i+1)],"type":"diameter","value":diameter,"text_at":[x,20]}),
            );
        }
        d.studio.as_mut().unwrap().begin_selection();
        w.editor.draft = Some(d);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.editor.draft.as_mut().unwrap().fit();
        let out = w.frame(vec![]);
        let at = w.visible(&out, "Ø20 мм");
        w.frame(vec![Event::PointerMoved(at)]);
        for _ in 0..2 {
            w.frame(
                [true, false]
                    .into_iter()
                    .map(|pressed| Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    })
                    .collect(),
            );
        }
        w.frame(vec![]);
        assert_eq!(w.a().editing.as_ref().unwrap().0, "d3");
        w.save_frame("formula", pct, size);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Ø12 мм"));
        assert_eq!(
            w.a().editing.as_ref().unwrap().1,
            "d1",
            "{pct}% · {} · {:?}",
            w.a().report,
            w.a().picks
        );
        w.frame(vec![Event::Text("+".into())]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Ø16 мм"));
        assert_eq!(w.a().editing.as_ref().unwrap().1, "d1+d2");
        w.save_frame("formula-sum", pct, size);
        assert!(w.a().picks.is_empty());
        w.key(Key::Enter, false);
        assert!(w.a().editing.is_none(), "{}", w.a().report);
        assert_eq!(
            w.b()
                .replay()
                .unwrap()
                .doc
                .eval("d3", Kind::Length)
                .unwrap(),
            28.
        );
        add(
            w.editor.draft.as_mut().unwrap(),
            "parameters.change",
            json!({"name":"d1","expression":"17"}),
        );
        let b: Book = serde_json::from_slice(&serde_json::to_vec(w.b()).unwrap()).unwrap();
        assert_eq!(
            b.replay().unwrap().doc.eval("d3", Kind::Length).unwrap(),
            33.
        );
    }
}
