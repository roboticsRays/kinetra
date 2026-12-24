//! Shared offline reader for the illustrated help topics.
use super::*;

pub(super) struct Page {
    pub(super) tab: &'static str,
    pub(super) title: &'static str,
    pub(super) steps: &'static [&'static str],
    pub(super) note: &'static str,
    pub(super) image: &'static [u8],
}

#[derive(Clone, Copy, PartialEq)]
enum Topic {
    Assembly,
    Team,
    Parameters,
}

#[derive(Default)]
pub(in crate::editor) struct Guide {
    topic: Option<Topic>,
    page: usize,
    zoom: bool,
    raise: bool,
}

impl Guide {
    pub(in crate::editor) fn assembly(&mut self) {
        self.open(Topic::Assembly);
    }

    pub(in crate::editor) fn team(&mut self) {
        self.open(Topic::Team);
    }

    pub(in crate::editor) fn parameters(&mut self) {
        self.open(Topic::Parameters);
    }

    fn open(&mut self, topic: Topic) {
        if self.topic != Some(topic) {
            self.topic = Some(topic);
            self.page = 0;
            self.zoom = false;
        }
        self.raise = true;
    }

    pub(super) fn show(&mut self, ctx: &Context) {
        let (title, pages) = match self.topic {
            None => return,
            Some(Topic::Assembly) => ("Справка · Сборки и сопряжения", assembly_guide::PAGES),
            Some(Topic::Team) => ("Справка · Командная работа", team_guide::PAGES),
            Some(Topic::Parameters) => ("Справка · Параметры и формулы", parameter_guide::PAGES),
        };
        let mut open = true;
        let screen = ctx.screen_rect();
        let size = vec2(
            (screen.width() - 56.).clamp(260., 960.),
            (screen.height() - 86.).clamp(230., 720.),
        );
        let response = Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .default_size(size)
            .default_pos(screen.center() - size * 0.5 - vec2(12., 36.))
            .min_size(vec2(260., 210.))
            .resizable(true)
            .show(ctx, |ui| {
                let before = self.page;
                ui.horizontal_wrapped(|ui| {
                    for (n, item) in pages.iter().enumerate() {
                        if ui
                            .selectable_label(n == self.page, format!("{}  {}", n + 1, item.tab))
                            .clicked()
                        {
                            self.page = n;
                        }
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(self.page > 0, Button::new("Назад"))
                        .clicked()
                    {
                        self.page -= 1;
                    }
                    if ui
                        .add_enabled(self.page + 1 < pages.len(), Button::new("Далее"))
                        .clicked()
                    {
                        self.page += 1;
                    }
                    ui.label(format!("{} из {}", self.page + 1, pages.len()));
                    ui.separator();
                    if ui
                        .button(if self.zoom {
                            "К инструкции"
                        } else {
                            "Увеличить снимок"
                        })
                        .clicked()
                    {
                        self.zoom = !self.zoom;
                    }
                });
                if self.page != before {
                    self.zoom = false;
                }
                let page = &pages[self.page];
                let texture = asset(ctx, page.title, page.image);
                let natural = texture.size_vec2();
                let id = ("instructions", title, self.page, self.zoom);
                if self.zoom {
                    ui.small("Перетаскивайте снимок, чтобы рассмотреть детали.");
                    ScrollArea::both()
                        .id_salt(id)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let scale = (ui.available_width() / natural.x).clamp(1.25, 2.);
                            ui.image((texture.id(), natural * scale));
                        });
                    return;
                }
                let viewport_height = ui.available_height();
                ScrollArea::vertical()
                    .id_salt(id)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let top = ui.cursor().top();
                        ui.add_space(6.);
                        ui.heading(page.title);
                        ui.add_space(4.);
                        let instructions = |ui: &mut Ui| {
                            for (i, step) in page.steps.iter().enumerate() {
                                ui.horizontal_top(|ui| {
                                    ui.label(
                                        RichText::new(format!("{}.", i + 1))
                                            .strong()
                                            .color(ui.colors().accent),
                                    );
                                    ui.add(Label::new(*step).wrap());
                                });
                            }
                            ui.add_space(2.);
                            ui.separator();
                            ui.label(page.note);
                        };
                        let mut picture = |ui: &mut Ui| {
                            // Fit the whole example when space permits. On a
                            // small screen keep a readable size and allow scrolling.
                            let room = (viewport_height - (ui.cursor().top() - top) - 8.).max(330.);
                            let scale = (ui.available_width() / natural.x)
                                .min(room / natural.y)
                                .min(1.);
                            let image =
                                Image::new((texture.id(), natural * scale)).sense(Sense::click());
                            let response = ui.add(image);
                            ui.painter().rect_stroke(
                                response.rect,
                                2.,
                                Stroke::new(1., ui.colors().line),
                                StrokeKind::Inside,
                            );
                            if response.on_hover_text("Увеличить снимок").clicked() {
                                self.zoom = true;
                            }
                        };
                        if natural.x < natural.y && ui.available_width() >= 740. {
                            ui.columns(2, |cols| {
                                instructions(&mut cols[0]);
                                picture(&mut cols[1]);
                            });
                        } else {
                            instructions(ui);
                            ui.add_space(4.);
                            ui.vertical_centered(picture);
                        }
                    });
            });
        if self.raise
            && let Some(window) = response
        {
            ctx.move_to_top(window.response.layer_id);
            self.raise = false;
        }
        if !open {
            self.topic = None;
        }
    }
}
