//! Dimension entry is transient. Only the original expressions, never the moving
//! mouse readings, are passed to the solver and recorded in the document.
use super::*;
use std::collections::BTreeMap;
mod geometry;
mod guides;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Entry {
    pub(super) extra: BTreeMap<String, String>,
    pub(super) raw: Option<Pt>,
    pub(super) world: Option<[f64; 3]>,
    pub(super) active: usize,
    // None means selected: the next character replaces the whole value.
    pub(super) caret: Option<usize>,
    pub(super) boxes: Vec<Rect>,
    pub(super) dimension_tips: Vec<Pos2>,
    pub(super) dimension_value: Option<(f64, bool)>,
    pub(super) axis_label_at: Option<Pt>,
    handles: Vec<guides::Handle>,
    gizmo: Option<guides::MoveGizmo>,
    drag: Option<guides::Drag>,
    pub(super) error: String,
}

fn name(key: &str) -> &'static str {
    match key {
        "length" | "guide_length" | "segment" => "Длина",
        "angle" | "guide_angle" | "bearing" | "turn" => "Угол",
        "x" | "cx" => "X",
        "y" | "cy" => "Y",
        "z" => "Z",
        "size" => "Размер",
        "dx" => "Сдвиг X",
        "dy" => "Сдвиг Y",
        "spacing" => "Шаг X",
        "spacing2" => "Шаг Y",
        "count" => "Количество",
        "count2" => "Ряды",
        "factor" => "Масштаб",
        "distance" => "Расстояние",
        "distance2" => "Отступ 2",
        "text_height" => "Высота",
        "chord" => "Хорда",
        "face_x" => "X грани",
        "face_y" => "Y грани",
        "face_z" => "Z грани",
        "range0" => "Начало t",
        "range1" => "Конец t",
        "level" => "По нормали",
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
    pub(super) fn editing_expression(&self) -> bool {
        self.entry.caret.is_some()
    }
    #[cfg(test)]
    pub(super) fn size_handles(&self) -> Vec<Pos2> {
        self.entry.handles.iter().map(|h| h.at).collect()
    }
    #[cfg(test)]
    pub(super) fn size_drag(&self, i: usize) -> (Vec2, f64, bool) {
        let h = self.entry.handles[i];
        (h.axis, h.step, h.embedded)
    }
    pub(super) fn fields(&self) -> &'static [&'static str] {
        // Dimension boxes and arrows must not cover an axis or the origin
        // while the user is explicitly choosing a new reference.
        if self.pattern.picking_direction.is_some() || self.pattern.picking_center {
            return &[];
        }
        match (self.tool.as_str(), self.xy.len()) {
            ("equation_curve" | "equation_curve.edit", _) => &["range0", "range1"],
            ("project_to_surface" | "isoparametric_curve", _) => &["face_x", "face_y", "face_z"],
            ("include_3d" | "project" | "intersect", _)
                if matches!(self.forms.reference, 1..=3) =>
            {
                &["face_x", "face_y", "face_z"]
            }
            ("@intersect", _) => &["level"],
            ("point", 0) => &["x", "y"],
            ("paste", _) => &["cx", "cy"],
            ("text", _) => &["text_height", "turn", "x", "y"],
            (
                "point3d" | "line3d" | "arc3d" | "spline3d" | "spline3d.control_point" | "brush_3d",
                _,
            ) => &["x", "y", "z"],
            (
                "trim.path"
                | "spline.fit_point"
                | "spline.control_point"
                | "spline.control_point_5"
                | "spline.control_knots"
                | "spline.fit_tolerance",
                n,
            ) if n > 0 => &["segment", "bearing"],
            ("arc.three_point" | "circle.three_point" | "slot.arc_three_point" | "conic", 1) => {
                &["segment", "bearing"]
            }
            ("slot.arc_three_point", 2) => &["radius", "sweep"],
            ("arc.tangent", 0) if !self.waiting_for_reference() => &["chord", "bearing"],
            ("circle.three_tangent", 0) if !self.waiting_for_reference() => &["x", "y"],
            ("construction_line", 1) => &["segment", "bearing"],
            (
                "construction_line.tangent_at"
                | "construction_line.tangent_external"
                | "construction_line.tangent_two"
                | "construction_line.bisector",
                0,
            ) if !self.waiting_for_reference() => &["x", "y"],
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
            ("conic", 2) => &["rho", "x", "y"],
            ("circle.two_tangent", 0) if self.picks.len() >= 2 => &["tangent_radius"],
            ("construction_line.horizontal", 0) => &["guide_length", "along", "offset"],
            ("construction_line.vertical", 0) => &["guide_length", "offset", "along"],
            ("construction_line.angle", 0) => &["guide_angle", "guide_length"],
            ("construction_line.parallel", 0) if !self.picks.is_empty() => {
                &["guide_length", "offset"]
            }
            ("construction_line.perpendicular", 0) if !self.picks.is_empty() => &["guide_length"],
            ("pattern.circular", _)
                if (!self.picks.is_empty() && self.pattern.center.is_some())
                    || !self.pattern_edit.is_empty() =>
            {
                if self.pattern.partial {
                    &["count", "turn"]
                } else {
                    &["count"]
                }
            }
            ("pattern.rectangular", _)
                if !self.picks.is_empty() || !self.pattern_edit.is_empty() =>
            {
                &["spacing", "spacing2", "count", "count2"]
            }
            (k, _) if !self.picks.is_empty() => match k {
                "point.divide" => &["count"],
                "move_point" | "spline.insert_point" => &["cx", "cy"],
                "scale" => &["factor", "cx", "cy"],
                _ if self.has_modify_dialog() && self.edit_ready() => self.edit_fields(),
                "dimension" if !self.driven && !self.axis_only() => &["size"],
                _ => &[],
            },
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
        self.entry.handles.clear();
        self.entry.gizmo = None;
        self.entry.drag = None;
        self.entry.extra.remove("segment");
        self.entry.extra.remove("bearing");
        if spatial(&self.tool) {
            for key in ["x", "y", "z"] {
                self.entry.extra.remove(key);
            }
        }
        self.entry.error.clear();
    }
    pub(super) fn expression(&self, k: &str) -> &str {
        if let Some(i) = roles(&self.tool).iter().position(|v| *v == k) {
            &self.dims[i]
        } else {
            self.entry.extra.get(k).map_or("", String::as_str)
        }
    }
    pub(super) fn set_expression(&mut self, k: &str, s: String) {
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
    pub(super) fn enter_size(&mut self, b: &mut Book) {
        let n = needed(&self.tool);
        if self.tool == "@intersect" {
            match self.number("level") {
                Err(e) => self.entry.error = e.to_string(),
                Ok(Some(v)) if (self.level - v).abs() > 1e-8 => {
                    self.level = v;
                    self.reset_fields();
                    self.reset_projection_preview();
                }
                _ => self.confirm_projection(b),
            }
            return;
        }
        if n == 0 || (n == usize::MAX && !self.stage_has_input() && self.xy.len() >= 2) {
            self.apply(b);
            return;
        }
        if spatial(&self.tool) {
            match self.sized_world(self.entry.world.unwrap_or([0., 0., self.level])) {
                Ok(xyz) => self.point_xyz(b, xyz),
                Err(e) => self.entry.error = e.to_string(),
            }
            return;
        }
        let Some(p) = self
            .entry
            .raw
            .or_else(|| self.xy.last().copied())
            .or_else(|| self.stage_has_input().then_some([0.; 2]))
        else {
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
                                    && self.continuation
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
                                if s.is_empty()
                                    && self.entry.caret.is_none()
                                    && (k == Key::Backspace || needed(&self.tool) == 0)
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

    pub(super) fn draw_fields(
        &mut self,
        ui: &Ui,
        paint: &Painter,
        bounds: Rect,
        o: Pos2,
        z: f32,
        used: &mut Vec<Rect>,
        panel: Option<Rect>,
    ) {
        let fields = self.fields();
        self.entry.boxes.clear();
        self.entry.handles.clear();
        self.entry.gizmo = None;
        if fields.is_empty() || bounds.width() < 82. || bounds.height() < 90. {
            return;
        }
        let usable = Rect::from_min_max(
            bounds.min + vec2(4., 32.),
            bounds.max - vec2(4., if bounds.height() > 200. { 58. } else { 30. }),
        );
        let size = vec2(
            usable
                .width()
                .min(if bounds.width() < 460. { 106. } else { 125. }),
            35.,
        );
        let clamp = |p: Pos2| {
            Rect::from_min_size(
                (p - size * 0.5).min(usable.max - size).max(usable.min),
                size,
            )
        };
        let mut error = self.entry.error.clone();
        let mut targets = Vec::new();
        let occupied = used.len();
        self.entry.gizmo = self.movement_gizmo(paint, usable, panel, o, z);
        if bounds.width() > 235. {
            used.push(Rect::from_min_size(
                bounds.right_bottom() - vec2(60., 238.),
                vec2(60., 238.),
            ));
        }
        if let Some(raw) = self.entry.raw {
            for xy in [raw, self.sized_point(raw).unwrap_or(raw)] {
                used.push(Rect::from_center_size(
                    o + vec2(xy[0] as f32, -xy[1] as f32) * z,
                    Vec2::splat(18.),
                ));
            }
        }
        for (i, key) in fields.iter().copied().enumerate() {
            let focus = i == self.entry.active;
            let col = if focus {
                ui.colors().accent
            } else {
                Color32::from_rgb(90, 115, 146)
            };
            let (target, handle) = if let Some(g) = self.entry.gizmo {
                g.guide(i, self.initial_size(key), z)
            } else {
                self.draw_guide(paint, bounds, o, z, key, i, col)
            };
            targets.push(target);
            self.entry.handles.push(handle);
            if !handle.embedded {
                let keepout = if self.is_profile_edit() { 40. } else { 18. };
                used.push(Rect::from_center_size(handle.at, Vec2::splat(keepout)));
                if let Some(at) = handle.other {
                    used.push(Rect::from_center_size(at, Vec2::splat(keepout)));
                }
            }
        }
        for (i, key) in fields.iter().copied().enumerate() {
            let target = targets[i];
            let rect = if let Some(g) = self.entry.gizmo {
                g.input(i)
            } else {
                display::place_dimension(clamp(target), usable, used)
            };
            let handle = &mut self.entry.handles[i];
            if self.entry.gizmo.is_none()
                && (!usable.contains(handle.at)
                    || handle.embedded
                    || rect.expand(7.).contains(handle.at))
            {
                handle.at = rect.left_center() + vec2(10., 0.);
                handle.axis = Vec2::X;
                handle.other = None;
            }
            if !rect.expand(10.).contains(target) && bounds.contains(target) {
                paint.line_segment([target, rect.clamp(target)], Stroke::new(0.9, ui.colors().muted));
            }
            used.push(rect.expand(2.));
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
                ui.colors().error
            } else if focus {
                ui.colors().accent
            } else if locked {
                ui.colors().accent
            } else {
                ui.colors().muted
            };
            let fill = if focus {
                ui.colors().pair(Color32::from_rgb(233, 244, 255), ui.colors().active)
            } else {
                ui.colors().panel
            };
            paint.rect(
                rect,
                5.,
                fill,
                Stroke::new(if focus { 1.8 } else { 1. }, col),
                StrokeKind::Inside,
            );
            let handle = self.entry.handles[i];
            let mut inside = rect.shrink2(vec2(7., 1.));
            let on_control = ui
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|p| p.distance(handle.at) < 8.);
            if rect.contains(handle.at) {
                inside.min.x += 13.;
                guides::arrow(paint, handle.at + vec2(5., 0.), Vec2::X, col);
            }
            if !self.has_modify_dialog() && (on_control || self.entry.drag.is_some() && focus) {
                paint.circle_stroke(handle.at, 6., Stroke::new(1.6, ui.colors().accent));
            }
            if let Some(at) = handle.other
                && ui
                    .ctx()
                    .pointer_hover_pos()
                    .is_some_and(|p| p.distance(at) < 8.)
            {
                paint.circle_stroke(at, 6., Stroke::new(1.6, ui.colors().accent));
            }
            let p = paint.with_clip_rect(inside.intersect(bounds));
            let label = match key {
                "distance" if self.is_profile_edit() && fields.contains(&"distance2") => {
                    "Длина 1, мм"
                }
                "distance2" if self.is_profile_edit() => "Длина 2, мм",
                "distance" if self.is_profile_edit() => "Расстояние, мм",
                "turn" if self.has_modify_dialog() => "Угол, °",
                "dx" if rect.width() < 90. => "ΔX, мм",
                "dy" if rect.width() < 90. => "ΔY, мм",
                "dx" => "Сдвиг X, мм",
                "dy" => "Сдвиг Y, мм",
                "radius" if self.tool == "fillet" => "Радиус, мм",
                "spacing" if self.pattern.extent => "Длина 1, мм",
                "spacing2" if self.pattern.extent => "Длина 2, мм",
                "spacing" => "Шаг 1, мм",
                "spacing2" => "Шаг 2, мм",
                "count" if self.tool == "pattern.rectangular" => "Количество 1",
                "count2" => "Количество 2",
                _ => name(key),
            };
            let title = format!("{}{}", label, if locked { " •" } else { "" });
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
                paint.layout_no_wrap(display, font.clone(), if locked { ui.colors().ink } else { ui.colors().muted });
            let caret = self.entry.caret.filter(|n| text.is_char_boundary(*n));
            let dx = caret.map(|n| {
                paint
                    .layout_no_wrap(text[..n].to_owned(), font, ui.colors().ink)
                    .size()
                    .x
            });
            let shift = (dx.unwrap_or(0.) - inside.width() + 3.).max(0.);
            let start = inside.left_bottom() - vec2(shift, galley.size().y);
            if focus && caret.is_none() {
                p.rect_filled(
                    Rect::from_min_size(start, galley.size()),
                    2.,
                    ui.colors().pair(Color32::from_rgb(183, 218, 255), ui.colors().border),
                );
            }
            p.galley(start, galley, ui.colors().ink);
            if focus && let Some(dx) = dx {
                p.vline(start.x + dx, start.y..=inside.bottom(), (1., ui.colors().accent));
            }
        }
        let (hint, color) = if error.is_empty() {
            (
                if bounds.width() < 560. {
                    "Tab / Shift+Tab · Enter · Shift — удержать · Esc"
                } else {
                    "Tab / Shift+Tab · Enter — принять · Shift — удержать стрелки · Esc — отменить"
                }
                .into(),
                ui.colors().muted,
            )
        } else {
            (error, ui.colors().error)
        };
        let line = paint.layout(
            hint,
            FontId::proportional(12.),
            color,
            (bounds.width() - 84.).max(20.),
        );
        used.truncate(occupied);
        let start = pos2(
            (bounds.center().x - line.size().x / 2.)
                .min(bounds.right() - 64. - line.size().x)
                .max(bounds.left() + 4.),
            bounds.bottom()
                - line.size().y
                - if bounds.width() < line.size().x + 400. {
                    27.
                } else {
                    5.
                },
        );
        paint.rect_filled(
            Rect::from_min_size(start, line.size()).expand(2.),
            3.,
            ui.colors().panel,
        );
        paint.galley(start, line, color);
    }
}
