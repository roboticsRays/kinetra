use super::*;
const SECOND: &str = "Крышка.sldrcad";
const OTHER: &str = "Другая.sldrcad";

fn editor() -> Editor {
    Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()))
}
fn open(path: &Path) -> Result<Editor> {
    let mut e = editor();
    let path = path.to_str().unwrap();
    e.load_workspace(path, path)?;
    Ok(e)
}
fn model() -> Result<Document> {
    File::load(&home::sample_path("sketch-parameters.sldrcad"))
}
fn setup(root: &Path) -> Result<Editor> {
    let doc = model()?;
    let first = Project::create(root, "Детали", &doc, false)?;
    let mut e = open(&first)?;
    let mut second = doc.variables.clone();
    second[0].id = 19;
    let distinct = doc.reparameterize(second.clone())?;
    second[1].id = 1;
    second[1].expression = "W / 4".into();
    let other = distinct.reparameterize(second)?;
    let p = e.folder.as_mut().unwrap();
    p.new_part(SECOND, &other)?;
    p.new_part(OTHER, &doc)?;
    Ok(e)
}
fn connect(e: &mut Editor) -> Result<()> {
    e.configure_shared(&[1].into(), [FIRST.into(), SECOND.into()].into())
}
fn assert_volume(doc: &Document, expected: f64) {
    assert!(
        (doc.parts[0].volume - expected).abs() < 1e-4,
        "{} vs {expected}",
        doc.parts[0].volume
    );
}
fn edit_book(e: &Editor, expr: &str) -> Result<()> {
    let p = e.folder.as_ref().unwrap();
    let mut rows = p.shared.links().rows.clone();
    rows[0].expression = expr.into();
    fs::write(p.root.join(BOOK), checkpoint_sheet(&rows)?)?;
    Ok(())
}
#[test]
fn shared_excel_closed_open_local_and_unrelated_parts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut e = setup(dir.path())?;
    let root = e.folder.as_ref().unwrap().root.clone();
    let other = fs::read(root.join(OTHER))?;
    assert!(!e.folder.as_ref().unwrap().tabs.contains_key(SECOND));
    connect(&mut e)?;
    e.save_all()?;
    assert!(root.join(BOOK).is_file());
    assert_eq!(workbook::read(&root.join(BOOK), &[])?.1.len(), 1);
    e.switch_tab(SECOND)?;
    assert_eq!(e.doc.variables[0].id, 19);
    edit_book(&e, "100")?;
    e.reload_shared(false)?;
    assert_volume(&e.doc, 25000.);
    assert_volume(&e.folder.as_ref().unwrap().tabs[FIRST].doc, 50000.);
    e.switch_tab(OTHER)?;
    assert_volume(&e.doc, 25600.);
    e.file(3)?;
    assert_eq!(other, fs::read(root.join(OTHER))?);
    let bytes = fs::read(root.join(BOOK))?;
    for (name, volume) in [(FIRST, 50000.), (SECOND, 25000.)] {
        let path = root.join(name);
        let raw: File = serde_json::from_slice(&fs::read(&path)?)?;
        assert!(!raw.parameter_workbook);
        assert_volume(&File::restore(raw)?, volume);
    }
    let relocated = dir.path().join("Копия");
    fs::rename(&root, &relocated)?;
    let mut e = open(&relocated.join(INDEX))?;
    assert_eq!(bytes, fs::read(relocated.join(BOOK))?);
    edit_book(&e, "60")?;
    let mut fresh = open(&relocated.join(FIRST))?;
    assert_volume(&fresh.doc, 10800.);
    fresh.switch_tab(SECOND)?;
    assert_volume(&fresh.doc, 5400.);
    assert!(fresh.has_pending_changes());
    fresh.save_all()?;
    assert!(!fresh.has_pending_changes());
    assert!(e.reload_shared(true).is_err());
    Ok(())
}
#[test]
fn shared_cad_rename_and_conflicts_are_atomic() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut e = setup(dir.path())?;
    connect(&mut e)?;
    e.save_all()?;
    let root = e.folder.as_ref().unwrap().root.clone();
    let mut rows = e.doc.variables.clone();
    rows[0].expression = "120".into();
    rows[0].name = "Длина".into();
    let doc = e.doc.reparameterize(rows)?;
    assert!(e.apply_shared_edits(&doc)?);
    assert_volume(&e.doc, 86400.);
    let part = &e.folder.as_ref().unwrap().tabs[SECOND].doc;
    assert_eq!(part.variables[1].expression, "Длина / 4");
    assert_volume(part, 43200.);
    let before = fs::read(root.join(FIRST))?;
    let path = root.join(SECOND);
    let old = fs::read(&path)?;
    let original = fs::read(root.join(BOOK))?;
    fs::write(&path, b"changed outside")?;
    assert!(e.save_all().is_err());
    assert_eq!(fs::read(root.join(FIRST))?, before);
    assert_eq!(fs::read(root.join(BOOK))?, original);
    fs::write(&path, old)?;
    e.save_all()?;
    edit_book(&e, "0")?;
    assert!(e.reload_shared(true).is_err());
    let mut recovery = open(&path)?;
    assert!(recovery.folder.as_ref().unwrap().shared.snapshot_only);
    assert_volume(&recovery.doc, 43200.);
    assert!(recovery.save_all().is_err());
    assert_volume(&e.doc, 86400.);
    assert_volume(&e.folder.as_ref().unwrap().tabs[SECOND].doc, 43200.);
    assert!(e.save_all().is_err());
    edit_book(&e, "90")?;
    recovery.reload_shared(true)?;
    assert_volume(&recovery.doc, 18225.);
    e.reload_shared(true)?;
    e.save_all()?;
    assert_eq!(open(&path)?.doc.variables[0].name, "Длина");
    Ok(())
}
#[test]
fn shared_assembly_occurrences_follow_project() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let first = Project::create(dir.path(), "Сборочный проект", &model()?, false)?;
    let mut e = open(&first)?;
    e.insert_file(FIRST)?;
    e.switch_tab(FIRST)?;
    e.configure_shared(&[1].into(), [FIRST.into()].into())?;
    e.save_all()?;
    edit_book(&e, "100")?;
    e.reload_shared(false)?;
    e.switch_tab(ASSEMBLY)?;
    assert_volume(&e.doc, 50000.);
    assert!(e.doc.views.local_edits.is_empty());
    e.save_all()?;
    Ok(())
}

const PLATE: &str = "Пластина.sldrcad";
const BAR: &str = "Планка.sldrcad";
fn demo(dir: &Path) -> Result<Editor> {
    let plate = File::load(&home::sample_path("parameter-formulas.sldrcad"))?;
    let bar = model()?;
    let mut vars = bar.variables.clone();
    vars[0].name = "Ширина".into();
    vars[1].name = "ВысотаПланки".into();
    vars[1].expression = "Ширина / 5".into();
    let bar = bar.reparameterize(vars)?;
    let first = Project::create(dir, "Общие параметры", &Document::default(), false)?;
    let root = first.parent().unwrap();
    fs::rename(&first, root.join(PLATE))?;
    fs::write(root.join(PLATE), plate.bytes()?)?;
    fs::write(root.join(BAR), bar.bytes()?)?;
    let mut e = open(&root.join(PLATE))?;
    e.configure_shared(&[1, 2, 3].into(), [PLATE.into(), BAR.into()].into())?;
    e.insert_file(PLATE)?;
    e.insert_file(BAR)?;
    let mut doc = e.doc.clone();
    let mut spec = doc.parts[1].spec.clone();
    spec.component.pose.t = [-56., 43., 0.];
    doc.parts[1] = Rc::new(spec.make()?);
    doc.solve()?;
    e.change(doc);
    e.save_all()?;
    Ok(e)
}

#[test]
fn shared_demo_rebuilds_both_sources_and_assembly() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut e = demo(dir.path())?;
    let root = e.folder.as_ref().unwrap().root.clone();
    assert!(e.doc.views.local_edits.is_empty());
    if let Some(target) = std::env::var_os("KINETRA_SHARED_EXAMPLE") {
        let out = PathBuf::from(target);
        fs::create_dir(&out)?;
        for n in [PLATE, BAR, ASSEMBLY, INDEX, BOOK] {
            fs::copy(root.join(n), out.join(n))?;
        }
    }
    assert_eq!(e.doc.parts.len(), 2);
    assert!((e.doc.parts[1].volume - 110. * 22. * 11.).abs() < 1e-4);
    edit_book(&e, "65")?;
    e.sync_team_now()?;
    assert!(
        (e.doc.parts[1].volume - 120. * 24. * 12.).abs() < 1e-4,
        "{}",
        e.message
    );
    let expected = (120. * 60. - std::f64::consts::PI * (36. + 64. + 196.)) * 12.;
    assert_volume(&e.doc, expected);
    assert_eq!(e.doc.parts[1].spec.component.pose.t, [-56., 43., 0.]);
    e.save_all()?;
    assert_volume(&open(&root.join(PLATE))?.doc, expected);
    assert_volume(&open(&root.join(BAR))?.doc, 120. * 24. * 12.);
    Ok(())
}

#[cfg(windows)]
#[test]
#[ignore = "Requires desktop Excel"]
fn shared_native_excel_project() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut e = demo(dir.path())?;
    let root = e.folder.as_ref().unwrap().root.clone();
    let output = std::process::Command::new("powershell.exe")
        .env("KINETRA_TEST_BOOK", root.join(BOOK))
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
            $ErrorActionPreference = 'Stop'
            $app = New-Object -ComObject Excel.Application
            try {
                $app.Visible = $false
                $app.DisplayAlerts = $false
                $app.EnableEvents = $false
                $app.AutomationSecurity = 3
                $book = $app.Workbooks.Open($env:KINETRA_TEST_BOOK, 0, $false)
                $sheet = $book.Worksheets.Item(1)
                $sheet.Range('B4').Value2 = [double]65
                $app.CalculateFullRebuild()
                if ($sheet.Range('B6').Value2 -ne 120) {throw 'Expected 120'}
                $sheet.Range('B6').Formula = '=$B$4+B5+10'
                $app.CalculateFullRebuild()
                if ($sheet.Range('B6').Value2 -ne 130) {throw 'Expected 130'}
                $book.Save()
            } finally {
                if ($book) {$book.Close($false)}
                $app.Quit()
                [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($app)
            }
        "#,
        ])
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = fs::read(root.join(BOOK))?;
    e.sync_team_now()?;
    assert!(
        (e.doc.parts[1].volume - 130. * 26. * 13.).abs() < 1e-4,
        "{}",
        e.message
    );
    e.save_all()?;
    assert_eq!(bytes, fs::read(root.join(BOOK))?);
    assert_volume(
        &File::load(root.join(PLATE).to_str().unwrap())?,
        (130. * 65. - std::f64::consts::PI * 296.) * 13.,
    );
    assert_volume(
        &File::load(root.join(BAR).to_str().unwrap())?,
        130. * 26. * 13.,
    );
    Ok(())
}
