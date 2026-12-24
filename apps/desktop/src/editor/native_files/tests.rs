use super::*;

fn blank() -> Editor {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    e.load_workspace("", "").unwrap();
    e
}

fn answer(e: &mut Editor, path: Option<PathBuf>) {
    e.shell.save_picker = Picker::answered(path);
    e.native_save(&Context::default());
    assert!(e.shell.save_path.is_none());
    assert!(!e.shell.save_picker.active());
}

#[test]
fn native_file_first_save_cancel_then_save_with_excel() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let target = dir.path().join("Деталь № 1.sldrcad");
    let mut e = blank();
    e.change(File::load(&home::sample_path("sketch-parameters.sldrcad"))?);
    let initial = e.path.clone();
    e.io(1);
    assert!(e.shell.save_path.is_some());
    answer(&mut e, None);
    assert!(e.has_pending_changes());
    assert_eq!(e.path, initial);
    assert_eq!(dir.path().read_dir()?.count(), 0);

    e.io(1);
    answer(&mut e, Some(target.with_extension("")));
    assert_eq!(Path::new(&e.path), target, "{}", e.message);
    assert!(!e.has_pending_changes());
    let sheet = target.with_extension("parameters.xlsx");
    let original = std::fs::read(&sheet)?;
    let mut rows = e.doc.variables.clone();
    rows[0].name = "Span".into();
    e.change(e.doc.reparameterize(rows)?);
    e.io(1);
    assert!(e.shell.save_path.is_none() && e.project.replace.is_none());
    assert_eq!(File::load(&e.path)?.variables[0].name, "Span");
    assert_ne!(original, std::fs::read(sheet)?);
    assert!(dir.path().read_dir()?.flatten().any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .ends_with(".bak.sldrcad")
    }));
    Ok(())
}

#[test]
fn native_file_save_as_and_external_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let first = dir.path().join("Первая.sldrcad");
    let second = dir.path().join("Вторая.sldrcad");
    let mut e = blank();
    e.io(1);
    answer(&mut e, Some(first.clone()));
    let initial = std::fs::read(&first)?;
    e.change(File::load(&home::sample_path("interference.sldrcad"))?);
    e.shell.save_path = Some(e.path.clone());
    answer(&mut e, Some(dir.path().join("Ошибка.xlsx")));
    assert!(!dir.path().join("Ошибка.xlsx").exists());
    assert_eq!(Path::new(&e.path), first);
    assert!(e.has_pending_changes());
    e.shell.save_path = Some(e.path.clone());
    answer(&mut e, Some(second.clone()));
    assert_eq!(std::fs::read(first)?, initial);
    assert_eq!(Path::new(&e.path), second);
    e.change(Document::default());
    std::fs::write(&second, b"external edit")?;
    e.io(1);
    assert_eq!(std::fs::read(second)?, b"external edit");
    assert!(e.has_pending_changes());
    Ok(())
}

#[test]
fn native_file_names_and_waiting() {
    assert_eq!(suggested_name(Path::new(""), false), "Деталь.sldrcad");
    assert_eq!(
        suggested_name(Path::new("D:/Цех/Вал.sldrcad"), true),
        "Вал — копия.sldrcad"
    );
    let (tx, rx) = mpsc::channel();
    let mut picker = Picker(Some(rx));
    assert!(picker.poll().is_none());
    tx.send(None).unwrap();
    assert!(matches!(picker.poll(), Some(Ok(None))));
    assert!(!picker.active());
}
