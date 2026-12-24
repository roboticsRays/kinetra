//! Windows Common Item Dialogs. Keep the editor's event loop running while
//! Explorer is open, including team lock renewal and rendering.
use super::*;
use rfd::FileDialog;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) enum Kind {
    Open,
    ProjectFolder,
    Parent,
    Import(&'static [&'static str]),
    Save { copy: bool },
}

pub(super) fn attach(ctx: &Context, frame: &eframe::Frame) {
    ctx.data_mut(|d| d.insert_temp(Id::new("dialog-owner"), FileDialog::new().set_parent(frame)));
}

#[derive(Default)]
pub(super) struct Picker(Option<Receiver<Option<PathBuf>>>);

impl Picker {
    pub(super) fn active(&self) -> bool {
        self.0.is_some()
    }

    pub(super) fn start(&mut self, ctx: &Context, kind: Kind, path: &str) -> Result<()> {
        if self.active() {
            return Ok(());
        }
        let dialog = ctx
            .data(|d| d.get_temp::<FileDialog>(Id::new("dialog-owner")))
            .ok_or("Недоступно окно выбора файла")?;
        let path = PathBuf::from(path.trim().trim_matches('"'));
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::Builder::new()
            .name("file-dialog".into())
            .spawn(move || {
                let _ = tx.send(select(dialog, kind, &path));
                repaint.request_repaint();
            })?;
        self.0 = Some(rx);
        Ok(())
    }

    // Pending, cancelled and selected must stay distinct. In particular,
    // Escape in a file dialog must not close the enclosing CAD command.
    pub(super) fn poll(&mut self) -> Option<Result<Option<String>>> {
        let response = match self.0.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Окно выбора файла закрылось с ошибкой".into()),
            Ok(None) => Ok(None),
            Ok(Some(p)) => p
                .into_os_string()
                .into_string()
                .map(Some)
                .map_err(|_| "Проверьте символы в пути к файлу".into()),
        };
        self.0 = None;
        Some(response)
    }

    #[cfg(test)]
    pub(super) fn answered(path: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        tx.send(path).unwrap();
        Self(Some(rx))
    }
}

fn select(mut dialog: FileDialog, kind: Kind, path: &Path) -> Option<PathBuf> {
    // When the document has no location, let Windows remember the last folder.
    if path.is_absolute()
        && let Some(dir) = path.ancestors().find(|p| p.is_dir())
    {
        dialog = dialog.set_directory(dir);
    }
    match kind {
        Kind::Open => dialog
            .set_title("Открыть проект или модель")
            .add_filter(
                "Все поддерживаемые файлы",
                &["sldrcad", "sldrproj", "step", "stp", "stl"],
            )
            .add_filter("Модели и сборки Кинетры", &["sldrcad"])
            .add_filter("Проекты Кинетры", &["sldrproj"])
            .add_filter("STEP", &["step", "stp"])
            .add_filter("STL", &["stl"])
            .pick_file(),
        Kind::Import(ext) => {
            let mut dialog = dialog
                .set_title("Выберите файл модели")
                .add_filter("Поддерживаемые модели", ext);
            if ext.len() > 1 {
                for (title, formats) in [
                    ("Кинетра", &["sldrcad"][..]),
                    ("STEP", &["step", "stp"][..]),
                    ("STL", &["stl"][..]),
                    ("OBJ", &["obj"][..]),
                    ("3MF", &["3mf"][..]),
                ] {
                    if ext.contains(&formats[0]) {
                        dialog = dialog.add_filter(title, formats);
                    }
                }
            }
            dialog.pick_file()
        }
        Kind::Parent => dialog.set_title("Где создать папку проекта?").pick_folder(),
        Kind::ProjectFolder => dialog
            .set_title("Выберите папку с project.sldrproj")
            .pick_folder(),
        Kind::Save { copy } => dialog
            .set_title(if copy {
                "Сохранить копию модели"
            } else {
                "Сохранить модель как"
            })
            .set_file_name(suggested_name(path, copy))
            .add_filter("Модель или сборка Кинетры", &["sldrcad"])
            .save_file(),
    }
}

fn suggested_name(path: &Path, copy: bool) -> String {
    let name = path
        .file_stem()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("Деталь");
    if copy {
        format!("{name} — копия.sldrcad")
    } else {
        format!("{name}.sldrcad")
    }
}

impl Editor {
    pub(super) fn native_save(&mut self, ctx: &Context) {
        let Some(path) = self.shell.save_path.as_deref() else {
            return;
        };
        let copy = self.folder.is_some();
        let picker = &mut self.shell.save_picker;
        if !picker.active()
            && let Err(e) = picker.start(ctx, Kind::Save { copy }, path)
        {
            self.message = e.to_string();
            self.shell.save_path = None;
            return;
        }
        let Some(result) = picker.poll() else { return };
        self.shell.save_path = None;
        match result {
            Ok(Some(path)) => self.save_as(path),
            Ok(None) => {}
            Err(e) => self.message = e.to_string(),
        }
    }

    pub(super) fn show_in_explorer(&mut self) {
        let mut command = std::process::Command::new("explorer.exe");
        let path = Path::new(&self.path);
        if self.baseline.is_some()
            && path.is_file()
            && let Ok(file) = std::path::absolute(path)
        {
            command.arg("/select,").arg(file);
        } else if let Some(project) = &self.folder {
            command.arg(&project.root);
        } else {
            command.arg(self.start_directory());
        }
        if let Err(e) = command.spawn() {
            self.message = format!("Не удалось открыть Проводник · {e}");
        }
    }
}

#[cfg(test)]
mod tests;
