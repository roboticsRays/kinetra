//! Regenerate the CAD screenshots from a disposable copy of the demo.
//! The two worksheet views are rendered separately from the exported XLSX files.
use super::team_guide::{click_text, display};
use super::*;
use std::fs;

const SIZE: [u32; 2] = [1200, 750];
const PANEL: [u32; 2] = [856, 602];

fn open(path: &Path) -> Result<Workbench> {
    let mut w = Workbench::new(6, 100, SIZE);
    w.capture = Some(Atlas::default());
    let name = path.display().to_string();
    w.editor.load_workspace(&name, &name)?;
    display(&mut w);
    Ok(w)
}

fn cell(w: &mut Workbench, row: u64, field: &str, value: &str) {
    display(w);
    let id = Id::new(("document_parameter", row, field));
    w.click(w.ctx.read_response(id).unwrap().rect.center());
    w.key(Key::A, true);
    w.frame(vec![Event::Text(value.into())]);
    display(w);
}

#[test]
#[ignore = "Regenerate parameter guide screenshots with SKETCH_INPUT_CAPTURE"]
fn capture_parameter_guide() -> Result<()> {
    let dest = std::path::PathBuf::from(std::env::var_os("SKETCH_INPUT_CAPTURE").unwrap());
    fs::create_dir_all(&dest)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Пластина.sldrcad");
    let book = path.with_extension("parameters.xlsx");
    let doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/parameter-formulas.sldrcad"
    ))?;
    doc.create_model(&path)?;
    fs::copy(&book, dest.join("Пластина.parameters.xlsx"))?;
    let mut w = open(&path)?;
    click_text(&mut w, "Инструменты");
    display(&mut w);
    w.save_frame("menu", 100, SIZE);
    click_text(&mut w, "Изменить параметры");
    click_text(&mut w, "+ Параметр");
    cell(&mut w, 8, "name", "Радиус");
    cell(&mut w, 8, "expression", "Малое / 2");
    w.save_frame("create", 100, PANEL);
    click_text(&mut w, "Перестроить всё");
    assert_eq!(w.editor.doc.variables.len(), 8);
    w.editor.parameter_panel = Some(w.editor.doc.variables.clone());
    cell(&mut w, 6, "expression", "14");
    let out = display(&mut w);
    w.visible(&out, "7.0000");
    w.save_frame("edit", 100, PANEL);
    click_text(&mut w, "Перестроить всё");
    w.editor.open_first_sketch();
    let out = display(&mut w);
    w.save_frame("result", 100, SIZE);
    w.visible(&out, "Ø30 мм");

    let mut w = open(&path)?;
    w.editor.parameter_panel = Some(w.editor.doc.variables.clone());
    cell(&mut w, 1, "expression", "Ширина");
    w.save_frame("cycle", 100, PANEL);
    drop(w);

    // Reproduce a saved change of B4 in another copy of the same workbook.
    let mut rows = doc.variables.clone();
    rows[0].expression = "65".into();
    let modified = dir.path().join("Пересчёт.sldrcad");
    doc.reparameterize(rows)?.create_model(&modified)?;
    let mut w = open(&path)?;
    fs::copy(modified.with_extension("parameters.xlsx"), &book)?;
    fs::copy(&book, dest.join("Пересчёт.parameters.xlsx"))?;

    w.editor.parameter_panel = Some(w.editor.doc.variables.clone());
    click_text(&mut w, "Обновить из Excel");
    let out = display(&mut w);
    w.visible(&out, "Модель обновлена из Excel");
    w.visible(&out, "120.0000");
    w.save_frame("reload", 100, PANEL);

    let project = dir.path().join("Проект");
    fs::create_dir(&project)?;
    fs::write(
        project.join("project.sldrproj"),
        r#"{"format":"solidarcad.project/1","assembly":"Сборка.sldrcad"}"#,
    )?;
    fs::write(project.join("Сборка.sldrcad"), Document::default().bytes()?)?;
    for name in ["Пластина.sldrcad", "Планка.sldrcad"] {
        let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Общие параметры");
        fs::copy(input.join(name), project.join(name))?;
    }
    let mut shared = open(&project.join("Пластина.sldrcad"))?;
    shared.editor.parameter_panel = Some(shared.editor.doc.variables.clone());
    click_text(&mut shared, "Общие параметры проекта…");
    click_text(&mut shared, "Планка.sldrcad");
    display(&mut shared);
    shared.save_frame("shared", 100, PANEL);

    let mut w = open(&path)?;
    w.editor.open_first_sketch();
    let out = display(&mut w);
    w.save_frame("sketch", 100, SIZE);
    let pos = w.visible(&out, "Ø28 мм");
    w.frame(vec![Event::PointerMoved(pos)]);
    for _ in 0..2 {
        w.frame(
            [true, false]
                .into_iter()
                .map(|pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                })
                .collect(),
        );
    }
    assert_eq!(w.a().editing.as_ref().unwrap().0, "d3");
    click_text(&mut w, "Ø12 мм");
    w.frame(vec![Event::Text("+".into())]);
    click_text(&mut w, "Ø16 мм");
    let out = display(&mut w);
    w.save_frame("click", 100, SIZE);
    assert_eq!(w.a().editing.as_ref().unwrap().1, "d1+d2");
    w.visible(&out, "d1+d2");
    Ok(())
}

#[test]
fn parameter_guide_from_menu_and_sketch() -> Result<()> {
    let size = [1440, 900];
    let mut w = Workbench::new(6, 100, size);
    w.capture = Some(Atlas::default());
    w.editor.load_workspace("", "")?;
    click_text(&mut w, "Справка");
    click_text(&mut w, "Параметры и формулы");
    for (i, title) in [
        "Откройте параметры детали",
        "Создайте параметр",
        "Сложите два размера",
        "Измените исходный диаметр",
        "Проверьте все три отверстия",
        "Введите формулу на листе",
        "Измените значение в Excel",
        "Загрузите сохранённую таблицу",
        "Свяжите несколько деталей",
        "Исправьте циклическую ссылку",
    ]
    .iter()
    .enumerate()
    {
        let out = display(&mut w);
        w.visible(&out, title);
        w.visible(&out, &format!("{} из 10", i + 1));
        w.save_frame(&format!("parameters-{}", i + 1), 100, size);
        if i < 9 {
            w.click(w.visible(&out, "Далее"));
        }
    }
    click_text(&mut w, "6  Excel");
    click_text(&mut w, "Увеличить снимок");
    click_text(&mut w, "К инструкции");
    let out = display(&mut w);
    w.visible(&out, "Введите формулу на листе");
    assert!(!w.editor.has_pending_changes());

    let mut sketch = Workbench::new(9, 100, SIZE);
    sketch.editor.doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/parameter-formulas.sldrcad"
    ))?;
    sketch.editor.open_first_sketch();
    click_text(&mut sketch, "Справка");
    click_text(&mut sketch, "Параметры и формулы");
    let out = display(&mut sketch);
    sketch.visible(&out, "Справка · Параметры и формулы");
    assert!(sketch.editor.draft.is_some());
    Ok(())
}

#[test]
fn parameter_guide_keeps_grid_edits_and_opens_in_small_windows() -> Result<()> {
    let mut w = Workbench::new(6, 100, SIZE);
    w.editor.parameter_panel = Some(w.editor.doc.variables.clone());
    cell(&mut w, 1, "expression", "100");
    click_text(&mut w, "Параметры и формулы · инструкция");
    let out = display(&mut w);
    w.visible(&out, "Справка · Параметры и формулы");
    assert_eq!(
        w.editor.parameter_panel.as_ref().unwrap()[0].expression,
        "100"
    );
    assert_ne!(w.editor.doc.variables[0].expression, "100");

    let size = [880, 640];
    let mut small = Workbench::new(6, 100, size);
    small.capture = Some(Atlas::default());
    small.editor.load_workspace("", "")?;
    small.editor.shell.about = true;
    click_text(&mut small, "Параметры и формулы · инструкция");
    click_text(&mut small, "6  Excel");
    let out = display(&mut small);
    small.visible(&out, "6 из 10");
    small.visible(&out, "Увеличить снимок");
    small.save_frame("parameters-small", 100, size);
    Ok(())
}
