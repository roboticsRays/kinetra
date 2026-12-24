use super::*;

pub(super) struct Setup {
    rows: BTreeSet<u64>,
    files: BTreeSet<String>,
}
fn check<T: Ord + Clone>(ui: &mut Ui, set: &mut BTreeSet<T>, key: &T, label: &str) {
    let mut selected = set.contains(key);
    if ui.checkbox(&mut selected, label).changed() {
        if selected {
            set.insert(key.clone());
        } else {
            set.remove(key);
        }
    }
}
impl Editor {
    pub(in crate::editor) fn shared_setup_open(&self) -> bool {
        self.folder
            .as_ref()
            .is_some_and(|p| p.shared.setup.is_some())
    }
    pub(in crate::editor) fn shared_member(&self) -> bool {
        self.folder
            .as_ref()
            .is_some_and(|p| p.shared.contains(filename(&self.path)))
    }
    pub(in crate::editor) fn shared_id(&self, id: u64) -> bool {
        self.folder
            .as_ref()
            .and_then(|p| p.shared.links().members.get(filename(&self.path)))
            .is_some_and(|map| map.values().any(|local| *local == id))
    }
    pub(in crate::editor) fn shared_controls(&mut self, ui: &mut Ui, rows: &[Variable]) -> bool {
        let Some(p) = self.folder.as_mut() else {
            return false;
        };
        let active = filename(&self.path).to_owned();
        let same = rows == self.doc.variables;
        let mut reload = false;
        let mut save = false;
        let mut apply = false;
        let mut cancel = false;
        let mut configure = false;
        let state = &mut p.shared;
        let linked = state.contains(&active);
        ui.horizontal_wrapped(|ui|{
            if linked {
                ui.strong(BOOK).on_hover_text(p.root.join(BOOK).display().to_string());
                ui.label(format!("Файлов · {}",state.links().members.len()));
            }
            configure=ui.add_enabled(same,Button::new("Общие параметры проекта…")).on_disabled_hover_text("Сначала примените изменения таблицы").clicked();
            if !state.links().empty(){
                reload=ui.add_enabled(same && (state.excel.is_some() || state.snapshot_only),Button::new(if linked {"Обновить из Excel"}else{"Обновить проект из Excel"}))
                    .on_hover_text("Применить сохранённую книгу ко всем связанным файлам. Черновик общих параметров будет заменён.").clicked();
                if state.dirty {
                    save=ui.add_enabled(same,Button::new("Сохранить проект")).clicked();
                }
            }
        });
        if linked {
            ui.small("Общие значения выделены синим. Изменения действуют на все связанные файлы. Локальные параметры хранятся в модели.");
        }
        if !state.warning.is_empty() {
            ui.colored_label(ui.colors().error, &state.warning);
        }
        if configure {
            if state.setup.is_some() {
                state.setup = None;
            } else {
                let mut files = state
                    .links()
                    .members
                    .keys()
                    .cloned()
                    .collect::<BTreeSet<_>>();
                files.insert(active.clone());
                let ids = if state.links().empty() {
                    rows.iter().map(|r| r.id).collect()
                } else {
                    BTreeSet::new()
                };
                state.setup = Some(Setup { rows: ids, files });
            }
        }
        if let Some(setup) = state.setup.as_mut() {
            ui.separator();
            ui.strong("Одна книга для нескольких деталей");
            ui.small("Общие значения заменят одноимённые параметры выбранных файлов. Остальные параметры останутся локальными. Сборка с экземплярами этих деталей подключится автоматически.");
            ui.columns(2, |cols| {
                cols[0].strong("Общие параметры");
                ScrollArea::vertical()
                    .id_salt("shared_rows")
                    .max_height(136.)
                    .show(&mut cols[0], |ui| {
                        for v in &state.index.parameters.rows {
                            ui.label(format!("{} = {} · общий", v.name, v.expression));
                        }
                        for v in rows.iter().filter(|v| {
                            !state.index.parameters.rows.iter().any(|r| r.name == v.name)
                        }) {
                            check(
                                ui,
                                &mut setup.rows,
                                &v.id,
                                &format!("{} = {}", v.name, v.expression),
                            );
                        }
                    });
                cols[1].strong("Файлы проекта");
                ScrollArea::vertical()
                    .id_salt("shared_members")
                    .max_height(136.)
                    .show(&mut cols[1], |ui| {
                        for n in &p.names {
                            if n == &active {
                                ui.label(format!("{n} · текущий"));
                            } else {
                                check(ui, &mut setup.files, n, n);
                            }
                        }
                    });
            });
            ui.horizontal_wrapped(|ui| {
                apply = ui
                    .add_enabled(same, Button::new("Связать и перестроить"))
                    .clicked();
                cancel = ui.button("Отмена").clicked();
                ui.small("Книга создаётся при сохранении проекта.");
            });
        }
        if cancel {
            state.close_setup();
        }
        if apply {
            let setup = state.setup.as_ref().unwrap();
            let selected = setup.rows.clone();
            let names = setup.files.clone();
            if let Err(e) = self.configure_shared(&selected, names) {
                self.message = e.to_string();
            }
        } else if save {
            self.save_all_ui();
        }
        reload
    }
}
