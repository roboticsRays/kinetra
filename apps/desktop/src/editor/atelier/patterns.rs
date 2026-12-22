//! Operand selection and signed dimensions for sketch patterns.
use super::*;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Pattern {
    // An empty reference is a free point at Studio2::at.
    pub(super) center: Option<String>,
    pub(super) picking_center: bool,
    pub(super) directions: [Option<String>; 2],
    pub(super) picking_direction: Option<usize>,
    pub(super) extent: bool,
    pub(super) symmetric: [bool; 2],
    pub(super) partial: bool,
    reverse: bool,
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            center: None,
            picking_center: false,
            directions: [None, None],
            picking_direction: None,
            extent: true,
            symmetric: [false; 2],
            partial: false,
            reverse: false,
        }
    }
}

impl Studio2 {
    pub(super) fn is_pattern(&self) -> bool {
        matches!(
            self.tool.as_str(),
            "pattern.circular" | "pattern.rectangular"
        )
    }

    pub(super) fn pick_center(&mut self, hit: Option<&str>, p: Pt) {
        self.last_edge = None;
        let mut center = String::new();
        let mut at = p;
        if hit == Some("origin") || hit.is_none() && p == [0.; 2] {
            center = "origin".into();
            at = [0.; 2];
        } else if let Some(id) = hit {
            let Some(s) = self.session.as_ref() else {
                return;
            };
            let state = s.model.state();
            let Some(ss) = s.active_sketch.and_then(|k| state.sketch(k)) else {
                return;
            };
            let sk = &ss.sketch;
            let index =
                sk.resolve_point(id)
                    .or_else(|| match sk.curves.get(sk.curve_index(id)?)?.kind {
                        sketch::CurveKind::Circle { c, .. } | sketch::CurveKind::Arc { c, .. } => {
                            Some(c)
                        }
                        _ => None,
                    });
            let Some(point) = index.and_then(|i| sk.points.get(i)) else {
                self.report = "Выберите точку, дугу или окружность".into();
                return;
            };
            at = [point.pos.x, point.pos.y];
            center = point.id.clone();
        }
        if self.tool == "move" {
            self.move_pivot = Some(at);
            self.picking_pivot = false;
        } else {
            self.at = at;
            self.pattern.center = Some(center);
            self.pattern.picking_center = false;
        }
        self.entry.active = 0;
        self.entry.caret = None;
        self.change_preview = None;
        self.report.clear();
    }

    pub(super) fn pick_pattern_axis(&mut self, id: &str) {
        let rows = &self.pattern.directions;
        let i = self
            .pattern
            .picking_direction
            .or_else(|| rows.iter().position(|row| row.as_deref() == Some(id)))
            .or_else(|| rows.iter().position(Option::is_none))
            .unwrap_or(0);
        self.pick_direction(i, id);
    }

    pub(super) fn pick_direction(&mut self, i: usize, id: &str) {
        if i >= 2 || !self.straight_axis(id) {
            self.report = "Укажите прямую или ось эскиза".into();
            return;
        }
        self.last_edge = None;
        if axes::is_axis(id) && self.pattern.directions[1 - i].as_deref() == Some(id) {
            self.pattern.directions.swap(0, 1);
        }
        self.pattern.directions[i] = Some(id.into());
        self.pattern.picking_direction = None;
        self.entry.active = i;
        self.entry.caret = None;
        self.report.clear();
        self.change_preview = None;
    }

    pub(super) fn pattern_dir(&self, i: usize) -> Pt {
        match self.pattern.directions[i].as_deref() {
            Some("x") => [1., 0.],
            Some("y") => [0., 1.],
            Some(id)
                if let Some(line) = self
                    .scene
                    .lines
                    .iter()
                    .find(|l| l.id == id && l.path.len() >= 2) =>
            {
                let (a, b) = (line.path[0], line.path[line.path.len() - 1]);
                let len = dist(a, b).max(1e-10);
                [(b[0] - a[0]) / len, (b[1] - a[1]) / len]
            }
            // With a single coordinate axis, the other row follows the
            // remaining positive axis, regardless of which row was set first.
            _ if i == 0 && self.pattern.directions[1].as_deref() == Some("x") => [0., 1.],
            _ if i == 1 && self.pattern.directions[0].as_deref() == Some("y") => [1., 0.],
            _ if i == 1 => {
                let [x, y] = self.pattern_dir(0);
                [-y, x]
            }
            _ => [1., 0.],
        }
    }

    pub(super) fn pattern_args(&self, v: &mut V) -> Result<()> {
        if self.picks.is_empty() && self.pattern_edit.is_empty() {
            return Err("Выберите объекты массива".into());
        }
        if self.tool == "pattern.circular" {
            match self.pattern.center.as_deref() {
                Some("") => (),
                Some(id) => v["center"] = json!(id),
                None if !self.pattern_edit.is_empty() => {
                    v.as_object_mut().unwrap().remove("center");
                }
                None => return Err("Выберите центр вращения".into()),
            }
            if self.pattern.partial && self.pattern.symmetric[0] {
                v["alignment"] = json!("center");
            }
            v["reversed"] = json!(self.pattern.reverse);
            return Ok(());
        }
        let counts = [self.initial_size("count"), self.initial_size("count2")];
        if !(2.0..=500.0).contains(&(counts[0] * counts[1])) {
            return Err("Массив должен содержать от 2 до 500 элементов".into());
        }
        let [a, b] = self.pattern_dir(0);
        let [c, d] = self.pattern_dir(1);
        if (a * d - b * c).abs() < 1e-7 && counts.iter().all(|n| *n > 1.) {
            return Err("Направления массива должны отличаться".into());
        }
        for i in 0..2 {
            match self.pattern.directions[i].as_deref() {
                Some("x" | "y") => {
                    v[["dir", "dir2"][i]] = json!(self.pattern_dir(i));
                    if !self.pattern_edit.is_empty() {
                        // Override the old pattern's line reference as well as its vector.
                        v[["direction", "direction2"][i]] = V::Null;
                    }
                }
                Some(id) => v[["direction", "direction2"][i]] = json!(id),
                None if self.pattern_edit.is_empty()
                    && self.pattern.directions[1 - i]
                        .as_deref()
                        .is_some_and(axes::is_axis) =>
                {
                    v[["dir", "dir2"][i]] = json!(self.pattern_dir(i));
                }
                None => (),
            }
            if self.pattern.symmetric[i] {
                v[["alignment", "alignment2"][i]] = json!("center");
            }
            let key = ["spacing", "spacing2"][i];
            let length = self.initial_size(key);
            if counts[i] > 1. && length.abs() < 1e-9 {
                return Err("Задайте ненулевое расстояние".into());
            }
            if self.pattern.extent && counts[i] > 1. {
                v[["distance1", "distance2"][i]] = json!("count_extent");
                let raw = v.as_object_mut().unwrap().remove(key).unwrap_or_default();
                v[["extent1", "extent2"][i]] = if length < 0. {
                    v[["reversed", "reversed2"][i]] = json!(true);
                    if let Some(expr) = raw.as_str() {
                        json!(format!("-({expr})"))
                    } else {
                        json!(-length)
                    }
                } else {
                    raw
                };
            }
        }
        Ok(())
    }

    pub(super) fn pattern_keys(&mut self, ctx: &Context) -> bool {
        if self.fields().is_empty()
            && ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Tab)
                    || i.consume_key(Modifiers::SHIFT, Key::Tab)
            })
        {
            if self.tool == "pattern.circular" {
                self.pattern.picking_center = !self.pattern.picking_center;
            } else {
                self.pattern.picking_direction = match self.pattern.picking_direction {
                    None => Some(0),
                    Some(0) => Some(1),
                    _ => None,
                };
            }
            self.last_edge = None;
            ctx.memory_mut(|m| m.stop_text_input());
            return true;
        }
        if ctx.input(|i| i.key_pressed(Key::Delete)) && self.fields().is_empty() {
            if self.pattern.picking_center {
                self.pattern.center = None;
            } else if let Some(i) = self.pattern.picking_direction {
                self.pattern.directions[i] = None;
            } else {
                self.picks.clear();
            }
            self.change_preview = None;
            return true;
        }
        false
    }

    fn pattern_value(&mut self, ui: &mut Ui, title: &str, key: &str) {
        let count = key.starts_with("count");
        let text = self.expression(key);
        let mut value = if text.is_empty() {
            self.initial_size(key).to_string()
        } else {
            text.to_string()
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.add_sized([98., 25.], Label::new(title));
            let w = (ui.available_width() - if count { 54. } else { 0. }).max(42.);
            let r = ui.add_sized(
                [w, 25.],
                TextEdit::singleline(&mut value).id_salt(("pattern-value", key)),
            );
            if r.has_focus()
                && let Some(i) = self.fields().iter().position(|k| *k == key)
            {
                self.entry.active = i;
            }
            if r.changed() {
                self.set_expression(key, value);
                self.change_preview = None;
            }
            if count {
                let min = if self.tool == "pattern.circular" {
                    2.
                } else {
                    1.
                };
                for (symbol, delta) in [("−", -1.), ("+", 1.)] {
                    if ui.add_sized([22., 25.], Button::new(symbol)).clicked() {
                        let n = (self.initial_size(key) + delta).round().clamp(min, 500.);
                        self.set_expression(key, n.to_string());
                    }
                }
            }
        });
    }

    pub(super) fn pattern_panel(&mut self, ui: &mut Ui, b: &mut Book, labels: (&str, &str)) {
        let circular = self.tool == "pattern.circular";
        let picking = self.pattern.picking_center || self.pattern.picking_direction.is_some();
        let objects = (!self.picks.is_empty()).then(|| format!("Выбрано {}", self.picks.len()));
        if let Some(clear) = Self::pick_field(ui, "Объекты", objects, !picking) {
            self.pattern.picking_center = false;
            self.pattern.picking_direction = None;
            self.last_edge = None;
            self.report.clear();
            if clear {
                self.picks.clear();
                self.change_preview = None;
            }
        }
        if circular {
            let value = self.pattern.center.as_deref().map(|id| match id {
                "origin" => "Начало".to_string(),
                "" => format!("{:.2}, {:.2}", self.at[0], self.at[1]),
                _ => id.to_string(),
            });
            if let Some(clear) =
                Self::pick_field(ui, "Центр оси", value, self.pattern.picking_center)
            {
                self.pattern.picking_center = true;
                self.last_edge = None;
                self.report.clear();
                if clear {
                    self.pattern.center = None;
                    self.change_preview = None;
                }
            }
            if ui
                .selectable_label(
                    self.pattern.center.as_deref() == Some("origin"),
                    "Начало координат",
                )
                .on_hover_text("Вращать вокруг начала координат эскиза")
                .clicked()
            {
                self.pick_center(Some("origin"), [0.; 2]);
            }
            if self.pattern.picking_center {
                ui.small("Укажите точку, дугу или окружность.");
            }
        } else {
            for i in 0..2 {
                let title = ["Направление 1", "Направление 2"][i];
                let value = self.pattern.directions[i].as_deref().map(|id| match id {
                    "x" => format!("Ось {}", labels.0),
                    "y" => format!("Ось {}", labels.1),
                    _ => id.to_string(),
                });
                if let Some(clear) =
                    Self::pick_field(ui, title, value, self.pattern.picking_direction == Some(i))
                {
                    self.pattern.picking_direction =
                        if clear || self.pattern.picking_direction == Some(i) {
                            None
                        } else {
                            Some(i)
                        };
                    self.last_edge = None;
                    self.report.clear();
                    if clear {
                        self.pattern.directions[i] = None;
                        self.change_preview = None;
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Оси эскиза");
                for (id, label) in [("x", labels.0), ("y", labels.1)] {
                    let active = self.pattern.directions.iter().enumerate().any(|(i, row)| {
                        self.pattern.picking_direction.is_none_or(|j| i == j)
                            && row.as_deref() == Some(id)
                    });
                    if ui
                        .selectable_label(active, format!("Ось {label}"))
                        .on_hover_text("Задать выбранное или первое свободное направление")
                        .clicked()
                    {
                        self.pick_pattern_axis(id);
                    }
                }
            });
        }
        let ready = (!self.picks.is_empty() || !self.pattern_edit.is_empty())
            && (!circular || self.pattern.center.is_some() || !self.pattern_edit.is_empty());
        ui.separator();
        if circular && ready {
            ui.label("Распределение");
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.pattern.partial, false, "Полный круг");
                ui.selectable_value(&mut self.pattern.partial, true, "По углу");
            });
            self.pattern_value(ui, "Количество", "count");
            if self.pattern.partial {
                self.pattern_value(ui, "Угол, °", "turn");
                ui.checkbox(&mut self.pattern.symmetric[0], "Симметрично");
                ui.checkbox(&mut self.pattern.reverse, "По часовой стрелке");
            }
        } else if !circular {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.pattern.extent, true, "Общая длина");
                ui.selectable_value(&mut self.pattern.extent, false, "Шаг");
            });
            for i in 0..2 {
                let dir = self.pattern_dir(i);
                let label = if dir[0].abs() > 0.99999 {
                    labels.0
                } else if dir[1].abs() > 0.99999 {
                    labels.1
                } else {
                    "↗"
                };
                ui.horizontal(|ui| {
                    ui.strong(format!("{} · {}", i + 1, label));
                    ui.selectable_value(&mut self.pattern.symmetric[i], false, "В одну сторону");
                    ui.selectable_value(&mut self.pattern.symmetric[i], true, "Симметрично");
                });
                self.pattern_value(ui, "Количество", ["count", "count2"][i]);
                let title = if self.pattern.extent {
                    "Длина, мм"
                } else {
                    "Шаг, мм"
                };
                self.pattern_value(ui, title, ["spacing", "spacing2"][i]);
                ui.separator();
            }
        }
        if !self.scene.patterns.is_empty() {
            ComboBox::from_id_salt("edit_pattern")
                .selected_text(if self.pattern_edit.is_empty() {
                    "Новый массив"
                } else {
                    &self.pattern_edit
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.pattern_edit, String::new(), "Новый массив");
                    for (id, n, seeds) in &self.scene.patterns {
                        ui.selectable_value(
                            &mut self.pattern_edit,
                            id.clone(),
                            format!("{id} · {n} · {}", seeds.join(", ")),
                        );
                    }
                });
            if !self.pattern_edit.is_empty() {
                ui.small("Без выбора сохраняются исходные объекты.");
                if ui.button("Сделать экземпляры независимыми").clicked()
                {
                    self.one(b, "pattern.detach", json!({"pattern":self.pattern_edit}));
                    self.pattern_edit.clear();
                }
            }
        }
        if !self.report.is_empty() {
            ui.colored_label(
                Color32::from_rgb(157, 59, 18),
                diagnostics::message(&self.report),
            );
        } else if !picking && !ready {
            ui.label("Щелчок — одно ребро. Двойной щелчок — контур.");
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(ready, Button::new("ОК").min_size(vec2(70., 30.)))
                .clicked()
            {
                self.apply(b);
            }
            if ui.add_sized([86., 30.], Button::new("Отмена")).clicked() {
                self.choose("@select");
                self.picks.clear();
            }
        });
    }
}
