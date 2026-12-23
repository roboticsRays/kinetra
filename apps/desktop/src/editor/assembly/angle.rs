//! A single absolute angle. Travel, stops, pitch and unrelated axes stay intact.
use super::*;
use mechanism::AxisId;

impl Mate {
    pub(in crate::editor) fn has_angle(&self) -> bool {
        !self.disabled
            && !self.is_internal()
            && match self.kind {
                Rigid | Prismatic => self.info.mount.is_some(),
                _ => self.kind.is_pair(),
            }
    }

    fn angle_axis(&self) -> usize {
        match self.kind {
            Cylindrical | Screw => 1,
            Planar => 2,
            _ => 0,
        }
    }

    fn angle(&self, axis: usize) -> f64 {
        if matches!(self.kind, Rigid | Prismatic) {
            self.info.spin.unwrap_or_default()
        } else {
            self.coordinates()[axis]
        }
    }

    // Keep the installed orientation in the relative pose, so old files and
    // solvers that know only the zero pose see exactly the same geometry.
    pub(super) fn set_spin(&mut self, angle: f64) -> Result<()> {
        let mount = self
            .info
            .mount
            .as_ref()
            .ok_or("У соединения нет оси поворота")?;
        if !angle.is_finite() || angle.abs() > 1e6 {
            return Err("Недопустимый угол поворота".into());
        }
        let delta = angle - self.info.spin.unwrap_or_default();
        if delta != 0. {
            self.relative
                .rotate(mount.normal, delta.to_radians(), mount.point);
        }
        self.info.spin = (angle != 0.).then_some(angle);
        Ok(())
    }
}

pub(super) fn installation_field(ui: &mut Ui, angle: &mut f64) {
    ui.horizontal(|ui| {
        ui.label("Угол поворота");
        ui.add(
            DragValue::new(angle)
                .speed(0.1)
                .suffix("°")
                .range(-1e6..=1e6),
        )
        .on_hover_text("Установочный угол вокруг оси соединения. Двойной щелчок для ввода числа.");
    });
}

impl Document {
    pub(super) fn with_joint_angle(&self, (i, k, j): AxisId, angle: f64) -> Result<Self> {
        let m = self
            .parts
            .get(i)
            .and_then(|p| p.spec.component.mates.get(k))
            .filter(|m| m.has_angle() && !self.grounded(i))
            .ok_or("Соединение недоступно для поворота")?;
        if !angle.is_finite()
            || angle.abs() > 1e6
            || j >= 3
            || (m.kind != Spherical && j != m.angle_axis())
        {
            return Err("Проверьте ось и угол поворота".into());
        }
        if matches!(m.kind, Rigid | Prismatic) {
            let mut d = self.clone();
            let mut s = self.parts[i].spec.clone();
            s.component.mates[k].set_spin(angle)?;
            d.parts[i] = Rc::new(self.parts[i].with_joint_spec(s)?);
            d.solve_movement(self)?;
            return Ok(d);
        }
        if m.ranges()[j].clamp(angle) != angle {
            return Err("Угол выходит за пределы движения".into());
        }
        if let Some(lead) = m.info.screw {
            return self.sample_axes(&[((i, k, 0), lead.travel(angle))]);
        }
        self.sample_axes(&[((i, k, j), angle)])
    }
}

pub(in crate::editor) struct AngleInput {
    axis: AxisId,
    text: String,
    error: String,
    focus: bool,
}

fn degrees(angle: f64) -> String {
    angle.to_string().replace('.', ",")
}

impl AngleInput {
    fn new(d: &Document, (i, k): (usize, usize), axis: Option<usize>) -> Self {
        let m = &d.parts[i].spec.component.mates[k];
        let j = axis.unwrap_or_else(|| m.angle_axis());
        Self {
            axis: (i, k, j),
            text: degrees(m.angle(j)),
            error: String::new(),
            focus: true,
        }
    }
}

impl Editor {
    pub(in crate::editor) fn start_joint_angle(&mut self) {
        let selected = self.selected_bodies();
        let mut available = self
            .doc
            .parts
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                p.spec
                    .component
                    .mates
                    .iter()
                    .enumerate()
                    .filter(move |(_, m)| m.has_angle())
                    .map(move |(k, _)| (i, k))
            })
            .filter(|&(i, _)| !self.doc.grounded(i))
            .collect::<Vec<_>>();
        let active = self.assembly.placement.active;
        available.sort_by_key(|&id| (Some(id) != active, !selected.contains(&id.0)));
        self.assembly.clear();
        self.assembly.open = false;
        if let Some(&id) = available.first() {
            self.assembly.placement.active = Some(id);
            self.assembly.joint_angle = Some(AngleInput::new(&self.doc, id, None));
        } else {
            self.message = "Нет доступных соединений с осью поворота".into();
        }
    }

    pub(super) fn angle_panel(&mut self, ctx: &Context) {
        let Some(mut input) = self.assembly.joint_angle.take() else {
            return;
        };
        let d = &self.doc;
        let mut open = true;
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut apply = false;
        let mut refresh = false;
        motion::tool_panel(
            ctx,
            "Задать угол поворота",
            &mut open,
            |ui| {
                let name = |i: usize, k: usize| {
                    format!(
                        "{} · {}",
                        d.parts[i].spec.component.mates[k].tree_name(k),
                        d.name(i)
                    )
                };
                let (i, k, _) = input.axis;
                let mut id = (i, k);
                ComboBox::from_id_salt("angle-joint")
                    .width(motion::WIDTH)
                    .selected_text(name(i, k))
                    .truncate()
                    .show_ui(ui, |ui| {
                        for (i, p) in d.parts.iter().enumerate() {
                            for (k, m) in p.spec.component.mates.iter().enumerate() {
                                if m.has_angle() && !d.grounded(i) {
                                    ui.selectable_value(&mut id, (i, k), name(i, k));
                                }
                            }
                        }
                    });
                if id != (i, k) {
                    input = AngleInput::new(d, id, None);
                    refresh = true;
                }
                let (i, k, j) = input.axis;
                let m = &d.parts[i].spec.component.mates[k];
                if m.kind == Spherical {
                    ui.horizontal(|ui| {
                        ui.label("Ось поворота");
                        for (a, label) in ["X", "Y", "Z"].into_iter().enumerate() {
                            if ui.selectable_label(a == j, label).clicked() && a != j {
                                input = AngleInput::new(d, id, Some(a));
                                refresh = true;
                            }
                        }
                    });
                }
                let j = input.axis.2;
                let current = m.angle(j);
                if matches!(m.kind, Rigid | Prismatic) {
                    ui.label("Установочный угол вокруг оси соединения");
                }
                let hint = if m.kind.angular(j) {
                    m.ranges()[j].hint(current, "°")
                } else {
                    String::new()
                };
                ui.label(format!("Сейчас {}°{hint}", degrees(current)));
                ui.horizontal(|ui| {
                    ui.label("Угол поворота");
                    let mut field = TextEdit::singleline(&mut input.text)
                        .desired_width(140.)
                        .char_limit(32)
                        .show(ui);
                    if input.focus {
                        field.response.request_focus();
                        field.state.cursor.set_char_range(Some(
                            eframe::egui::text::CCursorRange::two(
                                eframe::egui::text::CCursor::new(0),
                                eframe::egui::text::CCursor::new(input.text.chars().count()),
                            ),
                        ));
                        field.state.store(ui.ctx(), field.response.id);
                        input.focus = false;
                    }
                    refresh |= field.response.changed();
                    apply = field.response.lost_focus() && ui.input(|s| s.key_pressed(Key::Enter));
                    ui.label("°");
                });
                if !refresh && !input.error.is_empty() {
                    ui.colored_label(Color32::DARK_RED, &input.error);
                }
                let (ok, close) =
                    motion::buttons(ui, "Применить", limits::number(&input.text).is_some());
                apply |= ok;
                cancel |= close;
            },
        );
        if cancel || !open || refresh {
            self.assembly.preview = None;
            self.assembly.preview_texture = None;
            self.texture = None;
        }
        if cancel || !open {
            return;
        }
        let (i, k, j) = input.axis;
        self.assembly.placement.active = Some((i, k));
        if refresh {
            input.error.clear();
            match limits::number(&input.text) {
                Some(angle) if angle != d.parts[i].spec.component.mates[k].angle(j) => {
                    match d.with_joint_angle(input.axis, angle) {
                        Ok(trial) => self.assembly.preview = Some(Box::new(trial)),
                        Err(e) => input.error = e.to_string(),
                    }
                }
                None => input.error = "Введите угол в градусах".into(),
                _ => {}
            }
            ctx.request_repaint();
        }
        if apply && input.error.is_empty() {
            if let Some(trial) = self.assembly.preview.take() {
                self.assembly.preview_texture = None;
                let revision = self.doc.revision;
                self.change(*trial);
                if revision == self.doc.revision {
                    input.error = self.message.clone();
                    self.assembly.joint_angle = Some(input);
                } else {
                    self.assembly.placement.active = Some((i, k));
                }
            }
            return;
        }
        self.assembly.joint_angle = Some(input);
    }
}
