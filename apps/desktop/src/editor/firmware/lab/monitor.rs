//! Each sketch keeps its own draft and line-ending choice. Incoming bytes
//! belong to the simulation and are discarded on reset.
use super::*;

const ENDINGS: [(&str, &str); 4] = [
    ("Без окончания", ""),
    ("Новая строка (LF)", "\n"),
    ("Возврат каретки (CR)", "\r"),
    ("Оба (CRLF)", "\r\n"),
];

pub(super) struct Monitor {
    draft: String,
    ending: usize,
    sent: Option<String>,
    error: Option<String>,
}
impl Default for Monitor {
    fn default() -> Self {
        Self {
            draft: String::new(),
            ending: 1,
            sent: None,
            error: None,
        }
    }
}
impl Monitor {
    pub fn reset(&mut self) {
        self.sent = None;
        self.error = None;
    }
    fn send(&mut self, sim: &mut Simulation) {
        let suffix = ENDINGS[self.ending].1;
        if self.draft.is_empty() && suffix.is_empty() {
            return;
        }
        let text = format!("{}{suffix}", self.draft);
        match sim.serial_send(&text) {
            Ok(()) => {
                let command = std::mem::take(&mut self.draft);
                self.sent = Some(if command.is_empty() {
                    ENDINGS[self.ending].0.to_string()
                } else {
                    command
                });
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }
}

impl Lab {
    pub(in crate::editor::firmware) fn serial_feedback(&self, ui: &mut Ui) {
        if let Some(sim) = &self.sim
            && let Some(sent) = &self.monitor.sent
        {
            ui.separator();
            if sim.serial_pending() != 0 {
                ui.colored_label(ui.colors().muted, format!("В очереди {} Б", sim.serial_pending()));
            } else {
                ui.colored_label(ui.colors().good, "Отправлено");
            }
            ui.add(Label::new(RichText::new(sent).monospace().color(ui.colors().accent)).truncate());
        }
    }
    pub(in crate::editor::firmware) fn serial_monitor(&mut self, ui: &mut Ui) {
        let monitor = &mut self.monitor;
        let active = self.scene.has_board && self.sim.is_some();
        let width = ui.available_width();
        let compact = width < 570.;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 29.;
            let gap = ui.spacing().item_spacing.x;
            let reserved = if compact { 0. } else { 410. + gap * 3. };
            let input = ui.add_sized(
                vec2((width - reserved).max(64.), 29.),
                TextEdit::singleline(&mut monitor.draft)
                    .id_salt("serial-command")
                    .hint_text("Введите команду")
                    .font(TextStyle::Monospace)
                    .vertical_align(Align::Center),
            );
            let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if input.changed() {
                monitor.error = None;
            }
            ComboBox::from_id_salt("serial-ending")
                .selected_text(ENDINGS[monitor.ending].0)
                .width(181.)
                .show_ui(ui, |ui| {
                    for (i, (label, _)) in ENDINGS.iter().enumerate() {
                        ui.selectable_value(&mut monitor.ending, i, *label);
                    }
                })
                .response
                .on_hover_text("Окончание строки, которое получит скетч");
            let can_send = active && (!monitor.draft.is_empty() || monitor.ending != 0);
            let send = ui
                .add_enabled(can_send, primary("Отправить").min_size(vec2(99., 29.)))
                .on_hover_text("Отправить скетчу • Enter");
            if can_send
                && (send.clicked() || enter)
                && let Some(sim) = &mut self.sim
            {
                monitor.send(sim);
                input.request_focus();
            }
            if ui
                .add_sized([128., 29.], Button::new("Очистить вывод"))
                .on_hover_text("Очистить журнал, сохранив очередь команд")
                .clicked()
            {
                if let Some(sim) = &mut self.sim {
                    sim.serial.clear();
                }
                monitor.reset();
            }
        });
        if let Some(e) = &monitor.error {
            ui.colored_label(ERROR, e);
        }
        Frame::new()
            .fill(ui.colors().wash)
            .inner_margin(7)
            .corner_radius(5.)
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("serial-output")
                    .max_height(72.)
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if !self.scene.has_board {
                            ui.colored_label(
                                ui.colors().muted,
                                "Добавьте Arduino Uno или Nano для обмена командами.",
                            );
                        } else if let Some(sim) = &self.sim {
                            if sim.serial.is_empty() {
                                ui.colored_label(ui.colors().muted, "Ожидание данных от скетча");
                            } else {
                                ui.add(
                                    Label::new(
                                        RichText::new(sim.serial.trim_end_matches('\n'))
                                            .monospace()
                                            .color(ui.colors().ink),
                                    )
                                    .wrap(),
                                );
                            }
                        } else {
                            ui.colored_label(
                                ui.colors().muted,
                                "Нажмите «Запустить», чтобы отправлять команды скетчу.",
                            );
                        }
                    });
            });
    }
}
