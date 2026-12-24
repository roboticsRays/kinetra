//! A folder checkpoint is an immutable, complete project in the user's state
//! directory. Publish it only after the model tabs, sketch sources and circuits
//! are all in place. Never use a saved source path as a restore destination.
use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) type Files = BTreeMap<PathBuf, Vec<u8>>;
#[derive(Serialize, Deserialize)]
struct Info {
    origin: String,
    active: String,
    timestamp: u64,
}

fn managed(relative: &Path) -> bool {
    let Some(name) = relative.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !valid_name(name) {
        return false;
    }
    match relative.parent().and_then(|p| p.to_str()) {
        Some("") => name == INDEX || cad_name(name) || name.ends_with(".parameters.xlsx") || name == shared::BOOK,
        Some("Arduino") => {
            matches!(
                relative.extension().and_then(|v| v.to_str()),
                Some("ino" | "cpp" | "h" | "hpp" | "c" | "sldrcircuit")
            ) && !relative
                .file_stem()
                .is_some_and(|s| s.to_string_lossy().to_lowercase().ends_with(".bak"))
        }
        _ => false,
    }
}

pub(super) fn materialize(source: &Path, out: &Path, overrides: Files) -> Result<()> {
    storage::journal::snapshot(source, || copy_files(source, out, overrides))?;
    Project::open(out.to_owned())?;
    if !regular(&out.join(ASSEMBLY)) {
        return Err("Отсутствует сборка проекта".into());
    }
    Ok(())
}

fn copy_files(source: &Path, out: &Path, overrides: Files) -> Result<()> {
    fs::create_dir(out)?;
    fs::create_dir(out.join("Arduino"))?;
    for sub in ["", "Arduino"] {
        let dir = source.join(sub);
        if dir.is_symlink() {
            return Err("Папка проекта не должна быть ссылкой".into());
        }
        if !dir.try_exists()? {
            continue;
        }
        for item in fs::read_dir(dir)? {
            let item = item?;
            let relative = Path::new(sub).join(item.file_name());
            if !managed(&relative) || overrides.contains_key(&relative) {
                continue;
            }
            if !item.file_type()?.is_file() || item.metadata()?.len() > 32_000_000 {
                return Err(format!("Проверьте файл проекта · {}", relative.display()).into());
            }
            storage::create(&out.join(relative), &fs::read(item.path())?)?;
        }
    }
    for (name, data) in overrides {
        if !managed(&name) || data.len() > 32_000_000 {
            return Err("Недопустимый файл сеанса".into());
        }
        storage::create(&out.join(name), &data)?;
    }
    Ok(())
}

fn publish(base: &Path, root: &Path, active: String, edits: Files) -> Result<PathBuf> {
    fs::create_dir_all(base)?;
    let dir = tempfile::Builder::new()
        .prefix("writing-")
        .tempdir_in(base)?;
    let info = Info {
        origin: root.display().to_string(),
        active,
        timestamp: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
    };
    materialize(root, &dir.path().join("project"), edits)?;
    storage::create(
        &dir.path().join("session.json"),
        &serde_json::to_vec(&info)?,
    )?;
    let dest = base.join(format!(
        "session-{}-{}",
        info.timestamp,
        dir.path().file_name().unwrap().to_string_lossy()
    ));
    fs::rename(dir.path(), &dest)?;
    Ok(dest)
}

fn info(dir: &Path) -> Result<Info> {
    let file = dir.join("session.json");
    if dir.is_symlink() || !regular(&file) || file.metadata()?.len() > 64_000 {
        return Err("Не удалось прочитать описание сеанса".into());
    }
    let meta: Info = serde_json::from_slice(&fs::read(file)?)?;
    if !cad_name(&meta.active) {
        return Err("Неверное имя активной модели".into());
    }
    Ok(meta)
}

fn restore(dir: &Path, base: &Path) -> Result<PathBuf> {
    let state = info(dir)?;
    fs::create_dir_all(base)?;
    let copy = tempfile::Builder::new()
        .prefix("Recovered-")
        .tempdir_in(base)?;
    let out = copy.path().join("project");
    materialize(&dir.join("project"), &out, Files::new())?;
    let active = out.join(&state.active);
    File::load(active.to_str().ok_or("Недопустимое имя файла")?)?;
    let _ = copy.keep();
    Ok(active)
}

fn remove(base: &Path, dir: &Path) -> Result<()> {
    if dir.parent() != Some(base)
        || !dir
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("session-"))
    {
        return Err("Недопустимая папка сеанса".into());
    }
    info(dir)?;
    fs::remove_dir_all(dir)?;
    Ok(())
}

fn list(base: &Path) -> Result<Vec<(PathBuf, Info)>> {
    let mut files = vec![];
    if base.try_exists()? {
        for entry in fs::read_dir(base)? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with("session-")
                && let Ok(meta) = info(&entry.path())
            {
                files.push((entry.path(), meta));
            }
        }
    }
    files.sort_by_key(|(_, m)| std::cmp::Reverse(m.timestamp));
    Ok(files)
}

type Job = std::thread::JoinHandle<std::result::Result<PathBuf, String>>;
#[derive(Default)]
pub(in crate::editor) struct Sessions {
    pub(in crate::editor) open: bool,
    started: bool,
    job: Option<Job>,
    latest: Option<PathBuf>,
    discard_job: bool,
    entries: Option<Vec<(PathBuf, Info)>>,
    confirm: Option<PathBuf>,
    error: String,
}

impl Sessions {
    pub(super) fn saved(&mut self) {
        if let Some(dir) = self.latest.take()
            && let Some(base) = dir.parent()
        {
            let _ = remove(base, &dir);
        }
        self.discard_job = true;
        self.entries = None;
    }
    fn collect(&mut self, base: &Path) {
        if !self.job.as_ref().is_some_and(|job| job.is_finished()) {
            return;
        }
        let result = self
            .job
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err("Запись сеанса прервана".into()));
        self.entries = None;
        match result {
            Ok(dir) if self.discard_job => {
                let _ = remove(base, &dir);
            }
            Ok(dir) => {
                if let Some(prev) = self.latest.replace(dir) {
                    let _ = remove(base, &prev);
                }
            }
            Err(e) => self.error = e,
        }
    }
    pub(super) fn switch(&mut self) {
        // A discarded workspace may still have its last useful checkpoint.
        self.latest = None;
        self.job = None;
        self.entries = None;
    }
}

impl Editor {
    pub(super) fn session_edits(&self) -> Result<Files> {
        let folder = self.folder.as_ref().ok_or("Нет открытого проекта")?;
        let mut files = Files::new();
        folder.shared.checkpoint(&mut files)?;
        let mut store =
            |name: &str, doc: &Document, baseline: Option<&storage::Baseline>| -> Result<()> {
                if folder.shared.contains(name) {
                    files.insert(name.into(), doc.model_bytes(false)?);
                    return Ok(());
                }
                let old = baseline.and_then(|b| b.workbook.as_ref());
                let linked = old.is_some() || !doc.variables.is_empty();
                if linked {
                    let key = Path::new(name).with_extension("parameters.xlsx");
                    let path = folder.root.join(&key);
                    // Keep the original formatting only when both the sheet
                    // and the variables still agree with the open model.
                    let reuse = old.is_some_and(|(hash, vars)| {
                        vars == &doc.variables
                            && storage::current(&path).ok().flatten() == Some(*hash)
                    });
                    if !reuse {
                        files.insert(key, atelier::parameters::checkpoint_sheet(&doc.variables)?);
                    }
                }
                files.insert(name.into(), doc.model_bytes(linked)?);
                Ok(())
            };
        store(filename(&self.path), &self.doc, self.baseline.as_ref())?;
        for (name, t) in &folder.tabs {
            if t.dirty {
                store(name, &t.doc, t.baseline.as_ref())?;
            }
        }
        self.code.checkpoint_files(&mut files)?;
        Ok(files)
    }
    pub(super) fn queue_session(&mut self, base: &Path, ctx: &Context) -> Result<()> {
        let Some(p) = &self.folder else { return Ok(()) };
        if self.sessions.job.is_some() {
            return Ok(());
        }
        let inputs = self.session_edits()?;
        let root = p.root.clone();
        let base = base.to_owned();
        let active = filename(&self.path).to_owned();
        let ui = ctx.clone();
        self.sessions.discard_job = false;
        self.sessions.job = Some(
            std::thread::Builder::new()
                .name("project-checkpoint".into())
                .spawn(move || {
                    let result = publish(&base, &root, active, inputs).map_err(|e| e.to_string());
                    ui.request_repaint();
                    result
                })?,
        );
        Ok(())
    }

    pub(super) fn sessions_ui(&mut self, ctx: &Context, base: &Path) {
        let state = &mut self.sessions;
        if !state.started && !cfg!(test) {
            state.started = true;
            if let Ok(files) = list(base)
                && !files.is_empty()
            {
                state.open = true;
                state.entries = Some(files);
            }
        }
        state.collect(base);
        if state.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        if !state.open {
            if !state.error.is_empty() {
                self.message = format!(
                    "Ошибка сохранения сеанса · {}",
                    std::mem::take(&mut state.error)
                );
            }
            state.entries = None;
            state.confirm = None;
            return;
        }
        if state.entries.is_none() {
            match list(base) {
                Ok(items) => state.entries = Some(items),
                Err(e) => {
                    state.error = e.to_string();
                    state.entries = Some(vec![]);
                }
            }
        }
        let mut load = None;
        let mut delete = None;
        Window::new("Восстановление проекта").open(&mut state.open).default_width(510.).vscroll(true).show(ctx,|ui|{
            ui.label("Модели, код Arduino и схемы откроются в отдельной папке. Оригиналы останутся без изменений.");
            if let Some(files)=&state.entries{
                if files.is_empty(){ui.label("Нет сохранённых сеансов");}
                for (dir,meta) in files {
                    ui.separator();
                    let now=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                    let age=now.saturating_sub(meta.timestamp)/60;
                    ui.strong(format!("{} · {} мин назад",meta.active,age));
                    ui.label(&meta.origin);
                    ui.horizontal_wrapped(|ui|{
                        if state.confirm.as_ref()==Some(dir) {
                            if ui.button("Удалить копию сеанса").clicked(){delete=Some(dir.clone());}
                            if ui.button("Отмена").clicked(){state.confirm=None;}
                        }else{
                            if ui.button("Восстановить в новую папку").clicked(){load=Some(dir.clone());}
                            if ui.button("Удалить…").clicked(){state.confirm=Some(dir.clone());}
                        }
                    });
                }
            }
            if !state.error.is_empty(){ui.colored_label(ui.colors().error,&state.error);}
        });
        if let Some(dir) = delete {
            if let Err(e) = remove(base, &dir) {
                state.error = e.to_string();
            }
            state.entries = None;
            state.confirm = None;
        }
        if let Some(dir) = load {
            match restore(&dir, &base.with_file_name("Recovered")) {
                Ok(path) => {
                    state.open = false;
                    self.open_recovered_session(path);
                }
                Err(e) => state.error = e.to_string(),
            }
        }
    }
    fn open_recovered_session(&mut self, path: PathBuf) {
        let s = path.display().to_string();
        self.message = format!("Восстановленная копия · {s}");
        self.request_switch(s.clone(), s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_tabs_code_and_circuit_recover_in_an_independent_folder() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("Проект");
        let first = Project::create(temp.path(), "Проект", &Document::default(), true)?;
        let sessions = temp.path().join("Sessions");
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.open_project(first.to_str().unwrap());
        let sample = File::load(&home::sample_path("interference.sldrcad"))?;
        e.change(sample.clone());
        e.switch_tab(ASSEMBLY)?;
        e.change(sample);
        e.code.edit_for_checkpoint();
        let program = root.join("Arduino/Arduino.ino");
        let original = fs::read(&program)?;
        fs::write(root.join("Arduino/Helper.h"), "// helper")?;
        fs::write(root.join("Arduino/old.bak.ino"), "// ignore")?;
        let dir = publish(&sessions, &root, ASSEMBLY.into(), e.session_edits()?)?;
        assert_eq!(list(&sessions)?.len(), 1);
        let copy = restore(&dir, &temp.path().join("Recovered"))?;
        let folder = copy.parent().unwrap();
        assert_ne!(folder, root);
        assert!(File::load(first.to_str().unwrap())?.parts.is_empty());
        assert_eq!(fs::read(&program)?, original);
        assert_eq!(
            File::load(folder.join(FIRST).to_str().unwrap())?
                .parts
                .len(),
            2
        );
        assert_eq!(File::load(copy.to_str().unwrap())?.parts.len(), 2);
        assert!(fs::read_to_string(folder.join("Arduino/Arduino.ino"))?.ends_with("// session"));
        assert!(folder.join("Arduino/Helper.h").is_file());
        assert!(!folder.join("Arduino/old.bak.ino").exists());
        assert_eq!(
            firmware::Program::from_project(folder)?.circuits()?[0].1,
            solidarcad_firmware::Scene::blink()
        );
        assert!(remove(&sessions, &root).is_err());
        remove(&sessions, &dir)?;
        assert!(copy.is_file());
        Ok(())
    }

    #[test]
    fn bad_snapshot_path_never_publishes_or_writes_outside() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("test");
        Project::create(temp.path(), "test", &Document::default(), false)?;
        let base = temp.path().join("Sessions");
        let mut edits = Files::new();
        edits.insert("../draft.sldrcad".into(), b"x".to_vec());
        assert!(publish(&base, &root, ASSEMBLY.into(), edits).is_err());
        assert!(list(&base)?.is_empty());
        assert!(!temp.path().join("draft.sldrcad").exists());
        Ok(())
    }
}
