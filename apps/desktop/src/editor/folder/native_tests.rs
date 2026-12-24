use super::*;

#[test]
fn native_file_open_cancel_switch_and_project_copy() -> Result<()> {
    use native_files::Picker;
    let temp = Temp::new();
    let part = Project::create(&temp.0, "Узел 1", &sample(), false)?;
    let root = part.parent().unwrap();
    let mut e = editor();
    e.load_workspace("", "")?;
    let ctx = Context::default();
    let open = |e: &mut Editor, selected: Option<PathBuf>, directory: bool| {
        if directory {
            e.open_project_folder()
        } else {
            e.open_form()
        }
        let form = e.project_form.as_mut().unwrap();
        assert_eq!(form.project_directory, directory);
        form.picker = Picker::answered(selected);
        let _ = ctx.run(Default::default(), |ctx| e.folder_dialog(ctx));
        assert!(e.project_form.is_none(), "{}", e.message);
    };
    open(&mut e, None, false);
    assert!(e.folder.is_none());
    open(&mut e, Some(root.to_owned()), true);
    assert!(e.is_assembly());
    open(&mut e, Some(part.clone()), false);
    assert_eq!(e.doc.parts.len(), 2);
    let original = fs::read(&part)?;
    e.change(Document::default());
    let copy = temp.0.join("Копия узла.sldrcad");
    e.shell.save_path = Some(e.path.clone());
    e.shell.save_picker = Picker::answered(Some(copy.clone()));
    e.native_save(&ctx);
    assert!(File::load(copy.to_str().unwrap())?.parts.is_empty());
    assert_eq!(fs::read(&part)?, original);
    assert_eq!(Path::new(&e.path), part);
    assert!(e.has_pending_changes());
    open(&mut e, Some(copy), false);
    assert!(e.project.switch.is_some());
    assert_eq!(Path::new(&e.path), part);
    Ok(())
}
