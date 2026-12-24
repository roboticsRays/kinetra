//! Each edited tab owns one checkpoint per editing session. Never use a
//! project path as the checkpoint destination, even for an untitled model.
use super::*;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use std::sync::{Arc, Mutex};

#[derive(Default)]
struct State {
    saved: Option<(PathBuf, u64, storage::Hash)>,
    closed: bool,
}
#[derive(Default)]
pub(in crate::editor) struct Checkpoint {
    state: Arc<Mutex<State>>,
}

struct Snapshot {
    state: Arc<Mutex<State>>,
    name: String,
    revision: u64,
    data: Vec<u8>,
}
impl Checkpoint {
    fn prepare(&self, root: &Path, source: &str, doc: &Document) -> Result<Option<Snapshot>> {
        let state = self.state.lock().map_err(|_| "Ошибка состояния копии")?;
        if state.saved.as_ref().is_some_and(|(path, rev, _)| {
            *rev == doc.revision && path.parent() == Some(root) && path.is_file()
        }) {
            return Ok(None);
        }
        Ok(Some(Snapshot {
            state: self.state.clone(),
            name: source.to_owned(),
            revision: doc.revision,
            data: doc.bytes()?,
        }))
    }

    pub(in crate::editor) fn finish(&mut self) {
        // Detach the saved generation. A delayed worker must never recreate
        // a draft after Save, or replace a new tab's checkpoint.
        let old = std::mem::take(&mut self.state);
        let mut state = old.lock().unwrap_or_else(|e| e.into_inner());
        state.closed = true;
        if let Some((path, _, hash)) = state.saved.take()
            && matches!(storage::current(&path), Ok(Some(current)) if current==hash)
        {
            let _ = fs::remove_file(path);
        }
    }
}

impl Snapshot {
    fn write(self, root: &Path) -> Result<()> {
        let mut state = self.state.lock().map_err(|_| "Ошибка состояния копии")?;
        if state.closed {
            return Ok(());
        }
        fs::create_dir_all(root)?;
        let path = if let Some((path, _, hash)) = &state.saved
            && path.parent() == Some(root)
            && storage::current(path)? == Some(*hash)
        {
            storage::checkpoint(path, &self.data)?;
            path.clone()
        } else {
            let name: String = stem(&self.name)
                .chars()
                .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
                .take(48)
                .collect();
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let path = root.join(format!("{stamp}-{}-{name}.sldrcad", std::process::id()));
            storage::create(&path, &self.data)?;
            path
        };
        state.saved = Some((path, self.revision, storage::digest(&self.data)));
        Ok(())
    }
}

type ModelWriter = std::thread::JoinHandle<Vec<String>>;

#[derive(Default)]
pub(in crate::editor) struct Panel {
    job: Option<ModelWriter>,
    pub open: bool,
    next: Option<f64>,
    files: Option<Vec<(PathBuf, String)>>,
    status: String,
    pub(super) interrupted: Option<(PathBuf, String)>,
    pub(super) problem: String,
}

fn entries(root: &Path) -> Result<Vec<(PathBuf, String)>> {
    if !root.try_exists()? {
        return Ok(Vec::new());
    }
    let mut list = Vec::new();
    for file in fs::read_dir(root)? {
        let file = file?;
        let path = file.path();
        if !file.file_type()?.is_file()
            || path.extension().and_then(|e| e.to_str()) != Some("sldrcad")
        {
            continue;
        }
        let time = file.metadata()?.modified()?;
        let name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("Модель");
        let title = name.splitn(3, '-').nth(2).unwrap_or(name);
        let minutes = time.elapsed().unwrap_or_default().as_secs() / 60;
        let age = match minutes {
            0 => "только что".to_owned(),
            1..=59 => format!("{minutes} мин назад"),
            60..=1439 => format!("{} ч назад", minutes / 60),
            _ => format!("{} дн. назад", minutes / 1440),
        };
        list.push((time, format!("{title} · {age}"), path));
    }
    list.sort_by_key(|(t, _, _)| std::cmp::Reverse(*t));
    Ok(list
        .into_iter()
        .map(|(_, label, path)| (path, label))
        .collect())
}

impl Editor {
    pub(super) fn collect_models(&mut self, wait: bool) -> Result<()> {
        let job = &mut self.model_recovery.job;
        if job.as_ref().is_some_and(|j| wait || j.is_finished()) {
            let errors = job
                .take()
                .unwrap()
                .join()
                .map_err(|_| "Запись копии прервана")?;
            self.model_recovery.files = None;
            if !errors.is_empty() {
                return Err(errors.join("\n").into());
            }
        }
        Ok(())
    }

    pub(in crate::editor) fn checkpoint_models(&mut self, root: &Path) -> Result<()> {
        self.collect_models(false)?;
        if self.model_recovery.job.is_some() {
            return Ok(());
        }
        let mut tasks = Vec::new();
        let mut errors = Vec::new();
        let mut prepare = |checkpoint: &Checkpoint, name: &str, doc: &Document| match checkpoint
            .prepare(root, name, doc)
        {
            Ok(Some(snapshot)) => tasks.push(snapshot),
            Err(e) => errors.push(format!("{name} · {e}")),
            Ok(None) => {}
        };
        if self.project.dirty {
            prepare(&self.checkpoint, filename(&self.path), &self.doc);
        }
        if let Some(p) = &self.folder {
            for (name, tab) in &p.tabs {
                if tab.dirty {
                    prepare(&tab.checkpoint, name, &tab.doc);
                }
            }
        }
        if !tasks.is_empty() {
            let root = root.to_owned();
            self.model_recovery.job = Some(
                std::thread::Builder::new()
                    .name("model-checkpoints".into())
                    .spawn(move || {
                        let mut failures = Vec::new();
                        for task in tasks {
                            let name = task.name.clone();
                            if let Err(e) = task.write(&root) {
                                failures.push(format!("{name} · {e}"));
                            }
                        }
                        failures
                    })?,
            );
        }
        if !errors.is_empty() {
            return Err(errors.join("\n").into());
        }
        Ok(())
    }

    pub(in crate::editor) fn recover_model(&mut self, path: &Path) -> Result<()> {
        if self.draft.is_some() {
            return Err("Сначала завершите эскиз".into());
        }
        if self.folder.is_none() && self.has_pending_changes() {
            return Err("Сначала сохраните открытый документ и исходники.".into());
        }
        let source = path.to_str().ok_or("Недопустимый путь к копии")?;
        if self.folder.is_some() {
            return self.restored_tab(File::load(source)?, "Восстановлено.sldrcad");
        }
        let mut dest = PathBuf::from("Восстановлено.sldrcad");
        for i in 2.. {
            if !dest.try_exists()? {
                break;
            }
            dest = PathBuf::from(format!("Восстановлено {i}.sldrcad"));
        }
        self.load_workspace(source, &dest.to_string_lossy())?;
        self.project.changed();
        self.saved_revision = u64::MAX;
        Ok(())
    }

    pub(in crate::editor) fn model_recovery_ui(&mut self, ctx: &Context, root: &Path) {
        let sessions = root.with_file_name("Sessions");
        self.sessions_ui(ctx, &sessions);
        self.interrupted_save_ui(ctx);
        if let Err(e) = self.collect_models(false) {
            self.message = format!("Ошибка автосохранения модели · {e}");
        }
        if self.model_recovery.job.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if !cfg!(test)
            && ((self.folder.is_some() && self.code.dirty())
                || self.project.dirty
                || self
                    .folder
                    .as_ref()
                    .is_some_and(|p| p.tabs.values().any(|t| t.dirty)))
        {
            let (now, busy) = ctx.input(|i| (i.time, i.pointer.any_down() || !i.events.is_empty()));
            let due = *self.model_recovery.next.get_or_insert(now + 60.);
            if now >= due && !busy {
                self.model_recovery.next = Some(now + 60.);
                self.model_recovery.files = None;
                if let Err(e) = self.queue_session(&sessions, ctx) {
                    self.message = format!("Ошибка сохранения сеанса · {e}");
                }
                if let Err(e) = self.checkpoint_models(root) {
                    self.message = format!("Ошибка автосохранения модели · {e}");
                }
            }
            ctx.request_repaint_after(Duration::from_secs_f64(
                (self.model_recovery.next.unwrap() - now).clamp(1., 60.),
            ));
        } else {
            self.model_recovery.next = None
        }
        if !self.model_recovery.open {
            self.model_recovery.files = None;
            self.model_recovery.status.clear();
            return;
        }
        let panel = &mut self.model_recovery;
        if panel.files.is_none() {
            match entries(root) {
                Ok(files) => panel.files = Some(files),
                Err(e) => {
                    panel.status = e.to_string();
                    panel.files = Some(Vec::new());
                }
            }
        }
        let mut chosen = None;
        Window::new("Восстановление 3D-модели").open(&mut panel.open).vscroll(true).default_width(455.).show(ctx,|ui|{
            ui.label(if self.folder.is_some(){
                "Копия откроется в новом файле текущего проекта."
            }else{
                "Копия откроется отдельно. Исходный файл останется без изменений."
            });
            ui.small("Копии содержат принятые изменения одной вкладки. Программы Arduino и схемы сохраняйте отдельно.");
            ui.small(root.display().to_string());
            ui.separator();
            if let Some(files)=&panel.files {
                if files.is_empty(){ui.label("Нет сохранённых копий моделей");}
                for (path,label) in files {
                    if ui.button(label).on_hover_text(path.display().to_string()).clicked(){
                        chosen=Some(path.clone());
                    }
                }
            }
            if !panel.status.is_empty(){ui.colored_label(ui.colors().error,&panel.status);}
        });
        if let Some(path) = chosen {
            match self.recover_model(&path) {
                Ok(()) => {
                    self.model_recovery.open = false;
                    self.message = "Открыта восстановленная копия модели".into();
                }
                Err(e) => self.model_recovery.status = e.to_string(),
            }
        }
    }

    fn interrupted_save_ui(&mut self, ctx: &Context) {
        let Some((root, source)) = self.model_recovery.interrupted.clone() else {
            return;
        };
        let mut action = None;
        let mut cancel = false;
        Window::new("Сохранение проекта прервано")
            .collapsible(false).resizable(false).default_width(470.)
            .show(ctx,|ui|{
                ui.strong(root.display().to_string());
                ui.label("Часть файлов могла остаться в предыдущей версии. Выберите один вариант для всей модели, программ Arduino и схем.");
                ui.label("Если после сбоя файлы изменились на диске, восстановление остановится.");
                if !self.model_recovery.problem.is_empty(){
                    ui.colored_label(ui.colors().error,&self.model_recovery.problem);
                }
                ui.separator();
                ui.horizontal_wrapped(|ui|{
                    if ui.add(primary("Завершить сохранение")).clicked(){action=Some(true);}
                    if ui.button("Вернуть предыдущую версию").clicked(){action=Some(false);}
                    cancel=ui.button("Отмена").clicked();
                });
            });
        if cancel {
            self.model_recovery.interrupted = None;
        }
        if let Some(complete) = action {
            match storage::journal::restore(&root, complete) {
                Ok(n) => {
                    self.model_recovery.interrupted = None;
                    self.project_form = None;
                    self.message = format!("Проект восстановлен · файлов {n}");
                    self.request_switch(source.clone(), source);
                }
                Err(e) => self.model_recovery.problem = e.to_string(),
            }
        }
    }
}

#[test]
fn delayed_checkpoint_cannot_reappear_after_save() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut tab = Checkpoint::default();
    let doc = Document::default();
    let old = tab.prepare(dir.path(), "A.sldrcad", &doc)?.unwrap();
    tab.finish();
    let current = tab.prepare(dir.path(), "B.sldrcad", &doc)?.unwrap();
    current.write(dir.path())?;
    old.write(dir.path())?;
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    tab.finish();
    assert_eq!(fs::read_dir(dir.path())?.count(), 0);
    Ok(())
}
