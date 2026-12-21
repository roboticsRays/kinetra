use super::*;
// Only edit argument objects in memory. All command allowlists and document checks run on opening.
#[derive(Default)]
pub(in crate::editor) struct Repair {
    pub(in crate::editor) open: bool,
    path: String,
    data: Option<V>,
    step: Option<String>,
    text: String,
    message: String,
}
impl Repair {
    fn read(path: &str) -> Result<V> {
        let file = std::fs::File::open(path.trim())?;
        if file.metadata()?.len() > 32_000_000 {
            return Err("Проект превышает 32 МБ".into());
        }
        let data: V = serde_json::from_reader(std::io::BufReader::new(file))?;
        if !data["format"]
            .as_str()
            .is_some_and(|s| s.starts_with("solidarcad.sketch/"))
        {
            return Err("Проверьте формат проекта".into());
        }
        Ok(data)
    }
    fn check(&self) -> Result<Document> {
        let mut data = self.data.clone().ok_or("Прочитайте проект")?;
        if let Some(key) = &self.step {
            let args: V = serde_json::from_str(&self.text)?;
            if !args.is_object() || unsafe_input(&args) {
                return Err("Проверьте аргументы команды".into());
            }
            *data.pointer_mut(key).ok_or("Шаг не найден")? = args;
        }
        File::restore(serde_json::from_value(data)?)
    }
    fn choose_steps(&mut self, ui: &mut Ui) {
        let Some(data) = &self.data else { return };
        for (root, name) in [("profiles", "Тело"), ("sketches", "Эскиз")] {
            for (i, p) in data[root].as_array().into_iter().flatten().enumerate() {
                let base = format!("/{root}/{i}");
                let feature_keys = p["features"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(j, _)| {
                        (
                            format!("{base}/features/{j}"),
                            format!(" · операция {}", j + 1),
                        )
                    });
                for (key, suffix) in
                    std::iter::once((base.clone(), String::new())).chain(feature_keys)
                {
                    let Some(ops) = data
                        .pointer(&format!("{key}/book/ops"))
                        .and_then(V::as_array)
                    else {
                        continue;
                    };
                    ui.collapsing(format!("{name} {}{suffix}", i + 1), |ui| {
                        for (j, op) in ops.iter().enumerate() {
                            let path = format!("{key}/book/ops/{j}/1");
                            let title = format!("{} · {}", j + 1, op[0].as_str().unwrap_or("?"));
                            if ui
                                .selectable_label(self.step.as_ref() == Some(&path), title)
                                .clicked()
                            {
                                self.step = Some(path);
                                self.text =
                                    serde_json::to_string_pretty(&op[1]).unwrap_or_default();
                            }
                        }
                    });
                }
            }
        }
    }
}
impl Editor {
    pub(in crate::editor) fn repair_window(&mut self, ctx: &Context) {
        if !self.repair.open || self.draft.is_some() {
            return;
        }
        let mut panel = std::mem::take(&mut self.repair);
        let mut visible = true;
        let mut result = None;
        Window::new("Исправление копии журнала")
            .open(&mut visible)
            .default_width(510.)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.label("Путь к проекту .sldrcad");
                ui.text_edit_singleline(&mut panel.path);
                if ui.button("Прочитать и проверить").clicked() {
                    panel.step = None;
                    panel.data = None;
                    panel.text.clear();
                    match Repair::read(&panel.path) {
                        Ok(data) => {
                            panel.data = Some(data);
                            panel.message = panel
                                .check()
                                .map_or_else(|e| e.to_string(), |_| "Проверка пройдена".into())
                        }
                        Err(e) => panel.message = e.to_string(),
                    }
                }
                ui.label(&panel.message);
                panel.choose_steps(ui);
                if panel.step.is_some() {
                    ui.label("Аргументы команды в JSON");
                    ui.add(
                        TextEdit::multiline(&mut panel.text)
                            .code_editor()
                            .desired_rows(6),
                    );
                    if ui
                        .button("Проверить и открыть исправленную копию")
                        .clicked()
                    {
                        match panel.check() {
                            Ok(doc) => result = Some(doc),
                            Err(e) => panel.message = e.to_string(),
                        }
                    }
                }
            });
        if let Some(doc) = result {
            if let Err(e) = self.restored_tab(doc, "Исправлено.sldrcad") {
                self.message = e.to_string();
                return;
            }
            self.shell.mode = WorkspaceMode::Model;
            self.message =
                "Открыта исправленная копия. Исходный проект сохранён без изменений".into();
        } else if visible {
            self.repair = panel;
        }
    }
}

#[cfg(test)]
#[test]
fn broken_middle_command_can_be_repaired_in_memory() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketcher.sldrcad"
    );
    let mut data = Repair::read(path).unwrap();
    let key = "/profiles/0/book/ops/2/1";
    let args = data.pointer(key).unwrap().to_string();
    *data.pointer_mut(key).unwrap() = json!({"radius":-1});
    let mut panel = Repair {
        data: Some(data),
        ..Default::default()
    };
    assert!(panel.check().is_err());
    panel.step = Some(key.to_owned());
    panel.text = args;
    assert!(panel.check().is_ok());
    assert_eq!(panel.data.unwrap().pointer(key).unwrap()["radius"], -1);
}
