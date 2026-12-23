use super::*;
use crate::editor::model_tree::Scope;
use mechanism::{AxisId, Mechanism, Study, interpolate};
mod components;
#[cfg(test)]
mod tests;
mod timeline;

pub(super) struct Tools {
    key: &'static str,
    selection: Vec<usize>,
    observed: Vec<usize>,
    children: bool,
    name: String,
    from_bodies: bool,
    activate: bool,
    parent: Option<u64>,
    picker: folder::Form,
    linked: bool,
    fixed: bool,
    distance: V,
    angles: V,
    config: Mechanism,
    axes: [Option<AxisId>; 2],
    values: [f64; 2],
    reverse: bool,
    tracks: Vec<(AxisId, Vec<(u32, f64)>)>,
    step: f64,
    playing: Option<f64>,
    repeat: bool,
    study: Option<usize>,
    preview: bool,
    error: String,
}
impl Tools {
    fn new(key: &'static str, e: &Editor) -> Self {
        let d = &e.doc;
        let selection = e.selected_bodies();
        let mut ids = d.channels();
        ids.sort_by_key(|(i, _, _)| selection.iter().position(|v| v == i).unwrap_or(usize::MAX));
        let axes = [ids.first().copied(), ids.get(1).copied()];
        let mut t = Self {
            key,
            children: true,
            name: if key == "study" {
                format!("Движение {}", d.views.mechanism.studies.len() + 1)
            } else {
                format!("Компонент {}", d.views.tree.containers.len() + 1)
            },
            from_bodies: false,
            activate: true,
            parent: d.views.tree.active,
            observed: selection.clone(),
            selection,
            picker: folder::Form::exchange_picker(
                String::new(),
                &["sldrcad", "step", "stp", "stl", "obj", "3mf"],
            ),
            linked: false,
            fixed: d.parts.is_empty(),
            distance: [0.; 3],
            angles: [0.; 3],
            config: d.views.mechanism.clone(),
            axes,
            values: [1.; 2],
            reverse: false,
            tracks: vec![],
            step: 0.,
            playing: None,
            repeat: false,
            study: None,
            preview: false,
            error: String::new(),
        };
        if key == "contacts" {
            t.config.enabled = true;
            t.config.all = false;
        }
        for j in 0..2 {
            if let Some(id) = axes[j] {
                t.defaults(d, j, id);
            }
        }
        if key == "study"
            && let Some(id) = axes[0]
        {
            t.add_track(d, id);
        }
        t
    }
    fn title(&self) -> &'static str {
        match self.key {
            "insert" => "Вставить компонент",
            "new" => "Новый компонент",
            "contacts" => "Группы контактов",
            "rigid" => "Жёсткая группа",
            "link" => "Связь движений",
            _ => "Исследование движения",
        }
    }
    fn members(&self, d: &Document) -> Vec<usize> {
        let mut rows = vec![];
        for &i in &self.selection {
            let group = if self.children {
                d.component_set(i)
            } else {
                vec![i]
            };
            for j in group {
                if j < d.parts.len() && !rows.contains(&j) {
                    rows.push(j);
                }
            }
        }
        rows
    }
    fn choose_members(&mut self, ui: &mut Ui, d: &Document) {
        ui.horizontal(|ui| {
            ui.strong(format!("Выбрано · {}", self.selection.len()));
            if ui.small_button("Очистить").clicked() {
                self.selection.clear();
            }
        });
        ui.small("Отметьте детали в списке или выберите их с Ctrl в сцене.");
        ScrollArea::vertical()
            .id_salt("member-rows")
            .max_height(200.)
            .show(ui, |ui| {
                for (i, _) in d.finished_parts() {
                    let mut selected = self.selection.contains(&i);
                    if ui.checkbox(&mut selected, d.name(i)).changed() {
                        if selected {
                            self.selection.push(i)
                        } else {
                            self.selection.retain(|&j| j != i)
                        }
                    }
                }
            });
        if self.key != "new" {
            ui.checkbox(&mut self.children, "Включить дочерние компоненты");
        }
    }
    fn groups(&mut self, ui: &mut Ui, d: &Document) {
        if self.key == "rigid" {
            ui.small("Детали сохранят положение относительно первой выбранной детали или закреплённой опоры.");
            self.choose_members(ui, d);
            return;
        }
        ui.checkbox(&mut self.config.enabled, "Учитывать контакты в группах");
        ui.small("Движение остановится, если детали одной группы начнут пересекаться.");
        self.choose_members(ui, d);
        if ui.button("Добавить группу").clicked() {
            match self.add_set(d) {
                Ok(()) => self.error.clear(),
                Err(e) => self.error = e.to_string(),
            }
        }
        ui.separator();
        let mut remove = None;
        for (i, set) in self.config.sets.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("×").clicked() {
                    remove = Some(i);
                }
                ui.strong(format!("Группа {}", i + 1));
                ui.label(
                    set.iter()
                        .filter_map(|&id| d.row_id(id).map(|j| d.name(j)))
                        .collect::<Vec<_>>()
                        .join(", "),
                );
            });
        }
        if let Some(i) = remove {
            self.config.sets.remove(i);
        }
    }
    fn add_set(&mut self, d: &Document) -> Result<()> {
        let mut set = self
            .members(d)
            .into_iter()
            .map(|j| d.parts[j].spec.model_id)
            .collect::<Vec<_>>();
        if set.len() < 2 {
            return Err("Выберите не менее двух деталей".into());
        }
        set.sort_unstable();
        if !self.config.sets.contains(&set) {
            self.config.sets.push(set);
        }
        self.selection.clear();
        Ok(())
    }
    fn result(&mut self, d: &Document) -> Result<Document> {
        let mut out = d.clone();
        out.views.mechanism = self.config.clone();
        match self.key {
            "new" => self.create(&mut out)?,
            "insert" => self.insert(&mut out)?,
            "rigid" => self.rigid(&mut out)?,
            "contacts" => {
                if self.config.enabled && self.members(d).len() >= 2 {
                    self.add_set(d)?;
                }
                if self.config.enabled && self.config.sets.is_empty() {
                    return Err("Добавьте группу из двух или более компонентов".into());
                }
                out.views.mechanism = self.config.clone();
            }
            "link" => self.link(&mut out)?,
            "study" => self.save_study(&mut out)?,
            _ => return Err("Неизвестная команда сборки".into()),
        }
        Ok(out)
    }
}
impl Editor {
    pub(in crate::editor) fn close_relationship_tools(&mut self) {
        if self.assembly.tools.is_some() || self.assembly.relationship.is_some() {
            self.assembly.clear();
            self.texture = None;
        }
    }
    pub(in crate::editor) fn start_assembly_tool(&mut self, key: &'static str) {
        self.assembly.clear();
        self.assembly.open = false;
        if key == "contact_all" {
            let mut d = self.doc.clone();
            let all = !d.views.mechanism.all;
            d.views.mechanism.all = all;
            d.views.mechanism.enabled = false;
            self.change(d);
            self.message = if all {
                "Включены контакты всех компонентов"
            } else {
                "Проверка контактов выключена"
            }
            .into();
            return;
        }
        self.assembly.tools = Some(Tools::new(key, self));
    }
    pub(super) fn assembly_tools_panel(&mut self, ctx: &Context) {
        let Some(mut t) = self.assembly.tools.take() else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let mut open = true;
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut apply = false;
        let mut save_only = false;
        let current = self.selected_bodies();
        if current != t.observed {
            t.observed = current.clone();
            t.selection = current;
        }
        motion::tool_panel(ctx, t.title(), &mut open, |ui| {
            let d = &self.doc;
            match t.key {
                "new" | "insert" => t.components(ui, d),
                "rigid" | "contacts" => t.groups(ui, d),
                _ => save_only = t.timeline(ui, d, now),
            }
            if !t.error.is_empty() {
                ui.colored_label(Color32::DARK_RED, &t.error);
            }
            let name = match t.key {
                "new" => "Создать",
                "insert" => "Вставить",
                "study" => "Сохранить",
                "link" => "Связать",
                _ => "Применить",
            };
            let (ok, close) = motion::buttons(ui, name, true);
            cancel |= close;
            apply = ok;
        });
        if cancel || !open {
            self.texture = None;
            return;
        }
        if apply || save_only {
            if t.key == "insert" {
                let path = std::path::PathBuf::from(t.picker.path.trim().trim_matches('"'));
                if exchange::supported(&path) {
                    self.start_exchange("exchange", Some(path), None);
                    return;
                }
                if path
                    .extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("obj") || v.eq_ignore_ascii_case("3mf"))
                {
                    self.set_mesh_import_path(t.picker.path.clone());
                    return;
                }
            }
            let result = if save_only {
                let mut out = self.doc.clone();
                out.views.mechanism = t.config.clone();
                Ok(out)
            } else {
                t.result(&self.doc)
            };
            match result {
                Ok(d) => {
                    let revision = self.doc.revision;
                    self.change(d);
                    if self.doc.revision != revision {
                        self.message = format!("{} · готово", t.title());
                        return;
                    }
                    t.error = self.message.clone();
                }
                Err(e) => t.error = e.to_string(),
            }
        } else if t.preview {
            match t.sample(&self.doc, now) {
                Ok(d) => {
                    t.error.clear();
                    self.show_motion_preview(ctx, d);
                }
                Err(e) => {
                    t.error = e.to_string();
                    t.playing = None;
                    t.preview = false;
                }
            }
        }
        self.assembly.tools = Some(t);
    }
}
