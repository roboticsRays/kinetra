//! Render the help illustrations from the real workbench in a disposable
//! project. Run this ignored test with SKETCH_INPUT_CAPTURE set to a folder.
use super::*;
use std::fs;

const SIZE: [u32; 2] = [1160, 720];
const PART: &str = "Пластина.sldrcad";

pub(super) fn display(w: &mut Workbench) -> FullOutput {
    w.frame(vec![Event::PointerGone]);
    for _ in 0..4 {
        w.frame(vec![]);
    }
    w.frame(vec![])
}

pub(super) fn click_text(w: &mut Workbench, label: &str) {
    let out = display(w);
    w.click(w.visible(&out, label));
}

#[test]
fn illustrated_team_help_from_menu_and_about() -> Result<()> {
    let mut w = Workbench::new(6, 100, [1440, 900]);
    w.capture = Some(Atlas::default());
    w.editor.load_workspace("", "")?;
    click_text(&mut w, "Справка");
    click_text(&mut w, "Командная работа");
    let out = display(&mut w);
    w.visible(&out, "Справка · Командная работа");
    for (n, title) in [
        "Откройте один проект",
        "Представьтесь коллегам",
        "Узнайте, кто",
        "Закрепите деталь или передайте",
        "Измените общий размер",
        "Сохраните свою версию",
    ]
    .iter()
    .enumerate()
    {
        let out = display(&mut w);
        w.visible(&out, title);
        w.visible(&out, &format!("{} из 6", n + 1));
        w.save_frame(&format!("guide-{}", n + 1), 100, [1440, 900]);
        if n < 5 {
            w.click(w.visible(&out, "Далее"));
        }
    }
    click_text(&mut w, "Назад");
    click_text(&mut w, "Увеличить снимок");
    let out = display(&mut w);
    w.visible(&out, "К инструкции");
    w.save_frame("guide-zoom", 100, [1440, 900]);
    w.click(w.visible(&out, "К инструкции"));
    click_text(&mut w, "2  Участники");
    let out = display(&mut w);
    w.visible(&out, "Представьтесь коллегам");
    assert!(!w.editor.has_pending_changes());
    let mut compact = Workbench::new(6, 100, [880, 640]);
    compact.capture = Some(Atlas::default());
    compact.editor.load_workspace("", "")?;
    compact.editor.shell.about = true;
    click_text(&mut compact, "Командная работа · инструкция");
    let out = display(&mut compact);
    compact.visible(&out, "1 из 6");
    compact.visible(&out, "Увеличить снимок");
    compact.save_frame("guide-compact", 100, [880, 640]);
    Ok(())
}

fn panel(w: &mut Workbench, dir: &Path, label: &str, height: u32) {
    // Display the portable project path without the local temporary prefix.
    // Restore it before dispatching any user actions.
    let root = w.editor.folder.as_ref().unwrap().root.clone();
    w.editor.folder.as_mut().unwrap().root = root.strip_prefix(dir).unwrap().to_path_buf();
    display(w);
    w.save_frame(label, 100, [516, height]);
    w.editor.folder.as_mut().unwrap().root = root;
}

#[test]
#[ignore = "Regenerate the team guide illustrations with SKETCH_INPUT_CAPTURE"]
fn capture_team_guide() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Проекты").join("Крепление");
    fs::create_dir_all(&root)?;
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Общие параметры");
    for name in [
        "project.sldrproj",
        "Сборка.sldrcad",
        "Планка.sldrcad",
        PART,
        "Параметры проекта.xlsx",
    ] {
        fs::copy(input.join(name), root.join(name))?;
    }
    let open = |name: &str| -> Result<Workbench> {
        let mut w = Workbench::new(6, 100, SIZE);
        w.capture = Some(Atlas::default());
        let path = root.join(name).display().to_string();
        w.editor.load_workspace(&path, &path)?;
        display(&mut w);
        Ok(w)
    };
    let mut w = open("project.sldrproj")?;
    w.save_frame("01-project", 100, SIZE);
    w.editor.switch_tab(PART)?;
    click_text(&mut w, "Команда");
    click_text(&mut w, "Ваше имя или псевдоним");
    w.frame(vec![Event::Text("Анна".into())]);
    click_text(&mut w, "Автосохранение моделей");
    let out = display(&mut w);
    w.visible(&out, "коллеги увидят имя «Анна»");
    panel(&mut w, dir.path(), "02-team", 698);
    click_text(&mut w, "Показать меня");
    click_text(&mut w, "Закрепить за собой");
    let mut viewer = open(PART)?;
    assert_eq!(viewer.editor.edit_owner(), Some("Анна"));
    viewer.save_frame("03-viewer", 100, SIZE);
    click_text(&mut w, "Занятые детали");
    let out = display(&mut w);
    w.visible(&out, "Завершить редактирование");
    panel(&mut w, dir.path(), "04-handover", 698);
    click_text(&mut w, "Занятые детали");
    click_text(&mut w, "Завершить редактирование");
    click_text(&mut w, "Команда");
    {
        let mut params = open(PART)?;
        params.editor.parameter_panel = Some(params.editor.doc.variables.clone());
        display(&mut params);
        let id = Id::new(("document_parameter", 1u64, "expression"));
        params.click(params.ctx.read_response(id).unwrap().rect.center());
        params.key(Key::A, true);
        params.frame(vec![Event::Text("65".into())]);
        let out = display(&mut params);
        params.save_frame("05-parameters", 100, [858, 582]);
        params.visible(&out, "Перестроить всё");
    }
    // An external writer, such as a legacy client, bypasses the edit lock.
    let plate = w.editor.doc.clone();
    let modified = |value: &str| -> Result<Document> {
        let mut rows = plate.variables.clone();
        rows.iter_mut()
            .find(|row| row.name == "Малое")
            .unwrap()
            .expression = value.into();
        plate.reparameterize(rows)
    };
    w.editor.change(modified("14")?);
    fs::write(root.join(PART), modified("15")?.bytes()?)?;
    w.editor.sync_team_now()?;
    click_text(&mut w, "Команда · !");
    let out = display(&mut w);
    panel(&mut w, dir.path(), "06-conflict", 698);
    w.visible(&out, "Сохранить мою копию");
    Ok(())
}
