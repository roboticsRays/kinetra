use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

type Reply = std::result::Result<Prepared, String>;
pub(in crate::editor) struct Dialog {
    picker: folder::Form,
    extensions: &'static [&'static str],
    selected: Option<u64>,
    convert: bool,
    unit: usize,
    repair: bool,
    keep: bool,
    pending: Option<(u64, Receiver<Reply>, Arc<progress::Progress>)>,
}

impl Dialog {
    fn path(&self) -> &Path {
        Path::new(self.picker.path.trim().trim_matches('"'))
    }
    fn start(&mut self, doc: &Document, ctx: &Context) -> Result<()> {
        let job = if let Some(id) = self.selected {
            let mut mesh = doc
                .views
                .meshes
                .iter()
                .find(|m| m.id == id)
                .ok_or("Выберите сетку STL")?
                .clone();
            mesh.name = doc.mesh_title(&mesh);
            Job::Convert {
                mesh,
                repair: self.repair,
                keep: self.keep,
            }
        } else {
            if !self.extensions.contains(&extension(self.path()).as_str()) {
                return Err(
                    format!("Выберите файл с расширением {}", self.extensions.join(", ")).into(),
                );
            }
            Job::File {
                path: self.path().to_owned(),
                unit: UNITS[self.unit].1,
                convert: self.convert,
                repair: self.repair,
            }
        };
        let (tx, rx) = mpsc::channel();
        let progress = Arc::new(progress::Progress::default());
        let task = progress.clone();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("cad-exchange".into())
            .stack_size(32 * 1024 * 1024)
            .spawn(move || {
                let result = progress::watch(task, || job.prepare().map_err(|e| e.to_string()));
                let _ = tx.send(result);
                ctx.request_repaint();
            })?;
        self.picker.error.clear();
        self.pending = Some((doc.revision, rx, progress));
        Ok(())
    }
    fn content(&mut self, ui: &mut Ui, doc: &Document) {
        if self.convert && !doc.views.meshes.is_empty() {
            ui.label("Исходная сетка");
            let title = |m: &Stl| {
                format!(
                    "{} · {} треуг.",
                    doc.mesh_title(m),
                    m.display().map(|mesh| mesh.triangles.len()).sum::<usize>()
                )
            };
            let label = doc
                .views
                .meshes
                .iter()
                .find(|m| Some(m.id) == self.selected)
                .map(title)
                .unwrap_or_else(|| "Из файла…".into());
            ComboBox::from_id_salt("mesh-source")
                .width(ui.available_width())
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for m in &doc.views.meshes {
                        ui.selectable_value(&mut self.selected, Some(m.id), title(m));
                    }
                    ui.selectable_value(&mut self.selected, None, "Из файла…");
                });
        }
        if self.selected.is_none() {
            ui.label(format!(
                "Файл {}",
                self.extensions.join(" / ").to_uppercase()
            ));
            self.picker.choose(ui);
            if self.extensions == ["stl"] || extension(self.path()) == "stl" {
                ui.horizontal(|ui| {
                    ui.label("Единицы STL");
                    ComboBox::from_id_salt("units")
                        .selected_text(UNITS[self.unit].0)
                        .show_ui(ui, |ui| {
                            for (i, (name, _)) in UNITS.iter().enumerate() {
                                ui.selectable_value(&mut self.unit, i, *name);
                            }
                        });
                });
            }
        }
        ui.add_space(6.);
        if self.convert {
            ui.checkbox(&mut self.repair, "Исправить сетку перед преобразованием")
                .on_hover_text("Попытаться устранить дефекты. Форма может измениться.");
            if self.selected.is_some() {
                ui.checkbox(&mut self.keep, "Сохранить исходную сетку и скрыть её");
            }
            ui.small("Для создания твёрдого тела нужна замкнутая сетка без самопересечений.");
        } else if self.extensions == ["stl"] || extension(self.path()) == "stl" {
            ui.small("Сетка появится в дереве модели. Чтобы получить тело, выберите «STL в твёрдое тело».");
        } else {
            ui.small("В текущую модель будут добавлены тела STEP или сетка STL.");
        }
    }
}

impl Editor {
    pub(in crate::editor) fn start_exchange(
        &mut self,
        key: &str,
        path: Option<PathBuf>,
        selected: Option<u64>,
    ) {
        if self.draft.is_some() {
            self.message = "Перед импортом завершите эскиз".into();
            return;
        }
        if self.exchange.is_some() {
            return;
        }
        let extensions: &'static [&'static str] = match key {
            "step" => &["step", "stp"],
            "stl" | "meshbody" => &["stl"],
            _ => &["step", "stp", "stl"],
        };
        let convert = key == "meshbody";
        let selected = if convert {
            selected
                .or_else(|| self.selected_stl())
                .or_else(|| self.doc.views.meshes.last().map(|m| m.id))
        } else {
            None
        };
        let path = path
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| self.start_directory());
        self.exchange = Some(Dialog {
            picker: folder::Form::exchange_picker(path, extensions),
            extensions,
            selected,
            convert,
            unit: 0,
            repair: false,
            keep: false,
            pending: None,
        });
    }
    pub(in crate::editor) fn exchange_ui(&mut self, ctx: &Context) {
        if self.exchange.is_none()
            && self.project_form.is_none()
            && matches!(self.mode(), WorkspaceMode::Model | WorkspaceMode::Home)
            && let Some(path) = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.as_ref())
                    .find(|p| supported(p))
                    .cloned()
            })
        {
            self.start_exchange("exchange", Some(path), None);
        }
        let Some(mut f) = self.exchange.take() else {
            return;
        };
        if let Some((revision, rx, _)) = &f.pending {
            let reply = match rx.try_recv() {
                Ok(_) if self.doc.revision != *revision => Some(Err(
                    "За время импорта документ изменился. Повторите операцию.".into(),
                )),
                Ok(value) => Some(value),
                Err(TryRecvError::Disconnected) => Some(Err(
                    "Не удалось обработать файл. Проверьте геометрию модели.".into(),
                )),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(reply) = reply {
                f.pending = None;
                match reply.and_then(|out| self.accept_exchange(out).map_err(|e| e.to_string())) {
                    Ok(()) => {
                        ctx.request_repaint();
                        return;
                    }
                    Err(err) => f.picker.error = err,
                }
            }
        }
        let mut close = false;
        let modal = Modal::new(Id::new("cad-exchange")).show(ctx, |ui| {
            ui.set_width(460.0_f32.min((ctx.screen_rect().width() - 50.).max(260.)));
            title(
                ui,
                if f.convert {
                    "STL в твёрдое тело"
                } else if f.extensions == ["stl"] {
                    "Импорт STL"
                } else if f.extensions == ["step", "stp"] {
                    "Импорт STEP"
                } else {
                    "Импорт STEP / STL"
                },
            );
            ui.separator();
            if let Some((_, _, task)) = &f.pending {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if f.convert {
                        "Построение тела…"
                    } else {
                        "Чтение модели…"
                    });
                });
                if let Some((_, current, total)) = task.item().filter(|(_, _, n)| *n > 1) {
                    ui.label(format!("Обработка тел · {current} из {total}"));
                } else if let Some((_, done, total)) = task.work().filter(|(_, _, n)| *n > 0) {
                    ui.add(ProgressBar::new(done as f32 / total as f32).show_percentage());
                }
                if ui.button("Отмена").clicked() {
                    close = true;
                }
            } else {
                f.content(ui, &self.doc);
                if !f.picker.error.is_empty() {
                    ui.colored_label(
                        ui.colors().error,
                        f.picker.error.chars().take(360).collect::<String>(),
                    );
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let label = if f.convert {
                        "Преобразовать"
                    } else {
                        "Импортировать"
                    };
                    if ui.add(primary(label)).clicked()
                        && let Err(err) = f.start(&self.doc, ctx)
                    {
                        f.picker.error = err.to_string();
                    }
                    if ui.button("Отмена").clicked() {
                        close = true;
                    }
                });
            }
        });
        if !close && !modal.should_close() {
            self.exchange = Some(f);
        } else if let Some((_, _, task)) = f.pending {
            task.cancel();
        }
    }
}
