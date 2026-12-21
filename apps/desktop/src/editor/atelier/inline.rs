//! Dimension entry is transient. Only the original expressions, never the moving
//! mouse readings, are passed to the solver and recorded in the document.
use super::*;
use std::collections::BTreeMap;
mod geometry;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Entry {
    pub(super) extra: BTreeMap<String, String>,
    pub(super) raw: Option<Pt>,
    pub(super) anchor_y: Option<f32>,
    active: usize,
    // None means selected: the next character replaces the whole value.
    caret: Option<usize>,
    boxes: Vec<Rect>,
    pub(super) error: String,
}

fn name(key: &str) -> &'static str {
    match key {
        "length" | "guide_length" => "Длина",
        "angle" | "guide_angle" => "Угол",
        "width" => "Ширина",
        "height" => "Высота",
        "diameter" => "Диаметр",
        "sweep" => "Угол дуги",
        "sides" => "Стороны",
        "major_radius" => "Большой R",
        "minor_radius" => "Малый R",
        "rho" => "Параметр ρ",
        "offset" => "Отступ",
        "along" => "Положение",
        _ => "Радиус",
    }
}

impl Studio2 {
    pub(super) fn fields(&self) -> &'static [&'static str] {
        match (self.tool.as_str(), self.xy.len()) {
            ("line" | "line.midpoint", 1) => &["length", "angle"],
            ("rectangle.center" | "rectangle.two_point", 1) => &["width", "height"],
            ("rectangle.rounded", 1) => &["width", "height", "corner"],
            ("rectangle.edge_center", 1) => &["length"],
            ("rectangle.three_point", 1) => &["length", "angle"],
            ("rectangle.three_point" | "rectangle.edge_center", 2) => &["width"],
            ("circle.center" | "circle.two_point", 1) | ("circle.three_point", 2) => {
                if !self.dims[1].is_empty() {
                    &["radius"]
                } else {
                    &["diameter"]
                }
            }
            ("ellipse", 1) => &["major_radius"],
            ("ellipse", 2) => &["minor_radius"],
            ("arc.center_point" | "slot.arc_center", 1) => &["radius"],
            ("arc.center_point" | "slot.arc_center", 2) => &["sweep"],
            ("arc.three_point", 2) => &["radius", "sweep"],
            ("polygon.edge", 1) => &["length", "sides"],
            ("polygon.inscribed" | "polygon.circumscribed", 1) => &["radius", "sides"],
            ("slot.center_to_center" | "slot.center_point" | "slot.overall", 1) => &["length"],
            ("slot.center_to_center" | "slot.center_point" | "slot.overall", 2)
            | ("slot.arc_center" | "slot.arc_three_point", 3) => &["width"],
            ("conic", 2) => &["rho"],
            ("circle.two_tangent", 0) if self.picks.len() >= 2 => &["tangent_radius"],
            ("construction_line.horizontal", 0) => &["guide_length", "along", "offset"],
            ("construction_line.vertical", 0) => &["guide_length", "offset", "along"],
            ("construction_line.angle", 0) => &["guide_angle", "guide_length"],
            ("construction_line.parallel", 0) if !self.picks.is_empty() => {
                &["guide_length", "offset"]
            }
            ("construction_line.perpendicular", 0) if !self.picks.is_empty() => &["guide_length"],
            _ => &[],
        }
    }
    pub(super) fn reset_fields(&mut self) {
        self.entry = Default::default();
        self.dims = Default::default();
    }
    pub(super) fn next_fields(&mut self) {
        self.entry.active = 0;
        self.entry.caret = None;
        self.entry.boxes.clear();
        self.entry.error.clear();
    }
    pub(super) fn expression(&self, k: &str) -> &str {
        if let Some(i) = roles(&self.tool).iter().position(|v| *v == k) {
            &self.dims[i]
        } else {
            self.entry.extra.get(k).map_or("", String::as_str)
        }
    }
    fn set_expression(&mut self, k: &str, s: String) {
        if let Some(i) = roles(&self.tool).iter().position(|v| *v == k) {
            self.dims[i] = s;
        } else if s.is_empty() {
            self.entry.extra.remove(k);
        } else {
            self.entry.extra.insert(k.into(), s);
        }
        self.entry.error.clear();
        self.report.clear();
    }
    pub(super) fn stage_has_input(&self) -> bool {
        self.fields()
            .iter()
            .any(|k| !self.expression(k).trim().is_empty())
    }
    pub(super) fn over_field(&mut self, pos: Pos2, res: &Response) -> bool {
        if self.fields().is_empty() {
            return false;
        }
        let Some(i) = self.entry.boxes.iter().position(|r| r.contains(pos)) else {
            return false;
        };
        if res.clicked() {
            self.entry.active = i;
            self.entry.caret = None;
            res.ctx.memory_mut(|m| m.stop_text_input());
        }
        res.ctx.set_cursor_icon(CursorIcon::Text);
        true
    }
    fn enter_size(&mut self, b: &mut Book) {
        let Some(p) = self.entry.raw.or_else(|| self.xy.last().copied()) else {
            self.entry.error = "Укажите положение на холсте".into();
            return;
        };
        self.point_ref(b, p, None);
    }

    /// Handle ordered Text / Tab / Enter events before global shortcuts. This is
    /// important for fast typing: an entire rectangle can arrive in one frame.
    pub(super) fn inline_keys(&mut self, b: &mut Book, ctx: &Context) -> bool {
        if self.fields().is_empty() {
            return false;
        }
        let mut used = false;
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            let fields = self.fields();
            if fields.is_empty() {
                break;
            }
            self.entry.active %= fields.len();
            let key = fields[self.entry.active];
            let mut s = self.expression(key).to_owned();
            let mut cursor = self.entry.caret.unwrap_or(s.len()).min(s.len());
            while !s.is_char_boundary(cursor) {
                cursor -= 1
            }
            let prev = || s[..cursor].char_indices().last().map_or(0, |(i, _)| i);
            let next = || {
                s[cursor..]
                    .chars()
                    .next()
                    .map_or(cursor, |c| cursor + c.len_utf8())
            };
            // egui-winit can send the V release on a separate frame. Don't
            // let it paste geometry after a clipboard expression.
            if matches!(ev, Event::Paste(_)) {
                self.paste_received = true;
                used = true;
            }
            match ev {
                Event::Text(v) | Event::Paste(v)
                    if !v.is_empty() && !v.contains(['\n', '\r', '\t']) =>
                {
                    if self.entry.caret.is_none() {
                        s.clear();
                        cursor = 0
                    }
                    if s.len() + v.len() <= 4096 {
                        s.insert_str(cursor, &v);
                        self.entry.caret = Some(cursor + v.len());
                        self.set_expression(key, s);
                    } else {
                        self.entry.error = "Слишком длинная формула".into()
                    }
                }
                Event::Key {
                    key: k,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } => {
                    if modifiers.command || modifiers.ctrl {
                        if k == Key::A {
                            self.entry.caret = None;
                        } else {
                            continue;
                        }
                    } else if modifiers.alt {
                        continue;
                    } else {
                        match k {
                            Key::Tab => {
                                let delta = if modifiers.shift { fields.len() - 1 } else { 1 };
                                self.entry.active = (self.entry.active + delta) % fields.len();
                                self.entry.caret = None;
                                ctx.input_mut(|i| i.consume_key(modifiers, Key::Tab));
                                // egui queues focus traversal before widget input.
                                // Consume the queued move before the ribbon sees it.
                                ctx.memory_mut(|m| {
                                    let id = eframe::egui::Id::new("inline-dimension-tab");
                                    m.interested_in_focus(id, eframe::egui::LayerId::background());
                                    // Backtab can select last frame's last widget.
                                    m.stop_text_input();
                                });
                            }
                            Key::Enter if !repeat => {
                                if !self.stage_has_input()
                                    && self.tool == "line"
                                    && !used
                                    && self.entry.caret.is_none()
                                {
                                    continue;
                                }
                                self.enter_size(b);
                            }
                            Key::ArrowLeft => self.entry.caret = Some(prev()),
                            Key::ArrowRight => self.entry.caret = Some(next()),
                            Key::Home => self.entry.caret = Some(0),
                            Key::End => self.entry.caret = Some(s.len()),
                            Key::Backspace | Key::Delete => {
                                if s.is_empty() && self.entry.caret.is_none() && k == Key::Backspace
                                {
                                    continue;
                                }
                                if self.entry.caret.is_none() {
                                    s.clear();
                                    cursor = 0;
                                } else if k == Key::Backspace {
                                    let i = prev();
                                    s.drain(i..cursor);
                                    cursor = i;
                                } else {
                                    s.drain(cursor..next());
                                }
                                self.entry.caret = Some(cursor);
                                self.set_expression(key, s);
                            }
                            _ => continue,
                        }
                    }
                }
                _ => continue,
            }
            used = true;
        }
        if used {
            ctx.request_repaint();
        }
        used
    }

    pub(super) fn draw_fields(&mut self, ui: &Ui, paint: &Painter, bounds: Rect) {
        let fields = self.fields();
        self.entry.boxes.clear();
        if fields.is_empty() || bounds.width() < 82. || bounds.height() < 90. {
            return;
        }
        let count = fields.len();
        let width = (bounds.width() - 18.).min(146. * count as f32);
        let x = bounds.center().x - width / 2.;
        let mut y = bounds.top() + 36.;
        let h = 40.;
        let cols = count.min(((width / 115.) as usize).max(1));
        let cell = width / cols as f32;
        // Put the strip at the other edge when it would cover the anchor.
        if self
            .entry
            .anchor_y
            .is_some_and(|v| v < y + 48. * count.div_ceil(cols) as f32)
        {
            y = (bounds.bottom() - 48. * count.div_ceil(cols) as f32 - 36.).max(bounds.top());
        }
        let mut error = self.entry.error.clone();
        let mut bottom = y;
        for (i, key) in fields.iter().copied().enumerate() {
            let rect = Rect::from_min_size(
                pos2(
                    x + (i % cols) as f32 * cell + 2.,
                    y + (i / cols) as f32 * (h + 4.),
                ),
                vec2(cell - 4., h),
            );
            bottom = rect.bottom();
            self.entry.boxes.push(rect);
            let text = self.expression(key);
            let locked = !text.trim().is_empty();
            let focus = i == self.entry.active && !ui.ctx().wants_keyboard_input();
            let bad = if let Err(msg) = self.number(key) {
                if error.is_empty() {
                    error = msg.to_string()
                }
                true
            } else {
                false
            };
            let col = if bad {
                Color32::DARK_RED
            } else if focus {
                BLUE
            } else if locked {
                TEAL
            } else {
                MUTED
            };
            let fill = if focus {
                Color32::from_rgb(233, 244, 255)
            } else {
                Color32::WHITE
            };
            paint.rect(
                rect,
                5.,
                fill,
                Stroke::new(if focus { 1.8 } else { 1. }, col),
                StrokeKind::Inside,
            );
            let inside = rect.shrink2(vec2(7., 2.));
            let p = paint.with_clip_rect(inside.intersect(bounds));
            let title = format!("{}{}", name(key), if locked { " •" } else { "" });
            p.text(
                inside.left_top(),
                Align2::LEFT_TOP,
                title,
                FontId::proportional(11.),
                col,
            );
            let display = if locked {
                text.to_owned()
            } else {
                self.readout(key)
            };
            let font = FontId::monospace(14.);
            let galley =
                paint.layout_no_wrap(display, font.clone(), if locked { INK } else { MUTED });
            let caret = self.entry.caret.filter(|n| text.is_char_boundary(*n));
            let dx = caret.map(|n| {
                paint
                    .layout_no_wrap(text[..n].to_owned(), font, INK)
                    .size()
                    .x
            });
            let shift = (dx.unwrap_or(0.) - inside.width() + 3.).max(0.);
            let start = inside.left_bottom() - vec2(shift, galley.size().y);
            if focus && caret.is_none() && locked {
                p.rect_filled(
                    Rect::from_min_size(start, galley.size()),
                    2.,
                    Color32::from_rgb(183, 218, 255),
                );
            }
            p.galley(start, galley, INK);
            if focus && let Some(dx) = dx {
                p.vline(start.x + dx, start.y..=inside.bottom(), (1., BLUE));
            }
        }
        let (hint, color) = if error.is_empty() {
            (
                "Tab / Shift+Tab · Enter — принять · Esc — отменить".into(),
                MUTED,
            )
        } else {
            (error, Color32::DARK_RED)
        };
        let line = paint.layout(
            hint,
            FontId::proportional(12.),
            color,
            (bounds.width() - 24.).max(20.),
        );
        let start = pos2(bounds.center().x - line.size().x / 2., bottom + 4.);
        paint.rect_filled(
            Rect::from_min_size(start, line.size()).expand(2.),
            3.,
            Color32::WHITE,
        );
        paint.galley(start, line, color);
    }
}
