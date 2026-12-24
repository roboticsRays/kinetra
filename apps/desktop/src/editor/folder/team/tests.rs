use super::*;
const A: &str = "Пластина.sldrcad";
const B: &str = "Планка.sldrcad";
fn sample(root: &Path) -> Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Общие параметры");
    for name in [A, B, ASSEMBLY, INDEX, shared::BOOK] {
        fs::copy(source.join(name), root.join(name))?;
    }
    Ok(())
}
fn open(root: &Path, name: &str) -> Result<Editor> {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    let path = root.join(name).display().to_string();
    e.load_workspace(&path, &path)?;
    e.sync_team_now()?;
    Ok(e)
}
fn set(e: &mut Editor, key: &str, value: &str) -> Result<()> {
    let mut vars = e.doc.variables.clone();
    vars.iter_mut().find(|r| r.name == key).unwrap().expression = value.into();
    let next = e.doc.reparameterize(vars)?;
    if !e.apply_shared_edits(&next)? {
        e.change(next);
    }
    assert!(e.project.dirty, "{}", e.message);
    Ok(())
}
fn parameter(d: &Document, key: &str) -> String {
    d.variables
        .iter()
        .find(|v| v.name == key)
        .unwrap()
        .expression
        .clone()
}

#[test]
fn team_two_people_and_assembly_observer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut alice = open(root, A)?;
    let mut bob = open(root, B)?;
    let mut observer = open(root, ASSEMBLY)?;
    set(&mut alice, "Малое", "14")?;
    set(&mut bob, "ВысотаПланки", "Ширина / 4")?;
    alice.save_all()?;
    bob.sync_team_now()?;
    assert_eq!(parameter(&bob.doc, "ВысотаПланки"), "Ширина / 4");
    assert!(bob.project.dirty);
    assert_eq!(
        parameter(&bob.folder.as_ref().unwrap().tabs[A].doc, "Малое"),
        "14"
    );
    bob.save_all()?;
    alice.sync_team_now()?;
    observer.sync_team_now()?;
    assert_eq!(
        parameter(&alice.folder.as_ref().unwrap().tabs[B].doc, "ВысотаПланки"),
        "Ширина / 4"
    );
    assert_eq!(observer.doc.parts.len(), 2);
    assert!(
        (observer.doc.parts[1].volume - 110. * 27.5 * 11.).abs() < 1e-4,
        "{}",
        observer.message
    );
    assert!(
        (observer.doc.parts[0].volume - (110. * 55. - std::f64::consts::PI * 338.) * 11.).abs()
            < 1e-4
    );
    assert_eq!(observer.doc.parts[1].spec.component.pose.t, [-56., 43., 0.]);
    assert!(!observer.has_pending_changes());
    assert!(!alice.has_pending_changes());
    Ok(())
}

#[test]
fn team_rebase_local_geometry_on_shared_dimension() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut alice = open(root, A)?;
    let mut bob = open(root, B)?;
    set(&mut bob, "ВысотаПланки", "Ширина / 4")?;
    let locked_bytes = fs::read(root.join(B))?;
    set(&mut alice, "Левая", "65")?;
    alice.save_all()?;
    assert_eq!(fs::read(root.join(B))?, locked_bytes);
    bob.sync_team_now()?;
    assert!(bob.project.dirty);
    assert_eq!(parameter(&bob.doc, "Левая"), "65");
    assert_eq!(parameter(&bob.doc, "ВысотаПланки"), "Ширина / 4");
    assert!((bob.doc.parts[0].volume - 120. * 30. * 12.).abs() < 1e-5);
    bob.save_all()?;
    alice.sync_team_now()?;
    alice.switch_tab(B)?;
    assert!((alice.doc.parts[0].volume - 43200.).abs() < 1e-5);
    Ok(())
}
#[test]
fn team_lock_on_first_edit_handover_and_unsaved_tabs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut alice = open(root, A)?;
    let mut bob = open(root, A)?;
    assert!(locks::owners(root)?.is_empty());
    alice.folder.as_mut().unwrap().team.alias = "Анна".into();
    set(&mut alice, "Малое", "14")?;
    // No poll yet. The authoritative check must still reject the edit.
    let old = bob.doc.bytes()?;
    let error = set(&mut bob, "Малое", "19").unwrap_err().to_string();
    assert!(error.contains("Анна"), "{error}");
    assert_eq!(bob.edit_owner(), Some("Анна"));
    assert!(bob.file(3).is_err());
    bob.choose_plane();
    assert!(!bob.picking_plane);
    bob.change(Document::default());
    assert_eq!(old, bob.doc.bytes()?);
    assert!(!bob.has_pending_changes());
    assert!(bob.undo.is_empty());
    alice.switch_tab(B)?;
    assert_eq!(open(root, A)?.edit_owner(), Some("Анна"));
    assert!(bob.take_edit().is_err());
    alice.save_all()?;
    assert!(locks::owners(root)?.is_empty());
    assert!(bob.take_edit().is_err(), "editing a stale baseline");
    bob.sync_team_now()?;
    assert_eq!(parameter(&bob.doc, "Малое"), "14");
    assert_eq!(bob.edit_owner(), None);
    set(&mut bob, "Малое", "15")?;
    bob.travel(false);
    assert!(locks::owners(root)?.is_empty());
    assert!(!bob.project.dirty);
    alice.switch_tab(A)?;
    alice.pin_edit()?;
    bob.travel(true);
    assert_eq!(parameter(&bob.doc, "Малое"), "14");
    assert_eq!(bob.redo.len(), 1);
    Ok(())
}

#[test]
fn team_lock_manual_pin_preview_cancel_and_close() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut a = open(root, A)?;
    a.folder.as_mut().unwrap().team.alias = "Мария".into();
    a.choose_plane();
    a.finish_edit_frame();
    assert_eq!(locks::owners(root)?[A], "Мария");
    a.cancel_model_tool();
    a.finish_edit_frame();
    assert!(locks::owners(root)?.is_empty());
    a.pin_edit()?;
    let mut b = open(root, A)?;
    assert_eq!(b.edit_owner(), Some("Мария"));
    set(&mut a, "Малое", "14")?;
    a.save_all()?;
    b.sync_team_now()?;
    assert_eq!(parameter(&b.doc, "Малое"), "14");
    assert_eq!(b.edit_owner(), Some("Мария"));
    assert!(b.pin_edit().is_err());
    a.finish_edit()?;
    b.pin_edit()?;
    drop(b);
    assert!(locks::owners(root)?.is_empty());
    Ok(())
}

#[test]
fn team_lock_failed_save_keeps_owner_and_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut a = open(root, A)?;
    a.folder.as_mut().unwrap().team.alias = "Ольга".into();
    set(&mut a, "Малое", "14")?;
    let old_model = fs::read(root.join(A))?;
    let index = fs::read(root.join(INDEX))?;
    fs::write(root.join(INDEX), b"another revision")?;
    assert!(a.finish_edit().is_err());
    assert_eq!(fs::read(root.join(A))?, old_model);
    assert_eq!(locks::owners(root)?[A], "Ольга");
    assert!(a.project.dirty);
    fs::write(root.join(INDEX), &index)?;
    a.finish_edit()?;
    assert!(locks::owners(root)?.is_empty());
    assert_eq!(parameter(&open(root, A)?.doc, "Малое"), "14");
    Ok(())
}

#[test]
fn team_lock_process_and_abandoned_owner() -> Result<()> {
    if let Some(dir) = std::env::var_os("KINETRA_TEST_LOCK_PEER") {
        let root = Path::new(&dir);
        let mut b = open(root, A)?;
        assert_eq!(b.edit_owner(), Some("Светлана"));
        assert!(b.pin_edit().is_err());
        b.switch_tab(B)?;
        b.folder.as_mut().unwrap().team.alias = "Денис".into();
        b.pin_edit()?;
        assert_eq!(locks::owners(root)?[B], "Денис");
        // Simulate process termination without Rust destructor cleanup.
        std::mem::forget(b.folder.as_mut().unwrap().team.held.remove(B).unwrap());
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut a = open(root, A)?;
    a.folder.as_mut().unwrap().team.alias = "Светлана".into();
    a.pin_edit()?;
    let status = std::process::Command::new(std::env::current_exe()?)
        .env("KINETRA_TEST_LOCK_PEER", root)
        .args([
            "--exact",
            "editor::folder::team::tests::team_lock_process_and_abandoned_owner",
            "--nocapture",
        ])
        .status()?;
    assert!(status.success());
    assert_eq!(locks::owners(root)?.len(), 1);
    a.switch_tab(B)?;
    a.pin_edit()?;
    assert_eq!(locks::owners(root)?[B], "Светлана");
    Ok(())
}
#[test]
fn team_same_part_conflict_keeps_both_versions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    // An external writer, such as a legacy client, ignores logical locks.
    let other = tempfile::tempdir()?;
    sample(other.path())?;
    let mut alice = open(other.path(), A)?;
    let mut bob = open(root, A)?;
    set(&mut alice, "Малое", "14")?;
    set(&mut bob, "Малое", "15")?;
    alice.save_all()?;
    fs::copy(other.path().join(A), root.join(A))?;
    let before = fs::read(root.join(A))?;
    bob.sync_team_now()?;
    assert!(bob.folder.as_ref().unwrap().team.conflicts.contains(A));
    assert_eq!(parameter(&bob.doc, "Малое"), "15");
    assert!(bob.save_all().is_err());
    assert_eq!(before, fs::read(root.join(A))?);
    let copy = bob.keep_copy_and_sync()?;
    assert_eq!(parameter(&bob.doc, "Малое"), "14");
    assert_eq!(parameter(&open(&copy, A)?.doc, "Малое"), "15");
    Ok(())
}

#[test]
fn team_autosave_heartbeat_and_new_file_list() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut a = open(root, A)?;
    let mut b = open(root, B)?;
    let lease = Presence::join(root)?;
    let pulse = lease.writer(Peer {
        name: "Нина".into(),
        part: A.into(),
        editing: true,
    })?;
    assert!(
        scan::inspect(root, &Files::new(), Some(pulse))?
            .peers
            .is_empty()
    );
    let seen = scan::inspect(root, &Files::new(), None)?;
    assert_eq!(seen.peers.len(), 1);
    assert_eq!(seen.peers[0].part, A);
    assert!(seen.peers[0].editing);
    drop(lease);
    assert!(scan::inspect(root, &Files::new(), None)?.peers.is_empty());
    set(&mut a, "Малое", "14")?;
    let now = Instant::now();
    a.maybe_publish(now);
    assert!(a.has_pending_changes());
    a.folder.as_mut().unwrap().team.autosave = true;
    a.maybe_publish(now);
    assert!(a.has_pending_changes());
    a.maybe_publish(now + Duration::from_secs(5));
    assert!(!a.has_pending_changes(), "{}", a.message);
    a.folder
        .as_mut()
        .unwrap()
        .new_part("Вал.sldrcad", &Document::default())?;
    b.sync_team_now()?;
    assert!(
        b.folder
            .as_ref()
            .unwrap()
            .names
            .contains(&"Вал.sldrcad".to_string())
    );
    assert_eq!(
        parameter(&b.folder.as_ref().unwrap().tabs[A].doc, "Малое"),
        "14"
    );
    Ok(())
}

#[test]
fn team_excel_then_peer_save_converges() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut a = open(root, A)?;
    let mut b = open(root, B)?;
    let path = root.join(shared::BOOK);
    let (_, mut rows) = atelier::parameters::workbook::read(&path, &[])?;
    rows[0].expression = "65".into();
    fs::write(&path, atelier::parameters::checkpoint_sheet(&rows)?)?;
    a.sync_team_now()?;
    b.sync_team_now()?;
    assert_eq!(parameter(&a.doc, "Левая"), "65");
    assert!((b.doc.parts[0].volume - 34560.).abs() < 1e-4);
    rows[0].expression = "70".into();
    fs::write(&path, atelier::parameters::checkpoint_sheet(&rows)?)?;
    a.sync_team_now()?;
    b.sync_team_now()?;
    assert_eq!(parameter(&a.doc, "Левая"), "70");
    assert!((b.doc.parts[0].volume - 125. * 25. * 12.5).abs() < 1e-4);
    a.save_all()?;
    b.sync_team_now()?;
    assert!(!b.has_pending_changes());
    set(&mut a, "Левая", "75")?;
    set(&mut b, "Левая", "85")?;
    a.save_all()?;
    assert!(b.sync_team_now().is_err());
    assert_eq!(parameter(&b.doc, "Левая"), "85");
    assert!(b.save_all().is_err());
    assert_eq!(parameter(&open(root, A)?.doc, "Левая"), "75");
    Ok(())
}

#[test]
fn team_local_workbook_and_repeated_occurrences() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let model = File::load(&home::sample_path("sketch-parameters.sldrcad"))?;
    let first = Project::create(dir.path(), "Корпус", &model, false)?;
    let root = first.parent().unwrap();
    let mut a = open(root, FIRST)?;
    a.insert_file(FIRST)?;
    a.insert_file(FIRST)?;
    a.save_all()?;
    let mut observer = open(root, ASSEMBLY)?;
    a.switch_tab(FIRST)?;
    set(&mut a, "W", "100")?;
    a.save_all()?;
    observer.sync_team_now()?;
    assert_eq!(observer.doc.parts.len(), 2);
    for b in &observer.doc.parts {
        assert!((b.volume - 50000.).abs() < 1e-4, "{}", observer.message);
    }
    assert!(!observer.has_pending_changes());
    Ok(())
}

#[test]
fn team_invalid_sheet_does_not_replace_open_models() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut observer = open(root, ASSEMBLY)?;
    let before = observer.doc.bytes()?;
    let path = root.join(shared::BOOK);
    let (_, mut rows) = atelier::parameters::workbook::read(&path, &[])?;
    fs::write(&path, b"incomplete Excel file")?;
    assert!(observer.sync_team_now().is_err());
    assert_eq!(before, observer.doc.bytes()?);
    rows[0].expression = "65".into();
    fs::write(&path, atelier::parameters::checkpoint_sheet(&rows)?)?;
    observer.sync_team_now()?;
    assert!((observer.doc.parts[1].volume - 34560.).abs() < 1e-4);
    Ok(())
}

#[test]
fn team_parallel_save_in_separate_processes() -> Result<()> {
    if let Some(dir) = std::env::var_os("KINETRA_TEST_TEAM_PEER") {
        let root = Path::new(&dir);
        let mut b = open(root, B)?;
        set(&mut b, "ВысотаПланки", "Ширина / 4")?;
        fs::write(root.join("ready"), b"1")?;
        for _ in 0..600 {
            if root.join("go").exists() {
                b.save_all()?;
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        return Err("Не дождались второго процесса".into());
    }
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    sample(root)?;
    let mut a = open(root, A)?;
    let mut assembly = open(root, ASSEMBLY)?;
    set(&mut a, "Малое", "14")?;
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .env("KINETRA_TEST_TEAM_PEER", root)
        .args([
            "--exact",
            "editor::folder::team::tests::team_parallel_save_in_separate_processes",
            "--nocapture",
        ])
        .spawn()?;
    for _ in 0..1200 {
        if root.join("ready").exists() || child.try_wait()?.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let ready = root.join("ready").exists();
    fs::write(root.join("go"), b"1")?;
    let local = a.save_all();
    let status = child.wait()?;
    assert!(ready && status.success(), "peer {status}");
    local?;
    let ctx = Context::default();
    assembly.folder.as_mut().unwrap().team.force = true;
    for _ in 0..300 {
        assembly.watch_team(&ctx);
        if parameter(&assembly.doc, "Малое") == "14" {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert_eq!(
        parameter(&assembly.doc, "Малое"),
        "14",
        "{}",
        assembly.message
    );
    assert_eq!(parameter(&assembly.doc, "ВысотаПланки"), "Ширина / 4");
    assert!(!storage::journal::pending(root));
    Ok(())
}
