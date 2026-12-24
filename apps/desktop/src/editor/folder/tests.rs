use super::*;
#[cfg(windows)]
#[path = "native_tests.rs"]
mod native_tests;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        // A Windows clock tick can span several simultaneous test starts.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "solidar-project-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{}: {e}", path.display()),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn sample() -> Document {
    File::load(&home::sample_path("interference.sldrcad")).unwrap()
}
fn editor() -> Editor {
    Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()))
}
#[test]
fn parameter_workbook_is_staged_with_inactive_project_tab() -> Result<()> {
    let temp=Temp::new();
    let model=File::load(&home::sample_path("sketch-parameters.sldrcad"))?;
    let first=Project::create(&temp.0,"Параметры",&model,false)?;
    let sheet=first.with_extension("parameters.xlsx");
    assert!(sheet.is_file());
    let mut e=editor();
    let path=first.to_str().unwrap();
    e.load_workspace(path,path)?;
    let mut rows=e.doc.variables.clone();
    rows[0].name="Span".into();
    e.change(e.doc.reparameterize(rows)?);
    e.switch_tab(ASSEMBLY)?;
    let old=fs::read(&sheet)?;
    fs::write(&sheet,b"external edit")?;
    assert!(e.save_all().is_err());
    fs::write(&sheet,&old)?;
    assert_eq!(File::load(path)?.variables[0].name,"W");
    e.save_all()?;
    assert_ne!(fs::read(&sheet)?,old);
    assert_eq!(File::load(path)?.variables[0].name,"Span");
    assert!(!storage::journal::pending(first.parent().unwrap()));
    Ok(())
}
#[test]
fn supplied_robot_project_and_cancelled_creation() -> Result<()> {
    let mut e = editor();
    e.open_project(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/Робот"));
    assert!(e.is_assembly(), "{}", e.message);
    e.refresh_instance()?;
    assert_eq!(e.doc.parts.len(), 3);
    let temp = Temp::new();
    let mut form = Form::new(Action::Create, temp.0.display().to_string());
    form.name = "Другой".into();
    assert!(e.apply_form(&form).is_err());
    assert!(!temp.0.join("Другой").exists());
    assert!(e.is_assembly() && e.project.dirty);
    Ok(())
}

#[test]
fn create_open_copy_and_relocate() -> Result<()> {
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Робот №1", &sample(), true)?;
    let root = first.parent().unwrap();
    assert!(root.join("Arduino/Arduino.ino").is_file());
    assert!(Project::create(&dir.0, "Робот №1", &Document::default(), false).is_err());
    let mut e = editor();
    assert_eq!(e.mode(), WorkspaceMode::Model);
    e.open_project(first.to_str().unwrap());
    assert_eq!(e.doc.parts.len(), 2, "{}", e.message);
    e.insert_file(FIRST)?;
    e.insert_file(FIRST)?;
    assert_eq!(e.doc.parts.len(), 4);
    e.create_drawing();
    assert_eq!(e.mode(), WorkspaceMode::Drawing);
    let drawing = e.doc.drawing.clone();
    e.file(3)?;
    e.save_copy(root.join("Контроллер.sldrcad").to_str().unwrap())?;
    assert!(e.is_assembly());
    assert!(e.save_copy(&e.path.clone()).is_err());
    let other = dir.0.join("Перенесено");
    fs::rename(root, &other)?;
    let mut loaded = editor();
    loaded.open_project(other.join(INDEX).to_str().unwrap());
    assert!(loaded.is_assembly(), "{}", loaded.message);
    assert_eq!(loaded.doc.parts.len(), 4);
    assert!(loaded.doc.drawing == drawing);
    assert_eq!(loaded.folder.as_ref().unwrap().names.len(), 3);
    loaded.refresh_instance()?;
    assert!(
        loaded.doc.parts[3]
            .spec
            .component
            .source
            .as_ref()
            .is_some_and(|s| s.file == FIRST)
    );
    assert!(!String::from_utf8(loaded.doc.bytes()?)?.contains("Робот №1"));
    Ok(())
}
#[test]
fn raw_document_navigation_precedes_egui_focus_and_preserves_editors() -> Result<()> {
    use eframe::App;
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Вкладки", &Document::default(), false)?;
    let mut e = editor();
    e.open_project(first.to_str().unwrap());
    e.change(sample());
    let ctx = Context::default();
    let step = |e: &mut Editor, ctrl, shift, repeat| {
        let mut raw = RawInput {
            focused: true,
            events: vec![Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers: Modifiers {
                    ctrl,
                    command: ctrl,
                    shift,
                    ..Default::default()
                },
            }],
            ..Default::default()
        };
        e.raw_input_hook(&ctx, &mut raw);
        raw
    };
    let start = e.path.clone();
    let forward = step(&mut e, true, false, false);
    assert!(forward.events.is_empty());
    assert!(e.is_assembly());
    let _ = ctx.run(forward, |ctx| e.document_tabs(ctx));
    assert!(!ctx.wants_keyboard_input());
    assert!(step(&mut e, true, false, true).events.is_empty());
    assert!(e.is_assembly());
    assert!(step(&mut e, true, true, false).events.is_empty());
    assert_eq!(e.path, start);
    assert!(e.project.dirty && !e.undo.is_empty());
    assert_eq!(step(&mut e, false, false, false).events.len(), 1);
    let id = Id::new("edit");
    ctx.memory_mut(|m| m.request_focus(id));
    assert_eq!(step(&mut e, true, false, false).events.len(), 1);
    ctx.memory_mut(|m| m.surrender_focus(id));
    e.picking_plane = true;
    assert_eq!(step(&mut e, true, false, false).events.len(), 1);
    e.picking_plane = false;
    assert_eq!(e.path, start);
    e.folder.as_mut().unwrap().names =
        vec![FIRST.into(), "missing.sldrcad".into(), ASSEMBLY.into()];
    assert!(step(&mut e, true, false, false).events.is_empty());
    assert_eq!(e.path, start);
    assert!(e.project.dirty && !e.undo.is_empty());
    assert!(step(&mut e, true, true, false).events.is_empty());
    assert!(e.is_assembly());
    assert!(step(&mut e, true, false, false).events.is_empty());
    assert_eq!(e.path, start);
    Ok(())
}
#[test]
fn independent_tabs_undo_dirty_camera_and_failed_switch() -> Result<()> {
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Узел", &Document::default(), false)?;
    assert!(!first.parent().unwrap().join("Arduino").exists());
    let mut e = editor();
    e.open_project(first.to_str().unwrap());
    assert!(e.insert_file(FIRST).is_err());
    assert!(!e.is_assembly());
    e.change(sample());
    e.camera.zoom = 2.2;
    e.insert_file(FIRST)?;
    assert_eq!(e.camera.zoom, 1.);
    e.travel(false);
    assert!(e.doc.parts.is_empty() && !e.project.dirty);
    assert!(e.has_pending_changes());
    e.request_switch(String::new(), "Новый.sldrcad".into());
    assert!(e.project.switch.is_some());
    e.project.switch = None;
    e.switch_tab(FIRST)?;
    assert_eq!(e.camera.zoom, 2.2);
    assert!(e.project.dirty);
    e.travel(false);
    assert!(e.doc.parts.is_empty());
    assert!(!e.has_pending_changes());
    e.travel(true);
    e.file(3)?;
    e.switch_tab(ASSEMBLY)?;
    e.travel(true);
    assert_eq!(e.doc.parts.len(), 2);
    let path = e.path.clone();
    assert!(
        e.load_workspace(dir.0.to_str().unwrap(), dir.0.to_str().unwrap())
            .is_err()
    );
    assert!(e.path == path && e.project.dirty);
    assert!(e.switch_tab("../other.sldrcad").is_err());
    Ok(())
}
#[test]
fn linked_update_preserves_pose_and_rolls_back_on_invalid_source() -> Result<()> {
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Захват", &sample(), false)?;
    let mut e = editor();
    e.open_project(first.parent().unwrap().to_str().unwrap());
    e.insert_file(FIRST)?;
    let mut spec = e.doc.parts[1].spec.clone();
    spec.component.pose.t[2] = 16.;
    e.doc.parts[1] = Rc::new(spec.make()?);
    e.doc.selected = Some(1);
    let mut new = sample();
    let mut spec = new.parts[1].spec.clone();
    spec.depth = 18.;
    new.parts[1] = Rc::new(spec.make()?);
    fs::write(&first, new.bytes()?)?;
    e.refresh_instance()?;
    assert_eq!(e.doc.parts[1].spec.depth, 18.);
    assert_eq!(e.doc.parts[1].spec.component.pose.t[2], 16.);
    e.travel(false);
    assert_eq!(e.doc.parts[1].spec.depth, 10.);
    let before = e.doc.bytes()?;
    for bytes in [Document::default().bytes()?, b"bad".to_vec()] {
        fs::write(&first, bytes)?;
        assert!(e.refresh_instance().is_err());
        assert_eq!(e.doc.bytes()?, before);
    }
    fs::remove_file(first)?;
    assert!(e.refresh_instance().is_err());
    assert_eq!(e.doc.bytes()?, before);
    Ok(())
}
#[test]
fn invalid_names_and_duplicates() -> Result<()> {
    let dir = Temp::new();
    let blank = Document::default();
    for s in [
        "",
        ".",
        "..",
        "../escape",
        r"C:\a",
        "A:b",
        "A.",
        "con",
        "nul.txt",
        "COM1",
    ] {
        assert!(Project::create(&dir.0, s, &blank, false).is_err(), "{s}");
    }
    let file = Project::create(&dir.0, "А", &blank, false)?;
    let mut p = Project::open(file.parent().unwrap().to_owned())?;
    for name in [FIRST, ASSEMBLY, "../escape.sldrcad", "a.bak.sldrcad"] {
        assert!(p.new_part(name, &blank).is_err());
    }
    p.new_part("Колесо.sldrcad", &sample())?;
    assert_eq!(File::load(&p.path("Колесо.sldrcad")?)?.parts.len(), 2);
    Ok(())
}

#[test]
fn import_and_save_all_tabs_from_ui() -> Result<()> {
    let temp = Temp::new();
    let mut e = editor();
    let mut form = Form::new(Action::Create, temp.0.display().to_string());
    form.name = "Манипулятор".into();
    e.apply_form(&form)?;
    let root = temp.0.join("Манипулятор");
    let mut import = Form::new(Action::Import, home::sample_path("interference.sldrcad"));
    import.name = "Звено".into();
    e.apply_form(&import)?;
    assert_eq!(filename(&e.path), "Звено.sldrcad");
    e.change(sample());
    let ctx = Context::default();
    theme(&ctx);
    let frame = |e: &mut Editor, events: Vec<Event>| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 850.))),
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
            .find_map(|s| {
                if let Shape::Text(t) = &s.shape
                    && t.galley.text() == label
                {
                    Some(t.pos + t.galley.size() * 0.5)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("Нет кнопки {label}"));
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
    click(&mut e, "В сборку");
    assert!(e.is_assembly(), "{}", e.message);
    click(&mut e, "Создать чертёж");
    assert_eq!(e.mode(), WorkspaceMode::Drawing);
    click(&mut e, "Arduino");
    assert_eq!(e.mode(), WorkspaceMode::Code);
    click(&mut e, "Деталь 1");
    assert_eq!(e.mode(), WorkspaceMode::Model);
    assert!(e.has_pending_changes());
    e.save_all()?;
    assert!(!e.has_pending_changes());
    let mut reloaded = editor();
    reloaded.open_project(root.to_str().unwrap());
    assert_eq!(reloaded.doc.parts.len(), 2);
    assert_eq!(reloaded.folder.as_ref().unwrap().names.len(), 3);
    Ok(())
}

#[test]
fn refresh_reordered_instances_and_source_atomically() -> Result<()> {
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Внешние", &sample(), false)?;
    let root = first.parent().unwrap();
    let second = "Другой.sldrcad";
    fs::write(root.join(second), sample().bytes()?)?;
    let mut e = editor();
    e.open_project(root.to_str().unwrap());
    e.insert_file(FIRST)?;
    e.insert_file(FIRST)?;
    e.insert_file(second)?;
    assert_eq!(e.linked_uses(Some(FIRST))?.len(), 4);
    assert_eq!(e.linked_uses(None)?.len(), 6);
    let mut assembly = e.doc.clone();
    assembly.hidden = vec![1];
    assembly.reorder_parts(&[5, 3, 1, 0, 2, 4])?;
    assembly.solve()?;
    assert_eq!(assembly.hidden, vec![2]);
    assert_eq!(assembly.file_format(), "solidarcad.sketch/20");
    e.doc = File::restore(serde_json::from_slice(&assembly.bytes()?)?)?;
    let ids = |d: &Document| d.parts.iter().map(|b| b.spec.model_id).collect::<Vec<_>>();
    let original = ids(&e.doc);
    let mut input = sample();
    let mut body = input.parts[1].spec.clone();
    body.depth = 18.;
    input.parts[1] = Rc::new(body.make()?);
    input.reorder_parts(&[1, 0])?;
    input.solve()?;
    fs::write(&first, input.bytes()?)?;
    e.doc.selected = Some(4);
    e.refresh_instance()?;
    assert_eq!(e.doc.parts[1].spec.depth, 18.);
    assert_eq!(e.doc.parts[2].spec.depth, 10.);
    e.travel(false);
    assert_eq!(e.doc.parts[1].spec.depth, 10.);
    let before = e.doc.bytes()?;
    fs::write(root.join(second), b"bad")?;
    assert!(e.refresh_links(None).is_err());
    assert_eq!(before, e.doc.bytes()?);
    fs::write(root.join(second), sample().bytes()?)?;
    assert_eq!(e.refresh_links(None)?, 3);
    assert_eq!(ids(&e.doc), original);
    assert_eq!(e.doc.parts[0].spec.depth, 10.);
    for i in [1, 2] {
        assert_eq!(e.doc.parts[i].spec.depth, 18.);
    }
    assert_eq!(e.doc.hidden, vec![2]);
    e.travel(false);
    assert_eq!(e.doc.bytes()?, before);
    e.travel(true);
    for i in [1, 2] {
        assert_eq!(e.doc.parts[i].spec.depth, 18.);
    }
    Ok(())
}

#[test]
fn legacy_occurrences_gain_members_and_reject_missing_links() -> Result<()> {
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Старый", &sample(), false)?;
    let mut e = editor();
    e.open_project(first.parent().unwrap().to_str().unwrap());
    e.insert_file(FIRST)?;
    let mut saved = serde_json::from_slice::<serde_json::Value>(&e.doc.bytes()?)?;
    for p in saved["profiles"].as_array_mut().unwrap() {
        p["component"]["source"]
            .as_object_mut()
            .unwrap()
            .remove("members");
    }
    let mut d = File::restore(serde_json::from_value(saved)?)?;
    d.reorder_parts(&[1, 0])?;
    let members = &d.parts[0].spec.component.source.as_ref().unwrap().members;
    assert_eq!(
        members,
        &[d.parts[1].spec.model_id, d.parts[0].spec.model_id]
    );
    e.doc = d;
    e.refresh_instance()?;
    let mut s = e.doc.parts[0].spec.clone();
    s.component.source.as_mut().unwrap().members[1] = 999;
    e.doc.parts[0] = Rc::new(s.make()?);
    let before = e.doc.bytes()?;
    assert!(e.refresh_links(None).is_err());
    assert_eq!(before, e.doc.bytes()?);
    Ok(())
}

#[test]
fn refresh_protects_local_edits_across_save_and_reorder() -> Result<()> {
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Монтаж", &sample(), false)?;
    let mut e = editor();
    e.open_project(first.parent().unwrap().to_str().unwrap());
    e.insert_file(FIRST)?;
    e.insert_file(FIRST)?;
    let mut d = e.doc.clone();
    let id = d.parts[1].spec.model_id;
    let mut s = d.parts[1].spec.clone();
    s.depth = 17.;
    d.parts[1] = Rc::new(s.make()?);
    d.solve()?;
    e.change(d);
    assert!(e.doc.views.local_edits.contains(&id));
    assert_eq!(e.doc.file_format(), "solidarcad.sketch/21");
    e.travel(false);
    assert!(e.doc.views.local_edits.is_empty());
    e.travel(true);
    let mut d = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
    d.reorder_parts(&[1, 3, 2, 0])?;
    d.solve()?;
    e.change(d);
    assert_eq!(e.doc.views.local_edits.len(), 1);
    e.doc.selected = Some(3);
    let before = e.doc.bytes()?;
    assert!(e.refresh_instance().is_err());
    assert!(e.refresh_links(None).is_err());
    assert_eq!(before, e.doc.bytes()?);
    assert_eq!(e.doc.parts[0].spec.depth, 17.);
    let rows = e.linked_uses(None)?;
    assert_eq!(rows[0].state, "Изменено в сборке");
    e.unlink_occurrence()?;
    assert!(e.doc.views.local_edits.is_empty());
    assert_eq!(e.linked_uses(None)?.len(), 2);
    assert_eq!(e.doc.parts[0].spec.depth, 17.);
    e.travel(false);
    assert_eq!(before, e.doc.bytes()?);
    e.travel(true);
    assert_eq!(e.refresh_links(None)?, 1);
    assert_eq!(e.doc.parts[0].spec.depth, 17.);
    Ok(())
}

#[test]
fn usage_links_follow_ids_from_part_tab_and_preserve_placement() -> Result<()> {
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Установка", &sample(), false)?;
    let mut e = editor();
    e.open_project(first.parent().unwrap().to_str().unwrap());
    e.insert_file(FIRST)?;
    let mut d = e.doc.clone();
    let mut s = d.parts[1].spec.clone();
    s.component.pose.t[2] = 15.;
    s.component.name = "Крепление".into();
    d.parts[1] = Rc::new(s.make()?);
    d.hidden = vec![1];
    d.reorder_parts(&[1, 0])?;
    d.solve()?;
    e.change(d);
    assert!(e.doc.views.local_edits.is_empty());
    e.switch_tab(FIRST)?;
    let uses = e.linked_uses(Some(FIRST))?;
    let row = &uses[0];
    assert_eq!(row.name, "Крепление");
    assert!(
        e.show_occurrence(FIRST, row.model, row.source + 12)
            .is_err()
    );
    e.show_occurrence(FIRST, row.model, row.source)?;
    assert_eq!(e.doc.selected, Some(0));
    assert!(!e.doc.hidden.contains(&0));
    e.refresh_links(None)?;
    assert_eq!(e.doc.parts[0].spec.component.pose.t[2], 15.);
    assert_eq!(e.doc.parts[0].spec.component.name, "Крепление");
    Ok(())
}

#[test]
fn external_cad_edit_does_not_partially_save_other_tabs() -> Result<()> {
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Узел", &Document::default(), false)?;
    let mut e = editor();
    e.open_project(first.to_str().unwrap());
    e.change(sample());
    e.switch_tab(ASSEMBLY)?;
    e.change(sample());
    let saved = fs::read(&e.path)?;
    let original = fs::read(&first)?;
    let mut external = original.clone();
    external.push(b' ');
    fs::write(&first, &external)?;
    assert!(e.save_all().unwrap_err().to_string().contains("вне проекта"));
    assert_eq!(fs::read(&e.path)?, saved);
    assert_eq!(fs::read(&first)?, external);
    assert!(e.project.dirty && e.folder.as_ref().unwrap().tabs[FIRST].dirty);
    fs::write(&first, original)?;
    e.save_all()?;
    assert!(!e.has_pending_changes());
    assert_eq!(File::load(&e.path)?.parts.len(), 2);
    e.switch_tab(FIRST)?;
    e.change(Document::default());
    e.file(3)?;
    assert!(File::load(&e.path)?.parts.is_empty());
    Ok(())
}

#[test]
fn second_editor_must_not_silently_replace_a_newer_revision() -> Result<()> {
    let temp = Temp::new();
    let path = temp.0.join("plate.sldrcad");
    fs::write(&path, Document::default().bytes()?)?;
    let (mut a, mut b) = (editor(), editor());
    for e in [&mut a, &mut b] {
        e.open_project(path.to_str().unwrap());
        e.change(sample());
    }
    a.file(3)?;
    let first = fs::read(&path)?;
    assert!(b.file(3).is_err());
    assert!(b.project.dirty);
    assert_eq!(fs::read(&path)?, first);
    let new_path = temp.0.join("mine.sldrcad");
    b.save_as(new_path.display().to_string());
    assert!(new_path.is_file() && !b.project.dirty);
    Ok(())
}

#[test]
fn checkpoints_cover_dirty_background_tabs_and_restore_separately() -> Result<()> {
    let dir = Temp::new();
    let first = Project::create(&dir.0, "Узел", &Document::default(), false)?;
    let root = dir.0.join("models");
    let mut e = editor();
    e.open_project(first.to_str().unwrap());
    e.change(sample());
    e.switch_tab(ASSEMBLY)?;
    e.change(sample());
    e.checkpoint_models(&root)?;
    e.collect_models(true)?;
    e.checkpoint_models(&root)?;
    e.collect_models(true)?;
    let files = fs::read_dir(&root)?.collect::<std::io::Result<Vec<_>>>()?;
    assert_eq!(files.len(), 2);
    assert!(File::load(first.to_str().unwrap())?.parts.is_empty());
    for file in files {
        let path = file.path();
        let mut new = editor();
        new.draft = None;
        new.recover_model(&path)?;
        assert_eq!(new.doc.parts.len(), 2);
        assert!(new.project.dirty && new.baseline.is_none());
        assert_ne!(Path::new(&new.path), path);
        assert!(new.recover_model(&path).is_err());
    }
    e.change(Document::default());
    e.checkpoint_models(&root)?;
    e.collect_models(true)?;
    assert_eq!(fs::read_dir(&root)?.count(), 2);
    e.save_all()?;
    assert_eq!(fs::read_dir(&root)?.count(), 0);
    Ok(())
}

#[test]
fn checkpoints_reject_corrupt_models_without_replacing_open_document() -> Result<()> {
    let dir = Temp::new();
    let path = dir.0.join("result.sldrcad");
    fs::write(&path, "broken")?;
    let mut e = editor();
    e.draft = None;
    e.doc = sample();
    let before = e.doc.bytes()?;
    assert!(e.recover_model(&path).is_err());
    assert_eq!(before, e.doc.bytes()?);
    Ok(())
}
