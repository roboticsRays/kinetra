//! Selection belongs to the current tool. Only confirmed commands enter the sketch journal.
use super::*;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Mirror {
    pub(super) axis: Option<String>,
    pub(super) picking_axis: bool,
}

pub(super) struct EdgeClick {
    id: String,
    pos: Pos2,
    time: f64,
    pending: Option<SingleClick>,
}

pub(super) enum SingleClick {
    Modify,
    Constraint,
    Point(Pt, Option<String>, bool),
}

impl Scene {
    /// Pick one ring, never the outer boundary and all the holes together.
    /// On a shared edge prefer the side of the cursor, then the smaller region.
    pub(super) fn contour(&self, id: &str, at: Pt) -> Vec<String> {
        let q = cad_values::Vec2::new(at[0], at[1]);
        let visible: HashSet<_> = self.lines.iter().map(|l| l.id.as_str()).collect();
        let best = self
            .profiles
            .iter()
            .flat_map(|profile| {
                std::iter::once(&profile.outer_curves)
                    .chain(&profile.hole_curves)
                    .filter(|ring| {
                        ring.iter().any(|key| key == id)
                            && ring.iter().all(|key| visible.contains(key.as_str()))
                    })
                    .map(move |ring| (profile.contains(q), profile.area.abs(), ring))
            })
            .min_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.total_cmp(&b.1)));
        if let Some((_, _, ring)) = best {
            let mut seen = HashSet::from([id]);
            return std::iter::once(id.to_owned())
                .chain(ring.iter().filter(|s| seen.insert(s.as_str())).cloned())
                .collect();
        }
        // Construction geometry does not generate profiles. Find a return path
        // between the ends of the picked curve. Never include a dangling branch.
        self.closed_path(id).unwrap_or_else(|| vec![id.to_owned()])
    }

    fn closed_path(&self, id: &str) -> Option<Vec<String>> {
        let seed = self
            .lines
            .iter()
            .find(|line| line.id == id && !line.infinite)?;
        type Node = (i64, i64);
        let node = |p: &Pt| -> Node { ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64) };
        let start = node(seed.path.first()?);
        let end = node(seed.path.last()?);
        if start == end {
            return Some(vec![id.into()]);
        }
        let mut graph: HashMap<Node, Vec<(Node, &str)>> = HashMap::new();
        for line in &self.lines {
            if line.id == id || line.infinite || line.guide != seed.guide || line.path.len() < 2 {
                continue;
            }
            let a = node(&line.path[0]);
            let b = node(line.path.last()?);
            if a != b {
                graph.entry(a).or_default().push((b, &line.id));
                graph.entry(b).or_default().push((a, &line.id));
            }
        }
        let mut queue = VecDeque::from([start]);
        let mut prev = HashMap::from([(start, (start, id))]);
        while let Some(p) = queue.pop_front() {
            if p == end {
                let mut path = vec![id.to_owned()];
                let mut current = end;
                while current != start {
                    let &(parent, edge) = prev.get(&current)?;
                    path.push(edge.to_string());
                    current = parent;
                }
                return Some(path);
            }
            for &(next, edge) in graph.get(&p).into_iter().flatten() {
                if let std::collections::hash_map::Entry::Vacant(slot) = prev.entry(next) {
                    slot.insert((p, edge));
                    queue.push_back(next);
                }
            }
        }
        None
    }
}

impl Studio2 {
    pub(super) fn clear_selection_state(&mut self) {
        self.mirror = Default::default();
        self.pattern = Default::default();
        self.move_pivot = None;
        self.picking_pivot = false;
        self.last_edge = None;
    }

    pub(super) fn mirror_object(&self, id: &str) -> bool {
        self.scene.lines.iter().any(|l| l.id == id)
            || id != "origin" && self.scene.points.iter().any(|p| p.0 == id)
    }

    pub(super) fn prepare_objects(&mut self) {
        // Consume datum preselection separately. It must never become part
        // of the geometry copied by a mirror or a pattern.
        for id in std::mem::take(&mut self.picks) {
            if !self.pick_transform_reference(&id) && self.mirror_object(&id) {
                self.picks.push(id);
            }
        }
        match self.tool.as_str() {
            "mirror" => {
                self.mirror.picking_axis = self.mirror.axis.is_none() && !self.picks.is_empty()
            }
            "pattern.circular" => {
                self.pattern.picking_center =
                    self.pattern.center.is_none() && !self.picks.is_empty();
            }
            _ => (),
        }
    }

    // A datum has exactly one role in these tools. A click on a free part
    // of an axis can therefore fill its field even in object selection mode.
    pub(super) fn pick_transform_reference(&mut self, id: &str) -> bool {
        match self.tool.as_str() {
            "mirror" if axes::is_axis(id) => {
                let picking = self.mirror.picking_axis;
                self.pick_axis(id);
                self.mirror.picking_axis &= picking;
            }
            "pattern.rectangular" if axes::is_axis(id) => self.pick_pattern_axis(id),
            "pattern.circular" if id == "origin" => self.pick_center(Some("origin"), [0.; 2]),
            _ => return false,
        }
        true
    }

    pub(super) fn transform_candidates(&self, hits: &mut Vec<String>, raw: Pt, tol: f64) {
        if self.tool == "pattern.circular" {
            if dist(raw, [0.; 2]) <= tol
                && (!self.sketch_axes_hidden || hits.iter().any(|id| id == "origin"))
            {
                hits.retain(|id| id != "origin");
                hits.insert(0, "origin".into());
            }
            return;
        }
        let picking = self.mirror.picking_axis || self.pattern.picking_direction.is_some();
        if picking {
            hits.retain(|id| self.straight_axis(id));
        }
        if let Some(axis) = self.nearest_axis(raw, tol) {
            // Preserve ordinary edge and contour selection at crossings.
            if picking
                && hits
                    .first()
                    .and_then(|id| self.scene.lines.iter().find(|l| &l.id == id))
                    .is_some_and(|l| dist(raw, axes::project(axis, raw)) < l.distance(raw))
            {
                hits.insert(0, axis.into());
            } else {
                hits.push(axis.into());
            }
        }
    }

    pub(super) fn straight_axis(&self, id: &str) -> bool {
        if matches!(id, "x" | "y") {
            return true;
        }
        let Some(s) = self.session.as_ref() else {
            return false;
        };
        let state = s.model.state();
        let Some(ss) = s.active_sketch.and_then(|key| state.sketch(key)) else {
            return false;
        };
        ss.sketch
            .curve_index(id)
            .and_then(|i| ss.sketch.curves.get(i))
            .is_some_and(|c| matches!(c.kind, sketch::CurveKind::Line { .. }))
    }

    pub(super) fn pick_axis(&mut self, id: &str) {
        self.last_edge = None;
        if !self.straight_axis(id) {
            self.report = "Осью может быть только прямая линия или координатная ось".into();
            return;
        }
        self.picks.retain(|s| s != id);
        self.mirror.axis = Some(id.into());
        self.mirror.picking_axis = !self.picks.is_empty();
        self.report.clear();
        self.change_preview = None;
    }

    pub(super) fn mirror_args(&self) -> Result<V> {
        if self.picks.is_empty() {
            return Err("Выберите объекты для отражения".into());
        }
        let axis = self.mirror.axis.as_deref().ok_or("Выберите ось зеркала")?;
        if !self.straight_axis(axis) || self.picks.iter().any(|id| id == axis) {
            return Err("Укажите отдельную прямую как ось зеркала".into());
        }
        Ok(json!({"entities":self.picks,"line":axis}))
    }

    pub(super) fn mirror_field(&mut self, axis: bool, clear: bool) {
        if clear {
            if axis {
                self.mirror.axis = None;
            } else {
                self.picks.clear();
            }
            self.change_preview = None;
        }
        self.last_edge = None;
        self.mirror.picking_axis = axis;
        self.report.clear();
    }

    // None = unchanged, Some(false) = activate, Some(true) = clear and activate.
    pub(super) fn pick_field(
        ui: &mut Ui,
        title: &str,
        value: Option<String>,
        active: bool,
    ) -> Option<bool> {
        let mut action = None;
        let wide = ui.available_width() >= 227.;
        if !wide && ui.add(Label::new(title).sense(Sense::click())).clicked() {
            action = Some(false);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if wide
                && ui
                    .add_sized([100., 28.], Label::new(title).sense(Sense::click()))
                    .clicked()
            {
                action = Some(false);
            }
            let width = (ui.available_width() - 30.).max(60.);
            let name = value.as_deref().unwrap_or("Выбрать");
            let mut button =
                Button::new(RichText::new(name).color(if active { ui.colors().accent } else { ui.colors().ink })).truncate();
            if active {
                button = button.fill(ui.colors().active).stroke(Stroke::new(1.4, ui.colors().accent));
            }
            if ui
                .add_sized([width, 29.], button)
                .on_hover_text(format!("{title} · выбрать на эскизе"))
                .clicked()
            {
                action = Some(false);
            }
            if ui
                .add_enabled(value.is_some(), Button::new("×").min_size(vec2(25., 26.)))
                .on_hover_text(format!("{title} · очистить"))
                .clicked()
            {
                action = Some(true);
            }
        });
        ui.add_space(2.);
        action
    }

    pub(super) fn mirror_panel(&mut self, ui: &mut Ui, book: &mut Book, labels: (&str, &str)) {
        let axis_name = |id: &str| match id {
            "x" => format!("Ось {}", labels.0),
            "y" => format!("Ось {}", labels.1),
            _ => id.to_string(),
        };
        let axis = self.mirror.axis.as_deref().map(axis_name);
        let objects = (!self.picks.is_empty()).then(|| format!("Выбрано {}", self.picks.len()));
        for (is_axis, title, value) in [(false, "Объекты", objects), (true, "Ось зеркала", axis)]
        {
            if let Some(clear) =
                Self::pick_field(ui, title, value, self.mirror.picking_axis == is_axis)
            {
                self.mirror_field(is_axis, clear);
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Оси эскиза");
            for id in ["x", "y"] {
                if ui
                    .selectable_label(self.mirror.axis.as_deref() == Some(id), axis_name(id))
                    .clicked()
                {
                    self.pick_transform_reference(id);
                }
            }
        });
        ui.separator();
        if !self.report.is_empty() {
            ui.colored_label(
                ui.colors().warning,
                diagnostics::message(&self.report),
            );
        } else if self.mirror.axis.is_some() && !self.picks.is_empty() {
            ui.label("Enter — отразить выбранные объекты.");
        } else if self.mirror.picking_axis {
            ui.label("Укажите прямую или координатную ось.");
        } else {
            ui.label("Щелчок — одно ребро. Двойной щелчок — замкнутый контур.");
        }
        ui.add_space(6.);
        ui.horizontal(|ui| {
            let ok = !self.picks.is_empty() && self.mirror.axis.is_some();
            if ui
                .add_enabled(ok, Button::new("ОК").min_size(vec2(70., 30.)))
                .on_hover_text("Применить (Enter)")
                .clicked()
            {
                self.apply(book);
            }
            if ui.add_sized([86., 30.], Button::new("Отмена")).clicked() {
                self.choose("@select");
                self.picks.clear();
            }
        });
    }

    pub(super) fn pending_edge_click(&self, ctx: &Context, pos: Pos2) -> bool {
        let Some(p) = &self.last_edge else {
            return false;
        };
        let elapsed = ctx.input(|i| i.time) - p.time;
        ctx.options(|o| {
            elapsed <= o.input_options.max_double_click_delay
                && pos.distance(p.pos) <= o.input_options.max_click_dist
        })
    }

    // egui counts successive clicks on the entire canvas. Also match the edge
    // and screen position so two fast clicks on different edges stay separate.
    pub(super) fn repeat_edge(&mut self, ctx: &Context, hit: Option<&str>, pos: Pos2) -> bool {
        let nearby = self.pending_edge_click(ctx, pos);
        let previous = self.last_edge.take();
        let Some(id) = hit.filter(|id| self.scene.lines.iter().any(|l| l.id == *id)) else {
            return false;
        };
        let now = ctx.input(|i| i.time);
        if nearby && previous.is_some_and(|p| p.id == id) {
            return true;
        }
        self.last_edge = Some(EdgeClick {
            id: id.into(),
            pos,
            time: now,
            pending: None,
        });
        false
    }

    // Selection feedback is immediate. Delay destructive actions on a loop
    // until the click cannot be the first half of a double click anymore.
    pub(super) fn defer_single(&mut self, ctx: &Context, at: Pt, action: SingleClick) -> bool {
        let Some(edge) = &mut self.last_edge else {
            return false;
        };
        if self.scene.contour(&edge.id, at).len() < 2 {
            return false;
        }
        edge.pending = Some(action);
        let delay = ctx.options(|o| o.input_options.max_double_click_delay);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(delay));
        true
    }

    pub(super) fn commit_single(&mut self, ctx: &Context, b: &mut Book, force: bool) -> bool {
        let Some(edge) = self.last_edge.as_ref().filter(|e| e.pending.is_some()) else {
            return false;
        };
        let (delay, distance) = ctx.options(|o| {
            (
                o.input_options.max_double_click_delay,
                o.input_options.max_click_dist,
            )
        });
        let remaining = ctx.input(|i| edge.time + delay - i.time);
        if !force
            && remaining >= 0.
            && !ctx.input(|i| {
                i.pointer
                    .interact_pos()
                    .is_some_and(|p| p.distance(edge.pos) > distance)
            })
        {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining + 0.001));
            return false;
        }
        match self.last_edge.take().and_then(|e| e.pending) {
            Some(SingleClick::Modify) => self.apply(b),
            Some(SingleClick::Constraint) => {
                self.palette.pending = true;
                self.check_constraint(b);
            }
            Some(SingleClick::Point(p, reference, bypass)) => {
                self.bypass_infer = bypass;
                self.point_ref(b, p, reference);
                self.bypass_infer = false;
            }
            None => return false,
        }
        true
    }

    pub(super) fn select_contour(&mut self, id: &str, at: Pt, add: bool) {
        let ring = self.scene.contour(id, at);
        if (self.tool == "@select" || self.is_profile_edit()) && !add || self.feedback.duplicate {
            self.picks.clear();
        }
        self.feedback.duplicate = false;
        self.report.clear();
        self.change_preview = None;
        self.palette.pending = false;
        let mut selected: HashSet<String> = self.picks.iter().cloned().collect();
        for key in ring {
            if self.mirror.axis.as_ref() != Some(&key) && selected.insert(key.clone()) {
                self.picks.push(key);
            }
        }
    }
}
