//! Keyboard access to the regular sketch tools and the existing command form.
use super::*;
use eframe::egui::{self, Modifiers};

#[derive(Default)]
pub(super) struct Search {
    pub(super) active: bool,
    focus: bool,
    text: String,
}
impl Search {
    pub(super) fn open(&mut self) {
        self.active = true;
        self.focus = true;
        self.text.clear();
    }
}

fn candidates(text: &str) -> Vec<(&'static str, &'static str)> {
    let q = text.trim().to_lowercase();
    let q = q.strip_prefix("sketch.").unwrap_or(&q);
    let mut choices = GROUPS
        .iter()
        .flat_map(|(group, items)| items.iter().map(move |(k, name)| (*k, *name, *group)))
        .filter_map(|(key, name, group)| {
            let lower = name.to_lowercase();
            let rank = if lower == q || key == q {
                0
            } else if lower.starts_with(q) || key.starts_with(q) {
                1
            } else if lower.contains(q) || key.contains(q) || group.to_lowercase().contains(q) {
                2
            } else {
                return None;
            };
            Some((rank, key, group))
        })
        .collect::<Vec<_>>();
    choices.sort_by_key(|r| r.0);
    choices
        .into_iter()
        .map(|(_, key, group)| (key, group))
        .collect()
}

impl Studio2 {
    pub(super) fn command_search(&mut self, ctx: &Context, b: &mut Book) {
        if !self.search.active {
            return;
        }
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut choose = None;
        let mut named = None;
        egui::Window::new("Поиск команд эскиза")
            .id(egui::Id::new("sketch_search"))
            .anchor(Align2::CENTER_TOP,vec2(0.,100.))
            .collapsible(false).resizable(false)
            .default_width(430.)
            .show(ctx,|ui|{
                let query=&mut self.search.text;
                let entry=ui.add(TextEdit::singleline(query)
                    .desired_width(418.)
                    .hint_text("Название или идентификатор команды"));
                if std::mem::take(&mut self.search.focus) {entry.request_focus();}
                let enter=entry.lost_focus() && ui.input(|i|i.key_pressed(Key::Enter));
                if let Some((name,_))=query.split_once('{') {
                    let k=name.trim().strip_prefix("sketch.").unwrap_or(name.trim());
                    let args=query[name.len()..].trim();
                    let valid=allowed(k) && !legacy_modify(k) && serde_json::from_str::<V>(args)
                        .is_ok_and(|v|v.is_object() && !unsafe_input(&v));
                    if valid {
                        ui.label(format!("{}  ·  {}",label(k),k));
                        if ui.button("Применить (Enter)").clicked() || enter {
                            named=Some((k.to_owned(),args.to_owned()));
                        }
                    } else {
                        ui.colored_label(ui.colors().error,"Укажите одну команду эскиза и её параметры в формате JSON.");
                        if enter {entry.request_focus();}
                    }
                } else {
                    let choices=candidates(query);
                    if choices.is_empty() {
                        ui.label("Команда не найдена");
                        if enter {entry.request_focus();}
                    }
                    ScrollArea::vertical().max_height(240.).show(ui,|ui|{
                        for (i,(k,group)) in choices.iter().enumerate() {
                            if ui.selectable_label(i==0,format!("{}  ·  {}",label(k),group))
                                .on_hover_text(*k).clicked() || (i==0 && enter) {
                                choose=Some(*k);
                            }
                        }
                    });
                    ui.small("Enter — выбрать инструмент. Для точного ввода укажите имя команды и объект JSON, например point {\"point\":[5,8]}.");
                }
                close|=ui.button("Отмена").clicked();
            });
        if let Some((key, args)) = named {
            if !self.xy.is_empty() && !(self.continuation && self.xy.len() == 1) {
                self.report = "Завершите построение или отмените ввод точек".into();
            } else {
                self.choose("@more");
                self.command = key;
                self.raw = args;
                self.apply(b);
            }
            close = true;
        } else if let Some(k) = choose {
            self.request_tool(k);
            close = true;
        }
        if close {
            self.search.active = false;
            ctx.memory_mut(|m| m.stop_text_input());
        }
    }

    pub(super) fn command_arguments(&mut self, ui: &mut Ui, book: &mut Book) {
        let id = ui.make_persistent_id("command_arguments");
        // consume_key(NONE, Enter) also consumes Shift+Enter in egui.
        // Inspect the modifiers of each event, even after Shift was released.
        let mut submit = false;
        if ui.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    if let Event::Key {
                        key: Key::Enter,
                        pressed: true,
                        modifiers,
                        repeat,
                        ..
                    } = e
                        && modifiers.is_none()
                    {
                        submit |= !repeat;
                        return false;
                    }
                    true
                });
            });
        }
        ScrollArea::vertical()
            .id_salt("command_source")
            .max_height(116.)
            .show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut self.raw)
                        .id(id)
                        .code_editor()
                        .desired_rows(4)
                        .desired_width(ui.available_width())
                        .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
                );
            });
        if ui
            .button("Применить (Enter)")
            .on_hover_text("Shift+Enter — новая строка")
            .clicked()
            || submit
        {
            ui.memory_mut(|m| m.surrender_focus(id));
            self.apply(book);
        }
        if !self.report.is_empty() && !self.feedback.duplicate {
            ScrollArea::vertical()
                .id_salt("command_result")
                .max_height(125.)
                .show(ui, |ui| {
                    ui.label(diagnostics::message(&self.report));
                });
        }
    }
}

#[test]
fn find_tools_by_name_and_engine_id() {
    assert_eq!(candidates("Скругление")[0].0, "fillet");
    assert_eq!(candidates("sketch.line")[0].0, "line");
    assert_eq!(candidates("rectangle.rounded")[0].0, "rectangle.rounded");
    assert!(candidates("solid.box").is_empty());
}
