//! Shared controls for absolute or relative joint motion. Up to three
//! coordinates are used. Only the active coordinates are persisted.
use super::*;

pub(super) const AXIS_COLORS: [Color32; 3] = [
    Color32::from_rgb(220, 56, 78),
    Color32::from_rgb(0, 142, 99),
    Color32::from_rgb(0, 100, 244),
];

pub(super) const BLUE: Color32 = Color32::from_rgb(0, 100, 244);
const MUTED_TEXT: Color32 = Color32::from_rgb(77, 102, 139);
const WARNING: Color32 = Color32::from_rgb(159, 83, 0);
const ERROR: Color32 = Color32::from_rgb(184, 45, 54);
pub(super) const WIDTH: f32 = 360.;

pub(super) fn panel(ctx: &Context, title: &str) -> Window<'static> {
    let screen = ctx.screen_rect();
    Window::new(title.to_owned())
        .default_pos(pos2(
            (screen.right() - WIDTH - 45.).max(6.),
            (screen.height() - 840.).clamp(8., 188.),
        ))
        .default_size(vec2(WIDTH, (screen.height() - 96.).clamp(145., 812.)))
        .resizable(false)
        .collapsible(false)
        .vscroll(screen.height() < 930.)
}

pub(super) fn tool_panel(
    ctx: &Context,
    title: &str,
    open: &mut bool,
    content: impl FnOnce(&mut Ui),
) {
    let screen = ctx.screen_rect();
    let top = (screen.height() * 0.20).clamp(72., 194.);
    let height = (screen.height() - top - 96.).max(165.);
    Window::new(title.to_owned())
        .default_size(vec2(WIDTH, height))
        .default_pos(pos2((screen.right() - WIDTH - 45.).max(6.), top))
        .collapsible(false)
        .resizable(false)
        .open(open)
        .show(ctx, |ui| {
            ScrollArea::vertical()
                .max_height(height)
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    setup(ui);
                    content(ui)
                });
        });
}
pub(super) fn setup(ui: &mut Ui) {
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing = vec2(6., 6.);
    ui.spacing_mut().button_padding = vec2(8., 5.);
}

pub(super) fn buttons(ui: &mut Ui, title: &str, valid: bool) -> (bool, bool) {
    ui.separator();
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
        let ok = ui
            .add_enabled(
                valid,
                Button::new(RichText::new(title).color(Color32::WHITE))
                    .fill(BLUE)
                    .min_size(vec2(width, 33.)),
            )
            .clicked();
        let cancel = ui.add_sized([width, 33.], Button::new("Отмена")).clicked();
        (ok, cancel)
    })
    .inner
}

fn text(v: f64) -> String {
    if v == 0. {
        return "0".into();
    }
    v.to_string().replace('.', ",")
}
fn short(v: f64) -> String {
    text((v * 10000.).round() / 10000.)
}

pub(super) fn direction(n: V) -> String {
    for (j, a) in n.into_iter().enumerate() {
        if a.abs() > 0.999999 {
            return format!("{}{}", if a < 0. { "−" } else { "" }, ["X", "Y", "Z"][j]);
        }
    }
    "Своя".into()
}

fn axis_icon(ui: &mut Ui, angular: bool, color: Option<Color32>) {
    let (r, _) = ui.allocate_exact_size(vec2(19., 20.), Sense::hover());
    let p = ui.painter();
    let c = r.center();
    if angular {
        let arc = (0..=24)
            .map(|i| {
                let a = -2.3 + i as f32 * 0.215;
                c + vec2(a.cos(), a.sin()) * 6.6
            })
            .collect::<Vec<_>>();
        let stroke = Stroke::new(1.7, color.unwrap_or(Color32::from_rgb(220, 106, 0)));
        p.line_segment([arc[24], arc[24] + vec2(-1., 4.)], stroke);
        p.line_segment([arc[24], arc[24] + vec2(4., 1.)], stroke);
        p.add(Shape::line(arc, stroke));
        p.circle_filled(c, 1.8, stroke.color);
    } else {
        for sign in [-1., 1.] {
            let end = c + vec2(8. * sign, 0.);
            let s = Stroke::new(1.7, color.unwrap_or(BLUE));
            p.line_segment([c, end], s);
            for y in [-4., 4.] {
                p.line_segment([end, end + vec2(-4. * sign, y)], s);
            }
        }
    }
}

fn play_button(ui: &mut Ui, active: bool, enabled: bool, title: &str) -> bool {
    let (r, response) = ui.allocate_exact_size(
        vec2(35., 26.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let c = r.center();
    let fill = if active {
        BLUE
    } else if !enabled {
        ui.colors().pair(Color32::from_rgb(243, 246, 250), ui.colors().wash)
    } else if response.hovered() {
        ui.colors().pair(Color32::from_rgb(208, 228, 255), ui.colors().border)
    } else {
        ui.colors().pair(Color32::from_rgb(229, 240, 255), ui.colors().active)
    };
    let ink = if active {
        ui.colors().panel
    } else if enabled {
        BLUE
    } else {
        Color32::from_rgb(160, 177, 200)
    };
    ui.painter().rect_filled(r, 5., fill);
    if active {
        ui.painter()
            .rect_filled(Rect::from_center_size(c, vec2(10., 10.)), 1., ink);
    } else {
        ui.painter().add(Shape::convex_polygon(
            vec![c + vec2(-4., -6.), c + vec2(6., 0.), c + vec2(-4., 6.)],
            ink,
            Stroke::NONE,
        ));
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, title));
    if enabled {
        response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if active {
                "Остановить"
            } else {
                title
            })
            .clicked()
    } else {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Plan {
    pub screw: Option<Lead>,
    pub values: [f64; 3],
    pub limits: [Limits; 3],
}
impl Plan {
    pub fn rotation(self, kind: Joint) -> Option<placed::Rotation> {
        matches!(kind, Cylindrical | Screw).then(|| placed::Rotation {
            angle: self.values[1],
            limits: self.limits[1],
        })
    }
}

#[derive(Clone, Copy)]
struct Playback {
    mask: u8,
    start: f64,
}

pub(super) struct Motion {
    pub limits: [LimitFields; 3],
    values: [String; 3],
    enabled: [bool; 3],
    pitch: String,
    left: bool,
    source: usize,
    relative: bool,
    play: Option<Playback>,
    pub error: String,
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            limits: Default::default(),
            values: [0.; 3].map(text),
            enabled: [true; 3],
            pitch: text(Lead::default().pitch),
            left: false,
            source: 1,
            relative: false,
            play: None,
            error: String::new(),
        }
    }
}
impl Mate {
    pub(super) fn coordinates(&self) -> [f64; 3] {
        if let Some(b) = self.info.ball {
            return [self.value, b.y.angle, b.z.angle];
        }
        if let Some(p) = self.info.plane {
            return [self.value, p.v, p.turn.angle];
        }
        [self.value, self.info.rotation.map_or(0., |r| r.angle), 0.]
    }
    pub(super) fn ranges(&self) -> [Limits; 3] {
        if let Some(b) = self.info.ball {
            return [self.info.limits, b.y.limits, b.z.limits];
        }
        if let Some(p) = self.info.plane {
            return [self.info.limits, p.v_limits, p.turn.limits];
        }
        [
            self.info.limits,
            self.info.rotation.map_or(Limits::default(), |r| r.limits),
            Limits::default(),
        ]
    }
}
impl Joint {
    pub(super) fn angular(self, j: usize) -> bool {
        match self {
            Planar => j == 2,
            Cylindrical | Screw => j == 1,
            _ => self.unit() == Some("°"),
        }
    }
    pub(super) fn coordinate_count(self) -> usize {
        match self {
            Spherical | Planar => 3,
            Cylindrical | Screw => 2,
            _ => 1,
        }
    }
}
impl Motion {
    pub fn new(m: &Mate, drive: bool) -> Self {
        Self {
            limits: m.ranges().map(Into::into),
            pitch: text(m.info.screw.unwrap_or_default().pitch),
            left: m.info.screw.is_some_and(|p| p.left),
            values: if drive {
                [0.; 3].map(text)
            } else {
                m.coordinates().map(text)
            },
            relative: drive,
            ..Default::default()
        }
    }
    fn lead(&self) -> Result<Lead> {
        let lead = Lead {
            pitch: limits::number(&self.pitch).ok_or("Введите шаг резьбы в мм/об.")?,
            left: self.left,
        };
        lead.validate()?;
        Ok(lead)
    }
    // Only the last field the user edited is authoritative. Never feed
    // rounded text from the linked field back into the solver.
    fn sync_screw(&mut self) {
        let other = 1 - self.source;
        self.values[other] = match (self.lead(), limits::number(&self.values[self.source])) {
            (Ok(lead), Some(v)) => {
                let x = if self.source == 0 {
                    lead.angle(v)
                } else {
                    lead.travel(v)
                };
                if !x.is_finite() {
                    String::new()
                } else if x.abs() < 0.0001 {
                    text(x)
                } else {
                    short(x)
                }
            }
            _ => String::new(),
        };
    }
    pub fn plan(&self, kind: Joint, original: Option<&Mate>) -> Result<Plan> {
        let base = original.map_or([0.; 3], Mate::coordinates);
        if kind == Screw {
            let lead = self.lead()?;
            let limits = [
                self.limits[0].parse().map_err(|e| format!("Ход · {e}"))?,
                self.limits[1].parse().map_err(|e| format!("Угол · {e}"))?,
            ];
            let ranges = lead.effective(limits)?;
            let j = self.source;
            let v = limits::number(&self.values[j])
                .filter(|x| x.abs() <= 1e6)
                .ok_or("Введите ход или угол в диапазоне от −1 000 000 до 1 000 000.")?;
            let travel = if j == 0 { v } else { lead.travel(v) };
            let values = lead.position(
                if self.relative {
                    base[0] + travel
                } else {
                    travel
                },
                ranges[0],
            )?;
            return Ok(Plan {
                values: [values[0], values[1], 0.],
                limits: [limits[0], limits[1], Limits::default()],
                screw: Some(lead),
            });
        }
        let mut plan = Plan {
            screw: None,
            values: base,
            limits: original.map_or([Limits::default(); 3], Mate::ranges),
        };
        let n = kind.coordinate_count();
        if !self.enabled[..n].contains(&true) {
            return Err("Выберите хотя бы одно движение.".into());
        }
        for j in 0..n {
            if !self.enabled[j] {
                continue;
            }
            let name = if kind == Planar {
                planar::LABELS[j]
            } else if kind == Spherical {
                ["Угол X", "Угол Y", "Угол Z"][j]
            } else if kind.angular(j) {
                "Угол"
            } else {
                "Ход"
            };
            let v = limits::number(&self.values[j])
                .ok_or_else(|| format!("{name} · введите число."))?;
            if !v.is_finite() || v.abs() > 1e6 {
                return Err(format!("{name} вне допустимого диапазона").into());
            }
            let limits = if kind.is_pair() {
                self.limits[j]
                    .parse()
                    .map_err(|e| format!("{name} · {e}"))?
            } else {
                Limits::default()
            };
            let q = limits.clamp(if self.relative { base[j] + v } else { v });
            if !q.is_finite() || q.abs() > 1e6 {
                return Err(format!("{name} вне допустимого диапазона").into());
            }
            plan.values[j] = q;
            plan.limits[j] = limits;
        }
        Ok(plan)
    }
    fn play(&mut self, mask: u8, now: f64) {
        self.error.clear();
        self.play = if self.play.is_some_and(|p| p.mask == mask) {
            None
        } else {
            Some(Playback { mask, start: now })
        };
    }

    // One shared phase keeps the two motions in sync. With no displacement
    // requested, demonstrate the available range and return to the start.
    pub fn sample(&self, kind: Joint, base: [f64; 3], mut plan: Plan, now: f64) -> Option<Plan> {
        let play = self.play?;
        let t = (now - play.start).max(0.) * std::f64::consts::TAU / 3.2;
        let fraction = (1. - t.cos()) * 0.5;
        if let Some(lead) = plan.screw {
            let range = lead.effective([plan.limits[0], plan.limits[1]]).ok()?[0];
            let start = range.clamp(base[0]);
            let delta = plan.values[0] - start;
            let travel = if delta.abs() < 1e-12 {
                start + lead.per_turn() * t.sin()
            } else {
                start + delta * fraction
            };
            let [mm, deg] = lead.position(travel, range).ok()?;
            plan.values = [mm, deg, 0.];
            return Some(plan);
        }
        let demo = (0..kind.coordinate_count())
            .all(|j| play.mask & (1 << j) == 0 || base[j] == plan.values[j]);
        for j in 0..kind.coordinate_count() {
            let range = plan.limits[j];
            let start = range.clamp(base[j]);
            if play.mask & (1 << j) == 0 {
                plan.values[j] = base[j];
                if range.clamp(base[j]) != base[j] {
                    plan.limits[j] = Limits::default();
                }
            } else if demo {
                let d = if kind.angular(j) { 45. } else { 10. };
                let high = range.max.unwrap_or((start + d).min(1e6));
                let low = range.min.unwrap_or((start - d).max(-1e6));
                let end = if t.sin() >= 0. { high } else { low };
                plan.values[j] = start + (end - start) * t.sin().powi(2);
            } else {
                plan.values[j] = start + (plan.values[j] - start) * fraction;
            }
        }
        Some(plan)
    }

    pub fn fail(&mut self, e: impl std::fmt::Display) {
        self.play = None;
        self.error = e.to_string();
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        kind: Joint,
        original: Option<&Mate>,
        axis: Option<V>,
        drive: bool,
        ready: bool,
    ) -> Option<Plan> {
        let base = original.map_or([0.; 3], Mate::coordinates);
        let screw = kind == Screw;
        let count = kind.coordinate_count();
        let three = count == 3;
        let names = if kind == Planar {
            planar::NAMES
        } else {
            spherical::NAMES
        };
        let degrees = if screw { 1 } else { count };
        let now = ui.input(|i| i.time);
        if drive {
            let previous = self.relative;
            ui.horizontal(|ui| {
                ui.add_sized([100., 25.], eframe::egui::Label::new("Режим ввода"));
                ui.selectable_value(&mut self.relative, true, "Приращение");
                ui.selectable_value(&mut self.relative, false, "Положение");
            });
            if previous != self.relative {
                for j in 0..count {
                    if let Some(v) = limits::number(&self.values[j]) {
                        self.values[j] = text(if self.relative {
                            v - base[j]
                        } else {
                            v + base[j]
                        });
                    }
                }
                self.play = None;
            }
        }
        if screw {
            ui.separator();
            ui.horizontal(|ui| {
                ui.add_sized([105., 26.], eframe::egui::Label::new("Шаг резьбы"));
                if drive {
                    if let Ok(lead) = self.lead() {
                        ui.strong(format!("{} мм/об  ·  {}", self.pitch, lead.hand()));
                    }
                } else {
                    if ui
                        .add_sized(
                            [105., 26.],
                            TextEdit::singleline(&mut self.pitch).char_limit(32),
                        )
                        .changed()
                    {
                        self.error.clear();
                    }
                    ui.label("мм/об");
                }
            });
            if !drive {
                ui.horizontal(|ui| {
                    ui.add_sized([105., 25.], eframe::egui::Label::new("Резьба"));
                    ui.selectable_value(&mut self.left, false, "Правая");
                    ui.selectable_value(&mut self.left, true, "Левая");
                });
            }
            self.sync_screw();
        }
        let angle = |j| kind.angular(j);
        let label = |j: usize| {
            if kind == Planar {
                planar::LABELS[j]
            } else if kind == Spherical {
                ["Поворот X", "Поворот Y", "Поворот Z"][j]
            } else if angle(j) {
                "Угол поворота"
            } else if kind == Offset {
                "Расстояние"
            } else {
                "Ход"
            }
        };
        let unit = |j| if angle(j) { "°" } else { " мм" };
        let axis_name = axis.map(direction).unwrap_or_else(|| "—".into());
        ui.separator();
        let initial_play = self.play.map(|p| p.mask);
        CollapsingHeader::new(RichText::new(format!("Степени свободы ({degrees})")).strong())
            .id_salt("degrees")
            .default_open(true)
            .show_unindented(ui, |ui| {
                let title = |ui: &mut Ui, width: f32, t: &str| {
                    ui.add_sized(
                        [width, 18.],
                        eframe::egui::Label::new(RichText::new(t).size(12.).color(MUTED_TEXT)),
                    );
                };
                let head = if self.relative {
                    "Изменение"
                } else {
                    "Значение"
                };
                ui.horizontal(|ui| {
                    title(ui, 156., "Движение");
                    title(ui, 39., "Ось");
                    title(ui, 79., head);
                    ui.add_space(21.);
                    title(ui, 41., if screw {"Связь"} else {"Пуск"});
                });
                for j in 0..count {
                    let mask = 1 << j;
                    let active = initial_play.is_some_and(|bits|bits & mask != 0);
                    let bg = if active {
                        ui.colors().pair(Color32::from_rgb(219, 237, 255), ui.colors().active)
                    } else {
                        ui.colors().pair(Color32::from_rgb(243, 247, 253), ui.colors().wash)
                    };
                    Frame::new()
                        .fill(bg)
                        .corner_radius(5.)
                        .inner_margin(eframe::egui::Margin::symmetric(4, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.allocate_ui(vec2(152., 26.), |ui| {
                                    ui.set_min_width(152.);
                                    axis_icon(ui, angle(j),three.then_some(AXIS_COLORS[j]));
                                    if drive && (kind == Cylindrical || three) {
                                        if ui.checkbox(&mut self.enabled[j], label(j)).changed() {
                                            self.play = None;
                                            self.error.clear();
                                        }
                                    } else {
                                        ui.label(label(j));
                                    }
                                });
                                ui.add_sized(
                                    [39., 26.],
                                    eframe::egui::Label::new(
                                        if three {RichText::new(names[j]).strong().color(AXIS_COLORS[j])}
                                        else {RichText::new(&axis_name).strong().color(MUTED_TEXT)},
                                    ),
                                );
                                ui.add_enabled_ui(self.enabled[j], |ui| {
                                    ui.allocate_ui(vec2(100., 26.), |ui| {
                                        ui.set_min_width(100.);
                                        let field = ui.add_sized(
                                            [72., 26.],
                                            TextEdit::singleline(&mut self.values[j])
                                                .char_limit(32),
                                        );
                                        if field.changed() {
                                            if screw {
                                                self.source = j;
                                                self.sync_screw();
                                            }
                                            self.error.clear();
                                        }
                                        ui.label(unit(j).trim());
                                    });
                                });
                                if screw {
                                    // The bracket connects the two rows of one mechanical motion.
                                    let (r,response)=ui.allocate_exact_size(vec2(35.,26.), Sense::hover());
                                    response.on_hover_text("Задайте ход или угол. Второе значение рассчитывается по шагу резьбы.");
                                    let c=r.center();
                                    let end=c+vec2(-7.,0.);
                                    let corner=c+vec2(4.,0.);
                                    let line=Stroke::new(1.6,BLUE);
                                    let y=if j==0 {20.} else {-20.};
                                    ui.painter().line_segment([corner,corner+vec2(0.,y)],line);
                                    ui.painter().line_segment([end,corner],line);
                                    ui.painter().circle_filled(end,3.,BLUE);
                                } else if play_button(
                                        ui,
                                        active,
                                        self.enabled[j] && ready,
                                        if angle(j) {
                                            "Показать поворот"
                                        } else {
                                            "Показать перемещение"
                                        },
                                    )
                                {
                                    self.play(mask, now);
                                }
                            });
                        });
                }
                if count >= 2 {
                    let combined = (0..count).fold(0u8, |bits,j| if self.enabled[j]{ bits | (1 << j) } else {bits});
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [313., 24.],
                            eframe::egui::Label::new(
                                RichText::new(if three {"Выбранные оси одновременно"} else if screw {
                                    "Винтовое движение"
                                } else {
                                    "Оба движения одновременно"
                                })
                                .strong()
                                .color(MUTED_TEXT),
                            ),
                        );
                        if play_button(
                            ui,
                            initial_play == Some(combined),
                            combined.count_ones()>=2 && ready,
                            if three {"Показать выбранные движения"} else if screw {
                                "Показать винтовое движение"
                            } else {
                                "Показать оба движения"
                            },
                        ) {
                            self.play(combined, now);
                        }
                    });
                }
            });
        if kind.is_pair() {
            ui.separator();
            CollapsingHeader::new(RichText::new("Ограничения движения").strong())
                .id_salt("ranges")
                .default_open(true)
                .show_unindented(ui, |ui| {
                    let cell = |ui: &mut Ui, t: &str, width: f32| {
                        ui.add_sized(
                            [width, 21.],
                            eframe::egui::Label::new(RichText::new(t).strong().color(MUTED_TEXT)),
                        )
                    };
                    ui.horizontal(|ui| {
                        ui.allocate_space(vec2(if three { 88. } else { 104. }, 21.));
                        for j in 0..count {
                            cell(
                                ui,
                                if kind == Planar {
                                    ["U, мм", "V, мм", "Угол, °"][j]
                                } else if three {
                                    ["X, °", "Y, °", "Z, °"][j]
                                } else if angle(j) {
                                    "Угол, °"
                                } else {
                                    "Ход, мм"
                                },
                                if three { 83. } else { 122. },
                            );
                        }
                    });
                    for (i, title) in ["Минимум", "Максимум"].into_iter().enumerate()
                    {
                        ui.horizontal(|ui| {
                            let id = ui
                                .add_sized(
                                    [if three { 76. } else { 82. }, 26.],
                                    eframe::egui::Label::new(title),
                                )
                                .id;
                            for j in 0..count {
                                ui.add_enabled_ui(self.enabled[j], |ui| {
                                    let input = &mut self.limits[j].0[i];
                                    let mut bounded = !input.trim().is_empty();
                                    ui.spacing_mut().icon_spacing = 0.;
                                    if three {
                                        ui.spacing_mut().item_spacing.x = 1.;
                                    }
                                    if ui
                                        .checkbox(&mut bounded, "")
                                        .on_hover_text(if bounded {
                                            "Снять ограничение"
                                        } else {
                                            "Задать ограничение"
                                        })
                                        .changed()
                                    {
                                        *input = if bounded {
                                            short(base[j])
                                        } else {
                                            String::new()
                                        };
                                        self.error.clear();
                                    }
                                    let response = ui.add_sized(
                                        [if three { 56. } else { 103. }, 26.],
                                        TextEdit::singleline(input)
                                            .hint_text(if three {
                                                "—"
                                            } else {
                                                "Не задан"
                                            })
                                            .char_limit(32),
                                    );
                                    if response.changed() {
                                        self.error.clear();
                                    }
                                    response.labelled_by(id);
                                });
                            }
                        });
                    }
                });
        }
        if !ready {
            self.play = None;
        }
        let plan = match self.plan(kind, original) {
            Err(e) => {
                self.play = None;
                ui.colored_label(ERROR, e.to_string());
                return None;
            }
            Ok(plan) => plan,
        };
        let playing = self.sample(kind, base, plan, now);
        for j in 0..count {
            let q = plan.values[j];
            if self.enabled[j]
                && (!screw || self.source == j)
                && limits::number(&self.values[j])
                    .is_some_and(|v| (q - if self.relative { v + base[j] } else { v }).abs() > 1e-9)
            {
                ui.colored_label(
                    WARNING,
                    format!(
                        "{} после применения — {}{}",
                        if three {
                            label(j)
                        } else if angle(j) {
                            "Угол"
                        } else {
                            "Ход"
                        },
                        short(q),
                        unit(j)
                    ),
                );
            }
        }
        if drive || playing.is_some() {
            let pair = |a: [f64; 3]| {
                (0..count)
                    .map(|j| {
                        if three {
                            format!("{} {}{}", names[j], short(a[j]), unit(j))
                        } else {
                            format!("{}{}", short(a[j]), unit(j))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("   ·   ")
            };
            ui.separator();
            ui.horizontal(|ui| {
                ui.colored_label(MUTED_TEXT, "Сейчас");
                ui.label(pair(base));
            });
            ui.horizontal(|ui| {
                let (name, v) = if let Some(p) = playing {
                    ("Предпросмотр", p.values)
                } else {
                    ("После применения", plan.values)
                };
                ui.colored_label(BLUE, name);
                ui.label(RichText::new(pair(v)).strong().color(BLUE));
            });
        }
        if !self.error.is_empty() {
            ui.colored_label(ERROR, &self.error);
        }
        Some(plan)
    }
}

impl Editor {
    pub(super) fn show_motion_preview(&mut self, ctx: &Context, doc: Document) {
        self.assembly.preview = Some(Box::new(doc));
        self.assembly.preview_texture = None;
        self.texture = None;
        ctx.request_repaint();
    }
}

#[derive(Default)]
pub(in crate::editor) struct Drive {
    joint: Option<(usize, usize)>,
    input: Motion,
}
impl Drive {
    fn choose(&mut self, d: &Document, id: (usize, usize)) {
        let m = &d.parts[id.0].spec.component.mates[id.1];
        self.joint = Some(id);
        self.input = Motion::new(m, true);
    }
}
impl Editor {
    pub(in crate::editor) fn start_drive(&mut self) {
        let ids = self.selected_bodies();
        let active = self
            .assembly
            .placement
            .active
            .filter(|(i, _)| ids.contains(i));
        let mut drive = Drive::default();
        let pair = active
            .filter(|&(i, k)| {
                self.doc
                    .parts
                    .get(i)
                    .and_then(|b| b.spec.component.mates.get(k))
                    .is_some_and(|m| !m.disabled && m.kind.unit().is_some())
            })
            .or_else(|| {
                ids.iter()
                    .find_map(|&i| self.doc.parts[i].spec.driver_index().map(|k| (i, k)))
            });
        self.assembly.clear();
        self.assembly.open = false;
        if let Some(id) = pair {
            drive.choose(&self.doc, id);
        }
        self.assembly.placement.active = pair;
        self.assembly.drive = Some(drive);
    }

    pub(super) fn drive_panel(&mut self, ctx: &Context) {
        let Some(mut drive) = self.assembly.drive.take() else {
            return;
        };
        let mut open = true;
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut apply = None;
        let mut preview = None;
        panel(ctx, "Привод соединений")
            .open(&mut open)
            .show(ctx, |ui| {
                setup(ui);
                let d = &self.doc;
                let name = |i: usize, k: usize| {
                    format!(
                        "{}  ·  {}",
                        d.parts[i].spec.component.mates[k].tree_name(k),
                        d.name(i)
                    )
                };
                let mut selected = drive.joint.filter(|&(i, k)| {
                    d.parts
                        .get(i)
                        .and_then(|b| b.spec.component.mates.get(k))
                        .is_some_and(|m| !m.disabled && m.kind.unit().is_some())
                });
                if selected.is_none() {
                    selected = self
                        .selected_bodies()
                        .into_iter()
                        .find_map(|i| d.parts[i].spec.driver_index().map(|k| (i, k)));
                }
                ui.strong("Соединение");
                ComboBox::from_id_salt("drive-joint")
                    .width(WIDTH)
                    .selected_text(
                        selected
                            .map_or_else(|| "Выберите соединение".to_string(), |(i, k)| name(i, k)),
                    )
                    .truncate()
                    .show_ui(ui, |ui| {
                        for (i, p) in d.parts.iter().enumerate() {
                            for (k, m) in p.spec.component.mates.iter().enumerate() {
                                if !m.disabled && m.kind.unit().is_some() {
                                    ui.selectable_value(&mut selected, Some((i, k)), name(i, k));
                                }
                            }
                        }
                    });
                if let Some(id) = selected
                    && drive.joint != Some(id)
                {
                    drive.choose(d, id);
                    self.assembly.placement.active = selected;
                }
                let Some((i, k)) = selected else {
                    ui.label("Выберите подвижный компонент или соединение из списка.");
                    cancel |= buttons(ui, "Применить", false).1;
                    return;
                };
                let m = &d.parts[i].spec.component.mates[k];
                let axis = m.world_axis(d, i).map(|r| r.n);
                summary(ui, d, i, m);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [103., 21.],
                        eframe::egui::Label::new(RichText::new("Тип движения").color(MUTED_TEXT)),
                    );
                    ui.label(m.kind.label());
                });
                let plan = drive.input.show(ui, m.kind, Some(m), axis, true, true);
                let (ok, close) = buttons(ui, "Применить", plan.is_some());
                cancel |= close;
                if let Some(plan) = plan {
                    if ok {
                        apply = Some((i, k, plan));
                    } else if let Some(p) =
                        drive
                            .input
                            .sample(m.kind, m.coordinates(), plan, ctx.input(|i| i.time))
                    {
                        preview = Some((i, k, p));
                    }
                }
            });
        if !open || cancel {
            return;
        }
        if let Some((i, k, plan)) = apply.or(preview) {
            let m = &self.doc.parts[i].spec.component.mates[k];
            if apply.is_some() && plan.values == m.coordinates() && plan.limits == m.ranges() {
                return;
            }
            match self.doc.with_plan(i, k, plan) {
                Ok(doc) if apply.is_some() => {
                    self.change(doc);
                    self.assembly.placement.active = Some((i, k));
                    return;
                }
                Ok(doc) => self.show_motion_preview(ctx, doc),
                Err(e) => drive.input.fail(e),
            }
        }
        self.assembly.drive = Some(drive);
    }
}

pub(super) fn summary(ui: &mut Ui, d: &Document, i: usize, m: &Mate) {
    for (title, v) in [
        ("Подвижный", d.component_title(i)),
        ("Опорный", d.component_title(m.target)),
    ] {
        ui.horizontal(|ui| {
            ui.add_sized(
                [103., 21.],
                eframe::egui::Label::new(RichText::new(title).color(MUTED_TEXT)),
            );
            ui.add(eframe::egui::Label::new(v).truncate());
        });
    }
}

impl Editor {
    pub(super) fn face_motion_trial(&self, value: f64, limits: Limits) -> Result<Document> {
        let [Some((target, b)), Some((i, a))] = self.assembly.faces else {
            return Err("Выберите обе грани".into());
        };
        let kind = self.assembly.kind;
        let mut spec = self
            .doc
            .parts
            .get(i)
            .ok_or("Компонент не найден")?
            .spec
            .clone();
        let base = self
            .doc
            .parts
            .get(target)
            .ok_or("Опорный компонент не найден")?;
        let editing = self.assembly.editing;
        if let Some((j, k)) = editing {
            if i != j {
                return Err("Выберите прежнее подвижное тело".into());
            }
            if k >= spec.component.mates.len() {
                return Err("Список сопряжений изменился. Повторите выбор".into());
            }
        }
        let old = editing.map(|(_, k)| &spec.component.mates[k]);
        let mut info = old.map(|m| m.info.clone()).unwrap_or_default();
        info.limits = limits;
        if kind!=Center {info.midplanes=None;}
        let pending = Mate {
            disabled: old.is_some_and(|m| m.disabled),
            before: old.map_or(Some(spec.component.pose), |m| m.before),
            info,
            supports: None,
            relative: old
                .filter(|m| {
                    kind.is_pair() && m.kind == kind && (m.target, m.a, m.b) == (target, a, b)
                })
                .map(|m| m.relative)
                .unwrap_or_else(|| spec.component.pose.relative(base.spec.component.pose)),
            target,
            a,
            b,
            kind,
            value: limits.clamp(value),
            flip: self.assembly.flip,
        }
        .anchored(&self.doc.parts[i], base)?;
        if let Some((_, k)) = editing {
            spec.component.mates[k] = pending;
        } else {
            spec.component.mates.push(pending);
        }
        let mut d = self.doc.clone();
        d.parts[i] = Rc::new(self.doc.parts[i].with_joint_spec(spec)?);
        d.selected = Some(i);
        d.solve_movement(&self.doc)?;
        Ok(d)
    }
    #[cfg(test)]
    pub(in crate::editor) fn test_drive_increment(&mut self, delta: f64) -> Result<()> {
        let drive = self.assembly.drive.take().ok_or("Нет привода")?;
        let (i, k) = drive.joint.ok_or("Нет соединения")?;
        let m = &self.doc.parts[i].spec.component.mates[k];
        let mut input = drive.input;
        input.values[0] = text(delta);
        let plan = input.plan(m.kind, Some(m))?;
        self.change(self.doc.with_plan(i, k, plan)?);
        Ok(())
    }
}
#[cfg(test)]
impl Motion {
    pub(super) fn with_ranges(ranges: [Limits; 2]) -> Self {
        Self {
            limits: [ranges[0], ranges[1], Limits::default()].map(Into::into),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planar_drive_masks_limits_and_units() -> Result<()> {
        let mut f = Motion::default();
        let base = [0.; 3];
        f.play(7, 0.);
        let demo = f.sample(Planar, base, f.plan(Planar, None)?, 0.8).unwrap();
        assert_eq!(demo.values, [10., 10., 45.]);
        f.values = ["-21,75".into(), "42".into(), "79".into()];
        f.limits[0].0[0] = "-21".into();
        f.limits[1].0[1] = "31".into();
        f.limits[2].0 = ["37".into(), "37".into()];
        for mask in 1..8 {
            f.enabled = [1, 2, 4].map(|i| mask & i != 0);
            let plan = f.plan(Planar, None)?;
            for (j, v) in [-21., 31., 37.].into_iter().enumerate() {
                assert_eq!(plan.values[j], if f.enabled[j] { v } else { 0. });
            }
        }
        f.limits[1].0[0] = "32".into();
        assert!(
            f.plan(Planar, None)
                .unwrap_err()
                .to_string()
                .contains("Ход V")
        );
        f.enabled = [false; 3];
        assert!(f.plan(Planar, None).is_err());
        Ok(())
    }

    #[test]
    fn drive_handles_mixed_limits_optional_axes_and_atomic_validation() -> Result<()> {
        let d = File::load(&home::sample_path("cylindrical.sldrcad"))?;
        let m = &d.parts[1].spec.component.mates[0];
        let mut f = Motion::new(m, true);
        f.values = ["-8,25".into(), "17".into(), "0".into()];
        let p = f.plan(m.kind, Some(m))?;
        assert_eq!(p.values, [-4.75, 41., 0.]);
        f.play(3, 10.);
        let half = f.sample(m.kind, m.coordinates(), p, 10.8).unwrap();
        assert!((half.values[0] + 0.625).abs() < 1e-8 && (half.values[1] - 32.5).abs() < 1e-8);
        let doc = d.with_plan(1, 0, half)?;
        assert!((doc.parts[1].spec.component.pose.t[0] + 0.625).abs() < 1e-6);
        f.enabled = [true, false, true];
        f.values = ["-55".into(), "nan".into(), "0".into()];
        f.limits[1].0[1] = "1".into();
        let p = f.plan(m.kind, Some(m))?;
        assert_eq!(p.values, [-24., 24., 0.]);
        assert_eq!(p.limits[1], m.info.rotation.unwrap().limits);
        f.enabled = [true, true, true];
        assert!(f.plan(m.kind, Some(m)).is_err());
        f.values = ["-55".into(), "105".into(), "0".into()];
        f.limits[1].0[1] = "40".into();
        assert_eq!(f.plan(m.kind, Some(m))?.values, [-24., 40., 0.]);
        f.enabled = [false, true, true];
        assert_eq!(f.plan(m.kind, Some(m))?.values, [3.5, 40., 0.]);
        f.enabled = [false, false, true];
        assert!(f.plan(m.kind, Some(m)).is_err());
        assert_eq!(m.coordinates(), [3.5, 24., 0.]);
        Ok(())
    }
}

#[test]
fn screw_preview_preserves_turns_and_enforces_both_limits() -> Result<()> {
    for left in [false, true] {
        let sign = if left { -1. } else { 1. };
        let mut input = Motion {
            pitch: "1,25".into(),
            left,
            ..Default::default()
        };
        input.values[1] = "1080".into();
        input.sync_screw();
        let target = input.plan(Screw, None)?;
        assert_eq!(target.values, [3.75 * sign, 1080., 0.]);
        input.play(3, 0.);
        for tick in 0..=32 {
            let at = input
                .sample(Screw, [0.; 3], target, tick as f64 / 10.)
                .unwrap();
            assert!((at.values[0] * sign * 360. - 1.25 * at.values[1]).abs() < 1e-8);
            if tick == 16 {
                assert_eq!(at.values, target.values);
            }
        }
        input.source = 0;
        input.values[0] = "-2,5".into();
        input.sync_screw();
        assert_eq!(input.plan(Screw, None)?.values, [-2.5, -720. * sign, 0.]);
        input.limits[1] = Limits {
            min: Some(-180.),
            max: Some(360.),
        }
        .into();
        let result = input.plan(Screw, None)?;
        assert_eq!(
            result.values,
            if left {
                [-1.25, 360., 0.]
            } else {
                [-0.625, -180., 0.]
            }
        );
        input.limits[0].0[0] = "2".into();
        assert!(input.plan(Screw, None).is_err());
    }
    for pitch in ["", "0", "-1", "nan", "inf", "1e-310"] {
        let input = Motion {
            pitch: pitch.into(),
            ..Default::default()
        };
        assert!(input.plan(Screw, None).is_err());
    }
    Ok(())
}
