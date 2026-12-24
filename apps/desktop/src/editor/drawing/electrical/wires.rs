use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Handle {
    Segment(usize),
    Bend(usize),
}

#[derive(Clone, PartialEq)]
pub(super) struct Pick {
    key: String,
    handle: Handle,
    at: Pt,
}

#[derive(Default)]
pub(super) struct WireEdit {
    pub(super) selected: Option<Pick>,
    pub(super) drag: Option<Pos2>,
}

fn distance(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Wire {
    fn nearest(&self, p: Pt, tolerance: f64) -> Option<Pick> {
        let mut best = None;
        let mut limit = tolerance;
        for (i, &at) in self
            .points
            .iter()
            .enumerate()
            .skip(1)
            .take(self.points.len().saturating_sub(2))
        {
            let d = distance(p, at);
            if d <= limit {
                best = Some(Handle::Bend(i));
                limit = d;
            }
        }
        if let Some(Handle::Bend(i)) = best {
            return Some(Pick {
                key: self.key.clone(),
                handle: Handle::Bend(i),
                at: self.points[i],
            });
        }
        let mut projection = p;
        for (i, w) in self.points.windows(2).enumerate() {
            let [a, b] = [w[0], w[1]];
            let at = std::array::from_fn(|j| p[j].clamp(a[j].min(b[j]), a[j].max(b[j])));
            let d = distance(p, at);
            if d <= limit {
                best = Some(Handle::Segment(i));
                projection = at;
                limit = d;
            }
        }
        best.map(|handle| Pick {
            key: self.key.clone(),
            handle,
            at: projection,
        })
    }

    fn highlight(&self, ui: &Ui, rect: Rect, scale: f32, handle: Handle, color: Color32) {
        let painter = ui.painter_at(rect);
        let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * scale;
        for (i, w) in self.points.windows(2).enumerate() {
            let width = if handle == Handle::Segment(i) {
                3.5
            } else {
                1.8
            };
            painter.line_segment([pos(w[0]), pos(w[1])], Stroke::new(width, color));
        }
        for (i, &p) in self
            .points
            .iter()
            .enumerate()
            .skip(1)
            .take(self.points.len().saturating_sub(2))
        {
            let selected = handle == Handle::Bend(i);
            painter.circle(
                pos(p),
                if selected { 4.5 } else { 3.5 },
                if selected { color } else { Color32::WHITE },
                Stroke::new(1.6, color),
            );
        }
    }

    fn normal(&self, i: usize) -> usize {
        usize::from(self.points[i][1] == self.points[i + 1][1])
    }
    // Move both ends of a segment together. Keep the two contacts (or
    // branch junction and contact) fixed, adding a return leg at each end.
    fn moved(&self, pick: &Pick, mut delta: Pt) -> Option<(Vec<Pt>, Pt)> {
        let mut points = self.points.clone();
        let mut at = pick.at;
        match pick.handle {
            Handle::Segment(i) => {
                let k = self.normal(i);
                if delta[k] == 0. {
                    return None;
                }
                delta[1 - k] = 0.;
                for p in &mut points[i..=i + 1] {
                    p[k] += delta[k];
                }
                if i == 0 {
                    points.insert(0, self.points[0]);
                }
                if i + 2 == self.points.len() {
                    points.push(self.points[i + 1]);
                }
            }
            Handle::Bend(i) => {
                if delta == [0., 0.] {
                    return None;
                }
                for k in 0..2 {
                    points[i][k] += delta[k];
                }
            }
        }
        for k in 0..2 {
            at[k] += delta[k];
        }
        Some((points, at))
    }
}

impl Pick {
    fn wire<'a>(&self, d: &'a Diagram) -> Option<&'a Wire> {
        let wire = d.wires.iter().find(|w| w.key == self.key)?;
        let i = match self.handle {
            Handle::Segment(i) | Handle::Bend(i) => i,
        };
        (i + 1 < wire.points.len()).then_some(wire)
    }
}

impl WireEdit {
    pub(super) fn pick(&self, d: &Diagram, p: Pt, tol: f64) -> Option<Pick> {
        d.wires
            .iter()
            .filter_map(|w| w.nearest(p, tol))
            .min_by_key(|pick| {
                (
                    matches!(pick.handle, Handle::Segment(_)),
                    (distance(p, pick.at) * 10.).round() as u32,
                    self.selected.as_ref().is_none_or(|v| v.key != pick.key),
                )
            })
    }

    // Only the inside points are persistent. The router owns the ends
    // and recomputes them after a move, rotation or topology change.
    fn update(
        &mut self,
        d: &Diagram,
        c: &mut Settings,
        mut points: Vec<Pt>,
        at: Pt,
        commit: bool,
    ) -> Result<(Sheet, Option<(Wire, Pick)>)> {
        let key = &self.selected.as_ref().ok_or("Выберите соединение")?.key;
        let mut layout = d.layout(c);
        for p in &mut points {
            *p = p.map(routing::precise);
        }
        points.dedup();
        if points.len() <= 2 {
            layout.routes.remove(key);
        } else {
            layout
                .routes
                .insert(key.clone(), points[1..points.len() - 1].to_vec());
        }
        let (sheet, _, wires) = d.render(c, &layout)?;
        let active = wires
            .into_iter()
            .find(|w| w.key == *key)
            .and_then(|w| w.nearest(at, 0.01).map(|p| (w, p)));
        if commit {
            d.save(c, layout);
            self.selected = active.as_ref().map(|(_, pick)| pick.clone());
            self.drag = None;
        }
        Ok((sheet, active))
    }

    fn edit_point(
        &mut self,
        d: &Diagram,
        c: &mut Settings,
        midpoint: bool,
        problem: &mut Option<String>,
    ) {
        let Some(pick) = self.selected.as_ref() else {
            return;
        };
        let Some(w) = pick.wire(d) else { return };
        let mut points = w.points.clone();
        let mut at = pick.at;
        match pick.handle {
            Handle::Segment(i) => {
                if midpoint {
                    at = std::array::from_fn(|k| (points[i][k] + points[i + 1][k]) * 0.5);
                }
                points.insert(i + 1, at);
            }
            Handle::Bend(i) => {
                // Removing a guide must also free any automatic elbows
                // the router needed to reach it.
                if let Some(guides) = c
                    .circuit_layouts
                    .get(&d.name)
                    .and_then(|l| l.routes.get(&w.key))
                    && guides.contains(&points[i])
                {
                    let removed = points[i];
                    points = std::iter::once(points[0])
                        .chain(guides.iter().copied().filter(|p| *p != removed))
                        .chain(points.last().copied())
                        .collect();
                } else {
                    points.remove(i);
                }
            }
        }
        *problem = self
            .update(d, c, points, at, true)
            .err()
            .map(|e| e.to_string());
    }

    pub(super) fn panel(
        &mut self,
        ui: &mut Ui,
        d: &Diagram,
        c: &mut Settings,
        problem: &mut Option<String>,
    ) {
        let Some(pick) = self.selected.as_ref() else {
            return;
        };
        let Some(w) = pick.wire(d) else { return };
        ui.separator();
        let title = match pick.handle {
            Handle::Segment(i) => {
                ui.strong("Участок соединения");
                ui.small(format!(
                    "Длина  {} мм",
                    fmt(distance(w.points[i], w.points[i + 1]))
                ));
                "Точка в середине"
            }
            Handle::Bend(_) => {
                ui.strong("Точка изгиба");
                ui.small(format!(
                    "X {} мм    Y {} мм",
                    fmt(pick.at[0]),
                    fmt(pick.at[1])
                ));
                "Удалить точку"
            }
        };
        if ui.button(title).clicked() {
            self.edit_point(d, c, true, problem);
        }
        if ui
            .add_enabled(
                d.layout(c).routes.contains_key(&w.key),
                eframe::egui::Button::new("Автомаршрут ветви"),
            )
            .clicked()
        {
            *problem = self
                .update(d, c, vec![], w.points[0], true)
                .err()
                .map(|e| e.to_string());
        }
    }

    pub(super) fn interact(
        &mut self,
        ui: &Ui,
        d: &Diagram,
        c: &mut Settings,
        response: &Response,
        hovered: Option<Pick>,
        step: f64,
        problem: &mut Option<String>,
    ) {
        let rect = response.rect;
        let scale = rect.width() / d.size[0] as f32;
        if let Some(from) = self.drag {
            let commit = response.drag_stopped_by(PointerButton::Primary);
            if commit || !ui.input(|i| i.pointer.primary_down()) {
                self.drag = None;
            }
            if let Some(pick) = self.selected.clone()
                && let Some(w) = pick.wire(d)
                && let Some(cursor) = ui.input(|i| i.pointer.latest_pos())
            {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                let travel = (cursor - from) / scale;
                let delta = [travel.x, travel.y].map(|v| (f64::from(v) / step).round() * step);
                *problem = None;
                if let Some((points, at)) = w.moved(&pick, delta) {
                    let proposed = Wire {
                        key: w.key.clone(),
                        points,
                    };
                    match self.update(d, c, proposed.points.clone(), at, commit) {
                        Ok((sheet, active)) => {
                            sheet.paint_paper(ui, rect);
                            if let Some((wire, p)) = active {
                                wire.highlight(ui, rect, scale, p.handle, ui.colors().accent);
                            }
                        }
                        Err(e) => {
                            *problem = Some(e.to_string());
                            proposed.highlight(ui, rect, scale, pick.handle, ui.colors().error);
                        }
                    }
                    ui.ctx().request_repaint();
                    return;
                }
            }
        }

        if let Some(pick) = &hovered
            && let Some(w) = pick.wire(d)
        {
            let icon = match pick.handle {
                Handle::Segment(i) if w.normal(i) == 1 => CursorIcon::ResizeVertical,
                Handle::Segment(_) => CursorIcon::ResizeHorizontal,
                Handle::Bend(_) => CursorIcon::Grab,
            };
            ui.ctx().set_cursor_icon(icon);
            w.highlight(ui, rect, scale, pick.handle, ui.colors().accent);
            if matches!(pick.handle, Handle::Segment(_))
                && (response.double_clicked()
                    || response.clicked_by(PointerButton::Primary)
                        && ui.input(|i| i.modifiers.command))
            {
                self.edit_point(d, c, false, problem);
                return;
            }
        }
        if let Some(pick) = &self.selected
            && let Some(w) = pick.wire(d)
        {
            if hovered.as_ref().is_none_or(|h| h.key != pick.key) {
                w.highlight(ui, rect, scale, pick.handle, ui.colors().accent);
            }
            if self.drag.is_none()
                && matches!(pick.handle, Handle::Bend(_))
                && super::editing::shortcuts(ui)
                && ui.input(|i| i.key_pressed(Key::Delete))
            {
                self.edit_point(d, c, false, problem);
            }
        }
    }
}
