//! Floating settings for sketch edits. The panel and the canvas
//! edit the same expressions, and both use the same preview and journal action.
use super::*;

pub(super) fn corner(k: &str) -> bool {
    matches!(
        k,
        "fillet" | "chamfer.equal_distance" | "chamfer.two_distance" | "chamfer.distance_angle"
    )
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Sides {
    #[default]
    One,
    Both,
    Symmetric,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub(super) struct OffsetOptions {
    sides: Sides,
    pub(super) flip: bool,
}

impl Studio2 {
    pub(super) fn is_profile_edit(&self) -> bool {
        self.tool == "offset" || corner(&self.tool)
    }
    pub(super) fn has_modify_dialog(&self) -> bool {
        self.tool == "move" || self.is_profile_edit()
    }

    // Both the journal and the canvas need the same pivot in sketch space.
    // Include every selected curve and standalone point, independent of pick order.
    pub(super) fn move_center(&self) -> Option<Pt> {
        if self.picks.is_empty() {
            return None;
        }
        if let Some(point) = self.move_pivot {
            return Some(point);
        }
        let selected: std::collections::HashSet<_> = self.picks.iter().collect();
        let mut points = self
            .scene
            .lines
            .iter()
            .filter(|l| selected.contains(&l.id))
            .flat_map(|l| l.path.iter().copied())
            .chain(
                self.scene
                    .points
                    .iter()
                    .filter(|p| selected.contains(&p.0))
                    .map(|p| p.1),
            );
        let mut min = points.next()?;
        let mut max = min;
        for p in points {
            for i in 0..2 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        Some([(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5])
    }

    pub(super) fn edit_fields(&self) -> &'static [&'static str] {
        match self.tool.as_str() {
            "move" => &["dx", "dy", "turn"],
            "fillet" => &["radius"],
            "offset" if self.offset_options.sides == Sides::Both => &["distance", "distance2"],
            "chamfer.two_distance" => &["distance", "distance2"],
            "chamfer.distance_angle" => &["distance", "turn"],
            _ => &["distance"],
        }
    }

    fn vertex(&self, id: &str) -> bool {
        self.scene.points.iter().any(|(key, _, _)| key == id)
    }

    pub(super) fn prepare_profile_edit(&mut self) {
        let edges = self
            .picks
            .iter()
            .any(|id| self.scene.lines.iter().any(|l| &l.id == id));
        let points = !edges && self.tool != "offset";
        self.picks.retain(|id| {
            if points {
                self.scene.points.iter().any(|p| &p.0 == id)
            } else {
                self.scene.lines.iter().any(|l| &l.id == id)
            }
        });
    }

    pub(super) fn prepare_edit_pick(&mut self, id: &str) -> bool {
        let point = self.vertex(id);
        if point && self.tool == "offset" || !point && !self.scene.lines.iter().any(|l| l.id == id)
        {
            return false;
        }
        if self
            .picks
            .first()
            .is_some_and(|first| self.vertex(first) != point)
        {
            self.picks.clear();
        }
        self.change_preview = None;
        true
    }
    pub(super) fn edit_ready(&self) -> bool {
        if self.tool == "move" {
            return !self.picks.is_empty() && !self.picking_pivot;
        }
        self.picks
            .first()
            .is_some_and(|id| self.tool == "offset" || self.picks.len() >= 2 || self.vertex(id))
    }
    pub(super) fn corner_args(&self) -> Result<V> {
        if !self.edit_ready() {
            return Err("Укажите вершину или два ребра".into());
        }
        if self.vertex(&self.picks[0]) {
            return Ok(if self.picks.len() == 1 {
                json!({"point":self.picks[0]})
            } else {
                json!({"points":self.picks})
            });
        }
        if self.picks.len() == 2 {
            return Ok(json!({"a":self.picks[0],"b":self.picks[1]}));
        }
        // A loop may start on any edge, and its journal order need not match
        // traversal order. Use only endpoints shared by two selected curves.
        let mut nodes = std::collections::BTreeMap::new();
        for id in &self.picks {
            let line = self
                .scene
                .lines
                .iter()
                .find(|l| &l.id == id)
                .ok_or("Ребро не найдено")?;
            for p in [line.path.first(), line.path.last()].into_iter().flatten() {
                let node = ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64);
                nodes.entry(node).or_insert_with(Vec::new).push(id);
            }
        }
        let mut corners = Vec::new();
        for edges in nodes.values() {
            match edges.as_slice() {
                [a, b] if a != b => corners.push(json!({"a":a,"b":b})),
                [_, _, _, ..] => return Err("В месте разветвления выберите два ребра".into()),
                _ => (),
            }
        }
        if corners.is_empty() {
            return Err("Выберите смежные рёбра".into());
        }
        Ok(json!({"points":corners}))
    }
    pub(super) fn offset_args(&self, first: V, second: V) -> Result<V> {
        if self.picks.is_empty() {
            return Err("Выберите кривые для смещения".into());
        }
        let mut v = json!({"curves":self.picks,"chain":self.offset_chain,"distance":first});
        match self.offset_options.sides {
            Sides::Symmetric => v["direction"] = json!("symmetric"),
            Sides::Both => v["distance2"] = second,
            Sides::One => (),
        }
        if self.offset_options.flip && self.offset_options.sides != Sides::Symmetric {
            v["flip"] = json!(true);
        }
        Ok(v)
    }
    pub(super) fn symmetric_offset(&self) -> bool {
        self.tool == "offset" && self.offset_options.sides == Sides::Symmetric
    }
    // Keep Tab inside the dimension group, including when a field already
    // contains a value dragged on the canvas. Typing replaces that value.
    fn cycle_edit_input(&mut self, ui: &mut Ui) {
        let fields = self.edit_fields();
        let id = |key: &str| ui.make_persistent_id(("modify-number", key));
        let Some(i) = fields
            .iter()
            .position(|k| ui.memory(|m| m.has_focus(id(k))))
        else {
            return;
        };
        let back = ui.input_mut(|input| input.consume_key(Modifiers::SHIFT, Key::Tab));
        if !back && !ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Tab)) {
            return;
        }
        let n = fields.len();
        let next = (i + if back { n - 1 } else { 1 }) % n;
        self.entry.active = next;
        self.entry.caret = None;
        let target = id(fields[next]);
        ui.memory_mut(|m| m.request_focus(target));
        let mut state = TextEdit::load_state(ui.ctx(), target).unwrap_or_default();
        use eframe::egui::text::{CCursor, CCursorRange};
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(self.expression(fields[next]).chars().count()),
        )));
        state.store(ui.ctx(), target);
    }

    fn edit_input(&mut self, ui: &mut Ui, i: usize, key: &str) -> bool {
        let title = match key {
            "dx" => "Сдвиг X, мм",
            "dy" => "Сдвиг Y, мм",
            "radius" => "Радиус, мм",
            "turn" => "Угол, °",
            "distance2" => "Длина 2, мм",
            _ if self.edit_fields().contains(&"distance2") => "Длина 1, мм",
            _ => "Расстояние, мм",
        };
        let mut text = self.expression(key).to_owned();
        let fallback = self.initial_size(key).to_string();
        let mut enter = false;
        let id = ui.make_persistent_id(("modify-number", key));
        ui.horizontal(|ui| {
            ui.add_sized([108., 28.], Label::new(title));
            let bad = !text.is_empty() && self.edit_ready() && self.number(key).is_err();
            let has_focus = ui.memory(|m| m.has_focus(id));
            if has_focus {
                enter = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
            }
            let field = TextEdit::singleline(&mut text)
                .id(id)
                .lock_focus(true)
                .hint_text(&fallback)
                .text_color(if bad { ui.colors().error } else { ui.colors().ink });
            let r = ui.add_sized([ui.available_width(), 28.], field);
            if r.has_focus() {
                self.entry.active = i;
                self.entry.caret = None;
            }
            if r.changed() {
                self.set_expression(key, text);
                self.change_preview = None;
            }
            if enter {
                ui.memory_mut(|m| m.surrender_focus(id));
            }
        });
        enter
    }

    pub(super) fn modify_dialog(
        &mut self,
        ctx: &Context,
        b: &mut Book,
        bounds: Rect,
    ) -> Option<Rect> {
        if !self.has_modify_dialog() {
            return None;
        }
        let moving = self.tool == "move";
        let offset = self.tool == "offset";
        let chamfer = self.tool.starts_with("chamfer.");
        let title = if moving {
            "Переместить / копировать"
        } else if chamfer {
            "Фаска"
        } else if offset {
            "Смещение"
        } else {
            "Скругление"
        };
        let mut open = true;
        let mut submit = false;
        let mut cancel = ctx.wants_keyboard_input()
            && !ctx.memory(|m| m.any_popup_open())
            && ctx.input(|i| i.key_pressed(Key::Escape))
            && !self.search.active;
        let width = 258.;
        let pos = pos2(
            (bounds.right() - width - 26.).max(bounds.left()),
            bounds.top() + if bounds.height() < 410. { 6. } else { 108. },
        );
        let window = Window::new(RichText::new(title).color(ctx.colors().ink).size(16.).strong())
            .id(Id::new(("sketch-modify", title)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(width)
            .default_pos(pos)
            .constrain_to(bounds)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = vec2(6., 6.);
                if chamfer {
                    let current = self.tool.clone();
                    workbench::inspector_title(ui, self, &current);
                }
                let selected =
                    (!self.picks.is_empty()).then(|| format!("Выбрано {}", self.picks.len()));
                let label = if moving {
                    "Объекты"
                } else if offset {
                    "Кривые"
                } else if self.picks.first().is_some_and(|id| self.vertex(id)) {
                    "Вершины"
                } else {
                    "Рёбра"
                };
                if let Some(clear) = Self::pick_field(ui, label, selected, !self.picking_pivot) {
                    self.picking_pivot = false;
                    if clear {
                        self.picks.clear();
                        self.change_preview = None;
                    }
                    self.last_edge = None;
                    self.report.clear();
                    ui.memory_mut(|m| m.stop_text_input());
                }
                if moving {
                    let pivot = self.move_pivot.map(|[x, y]| format!("{x:.2} · {y:.2}"));
                    if let Some(clear) = Self::pick_field(ui, "Центр", pivot, self.picking_pivot)
                    {
                        self.picking_pivot = !clear;
                        if clear {
                            self.move_pivot = None;
                        }
                        self.last_edge = None;
                        self.change_preview = None;
                        self.report.clear();
                        ui.memory_mut(|m| m.stop_text_input());
                    }
                    ui.separator();
                }
                if offset {
                    ui.checkbox(&mut self.offset_chain, "Выбор цепочки");
                    ui.horizontal(|ui| {
                        ui.add_sized([100., 24.], Label::new("Направление"));
                        let options = [
                            (Sides::One, "Одна сторона"),
                            (Sides::Both, "Две стороны"),
                            (Sides::Symmetric, "Симметрично"),
                        ];
                        let value = options
                            .iter()
                            .find(|opt| opt.0 == self.offset_options.sides)
                            .unwrap()
                            .1;
                        ComboBox::from_id_salt("offset-direction")
                            .width(ui.available_width())
                            .selected_text(value)
                            .show_ui(ui, |ui| {
                                for (side, title) in options {
                                    if ui
                                        .selectable_value(
                                            &mut self.offset_options.sides,
                                            side,
                                            title,
                                        )
                                        .changed()
                                    {
                                        self.entry.active = 0;
                                        self.entry.caret = None;
                                        self.report.clear();
                                        self.change_preview = None;
                                    }
                                }
                            });
                    });
                }
                self.cycle_edit_input(ui);
                for (i, key) in self.edit_fields().iter().enumerate() {
                    submit |= self.edit_input(ui, i, key);
                }
                if moving && ui.checkbox(&mut self.copy, "Создать копию").changed() {
                    self.change_preview = None;
                    self.report.clear();
                }
                if offset
                    && !self.symmetric_offset()
                    && ui
                        .selectable_label(self.offset_options.flip, "Сменить сторону")
                        .clicked()
                {
                    self.offset_options.flip = !self.offset_options.flip;
                    self.change_preview = None;
                    self.report.clear();
                }
                if !self.report.is_empty() {
                    ui.colored_label(
                        ui.colors().warning,
                        diagnostics::message(&self.report),
                    );
                } else if self.picking_pivot {
                    ui.small("Укажите точку на эскизе, дугу или окружность.");
                } else if !self.edit_ready() {
                    ui.small(if moving {
                        "Щёлкните по объекту или дважды по ребру замкнутого контура."
                    } else if offset {
                        "Выберите ребро или дважды щёлкните по контуру."
                    } else if self.picks.is_empty() {
                        "Выберите вершину, два ребра или замкнутый контур."
                    } else {
                        "Укажите второе ребро."
                    });
                } else if moving && self.move_pivot.is_some() && self.change_preview.is_none() {
                    ui.small("Кнопка × у центра возвращает автоматический выбор.");
                } else if moving && self.change_preview.is_none() {
                    ui.small("Потяните стрелку или дугу. Центр по умолчанию в середине выделения.");
                } else if let Some((_, Ok(preview))) = &self.change_preview {
                    if moving && !preview.lost.is_empty() {
                        ui.colored_label(
                            ui.colors().warning,
                                format!("Изменятся или снимутся связи ({})", preview.lost.len()),
                        );
                    }
                    ui.small(&preview.summary);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.small("Enter / Esc");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        cancel |= ui.add_sized([84., 29.], Button::new("Отмена")).clicked();
                        submit |= ui
                            .add_enabled(
                                self.edit_ready() && (!moving || self.args().is_ok()),
                                Button::new("ОК").min_size(vec2(68., 29.)),
                            )
                            .clicked();
                    });
                });
            });
        if cancel || !open {
            self.choose("@select");
            self.picks.clear();
        } else if submit {
            self.apply(b);
        }
        window.map(|w| w.response.rect.expand(5.))
    }
}
