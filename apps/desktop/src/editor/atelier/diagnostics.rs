use super::*;

pub(super) fn auto_profile_change(before: &[f64], after: &[f64]) -> Option<String> {
    if before.len() != after.len() {
        return Some(format!(
            "Автосвязи изменили число областей с {} до {}. Проверьте контуры или нажмите Ctrl+Z.",
            before.len(), after.len()
        ));
    }
    let mut a = before.to_vec();
    let mut b = after.to_vec();
    a.sort_by(f64::total_cmp);
    b.sort_by(f64::total_cmp);
    let (from, to) = a.into_iter().zip(b).find(|(x, y)| (x - y).abs() >= 0.001)?;
    let values = format!("с {from:.3} до {to:.3}").replace('.', ",");
    Some(format!(
        "Автосвязи изменили площадь области {values} мм². Проверьте размеры или нажмите Ctrl+Z."
    ))
}

#[test]
fn auto_constraints_report_area_changes_but_ignore_order_and_solver_noise() {
    assert!(auto_profile_change(&[10., 20.], &[20., 10.0000001]).is_none());
    assert!(auto_profile_change(&[10.], &[]).is_some());
    let warning = auto_profile_change(&[50.265], &[48.759]).unwrap();
    assert!(warning.contains("50,265") && warning.contains("48,759"));
}
use std::collections::BTreeSet;

// Keep the engine message intact for conflict analysis and journal diagnostics.
pub(super) fn message(raw: &str) -> String {
    if raw.ends_with("expression: division by zero") {
        return "Деление на ноль. Проверьте выражение.".into();
    }
    if raw.ends_with("DXF: no ENTITIES section") {
        return "В файле DXF отсутствует раздел ENTITIES.".into();
    }
    for (marker, kind) in [
        ("unknown sketch curve ", "Кривая"),
        ("unknown sketch point ", "Точка"),
    ] {
        if let Some((_, id)) = raw.split_once(marker) {
            return format!("{kind} {id} не найдена в эскизе.");
        }
    }
    if raw.ends_with("zero-length line") {
        return "Начало и конец отрезка совпадают. Выберите другую точку.".into();
    }
    if raw.ends_with("radius must be positive") {
        return "Радиус должен быть больше нуля.".into();
    }
    if let Some((_, cause)) = raw.split_once("that would over-constrain the ") {
        if let Some((_, details)) = cause.split_once("(conflicts with ") {
            return format!(
                "Конфликт ограничений · {}",
                details.strip_suffix(')').unwrap_or(details)
            );
        }
        if let Some((_, details)) = cause.split_once("(it is already determined by ") {
            return format!(
                "Уже задано · {}",
                details.strip_suffix(')').unwrap_or(details)
            );
        }
        if cause.ends_with("constraints already determine)") {
            return "Новое ограничение противоречит существующим связям.".into();
        }
    }
    raw.to_owned()
}

#[test]
fn constraint_messages_retain_the_conflicting_ids() {
    assert!(message("expression: division by zero").contains("на ноль"));
    assert!(message("DXF: no ENTITIES section").contains("раздел ENTITIES"));
    assert_eq!(
        message(
            "invalid parameters for sketch.constraint.horizontal: unknown sketch curve `missing`"
        ),
        "Кривая `missing` не найдена в эскизе."
    );
    assert_eq!(
        message("that would over-constrain the sketch (conflicts with k1, k3)"),
        "Конфликт ограничений · k1, k3"
    );
    assert!(message("invalid parameters for sketch.line: zero-length line").contains("совпадают"));
    assert_eq!(message("Шаг 15 · k1"), "Шаг 15 · k1");
}

#[derive(Default)]
pub(super) struct Feedback {
    pub changed: bool,
    pub dimension_preview: Option<(V, Option<[bool; 2]>, Option<Box<Session>>)>,
    pub partial: Vec<(String, Vec<Op>)>,
    pub duplicate: bool,
    pub created: Vec<String>,
    pub warnings: Vec<String>,
    pub retry: Option<V>,
    pub focus: Option<String>,
    pub dimension_name: String,
    pub affected: BTreeSet<String>,
}
impl Scene {
    fn affected(&self, ids: impl IntoIterator<Item = String>) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for id in ids {
            out.insert(id.clone());
            if let Some(participants) = self.participants.get(&id) {
                out.extend(participants.iter().cloned())
            }
        }
        out
    }
    pub(super) fn rejected_entities(&self) -> BTreeSet<String> {
        let Some(r) = &self.solution else {
            return Default::default();
        };
        self.affected(
            r.failing
                .iter()
                .chain(&r.folded)
                .chain(r.wires.iter().flat_map(|w| &w.failing))
                .cloned(),
        )
    }
    fn involved(&self, ops: &[Op]) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        fn collect(v: &V, ids: &mut BTreeSet<String>) {
            match v {
                V::String(x) => {
                    ids.insert(x.clone());
                }
                V::Array(a) => {
                    for item in a {
                        collect(item, ids)
                    }
                }
                V::Object(m) => {
                    for item in m.values() {
                        collect(item, ids)
                    }
                }
                _ => {}
            }
        }
        for (_, v) in ops {
            collect(v, &mut names)
        }
        let mut ids = self
            .lines
            .iter()
            .map(|l| &l.id)
            .chain(self.points.iter().map(|p| &p.0))
            .chain(self.participants.keys())
            .filter(|id| names.contains(*id))
            .cloned()
            .collect::<Vec<_>>();
        ids.extend(
            self.dimensions_by_param
                .iter()
                .filter(|(name, _)| names.contains(*name))
                .map(|(_, id)| id.clone()),
        );
        self.affected(ids)
    }
}
impl Studio2 {
    pub(super) fn explain_failure(&mut self, ops: &[Op]) {
        let mut ids = self.scene.involved(ops);
        ids.extend(self.conflicts.iter().cloned());
        for (c, participants) in &self.scene.participants {
            if ids.contains(c) || participants.iter().any(|id| ids.contains(id)) {
                self.feedback.affected.insert(c.clone());
            }
        }
        self.conflicts = ids.into_iter().collect();
        if let [(k, v)] = ops
            && k == "dimension"
            && v["driven"] != true
            && v.is_object()
        {
            let mut value = v.clone();
            value["driven"] = json!(true);
            value.as_object_mut().unwrap().remove("value");
            // Offer a reference only if the exact same placement can be made.
            if let Some(s) = &self.session {
                let mut trial = s.scratch();
                if execute(&mut trial, "dimension", &value).is_ok()
                    && Scene::read(&mut trial).is_ok_and(|s| s.error.is_none())
                {
                    self.feedback.retry = Some(value);
                }
            }
        }
    }
    pub(super) fn change_role(
        &mut self,
        b: &mut Book,
        id: &str,
        driven: bool,
        name: &str,
    ) -> Result<()> {
        let mut args = json!({"constraint":id,"driven":driven});
        if driven && !name.trim().is_empty() {
            args["name"] = json!(name.trim())
        }
        self.run(b, vec![("toggle_driven".into(), args)])
    }
    pub(super) fn diagnostics_ui(&mut self, ui: &mut Ui, b: &mut Book) {
        if let Some(r) = &self.scene.solution {
            ui.small(format!(
                "2D · {} своб.  ·  невязка {:.2e}",
                r.dof.saturating_sub(r.sliding),
                r.max_residual
            ));
            if let Some(w) = &r.wires {
                ui.small(format!(
                    "3D · {} своб. · {}",
                    w.dof,
                    if r.wires_ok() {
                        "решено"
                    } else {
                        "конфликт"
                    }
                ));
            }
        }
        if !self.feedback.affected.is_empty() {
            ui.label("Проверить связанные условия");
            ui.horizontal_wrapped(|ui| {
                for id in &self.feedback.affected {
                    if ui.link(id).clicked() {
                        self.picks = vec![id.clone()];
                        self.feedback.focus = Some(id.clone());
                    }
                }
            });
        }
        if !self.feedback.partial.is_empty() {
            ui.small("Пересечение не принято. Можно оставить одну привязку.");
            let mut selected = None;
            for (i, (name, _)) in self.feedback.partial.iter().enumerate() {
                if ui.button(format!("Только к {name}")).clicked() {
                    selected = Some(i);
                }
            }
            if ui.button("Отказаться").clicked() {
                self.feedback.partial.clear();
            } else if let Some(i) = selected {
                let (_, ops) = self.feedback.partial.remove(i);
                if let Err(e) = self.run(b, ops) {
                    self.report = e.to_string();
                }
            }
        }
        if self.feedback.retry.is_some()
            && ui.button("Поставить справочный размер здесь").clicked()
            && let Some(v) = self.feedback.retry.take()
        {
            self.one(b, "dimension", v);
        }
        if let [id] = self.picks.as_slice()
            && let Some(&driven) = self.scene.dimension_roles.get(id)
        {
            let id = id.clone();
            ui.horizontal_wrapped(|ui| {
                let mut action = None;
                if ui
                    .button(if driven {
                        "Сделать управляющим"
                    } else {
                        "Сделать справочным"
                    })
                    .clicked()
                {
                    action = Some((!driven, String::new()));
                }
                if driven {
                    ui.add(
                        TextEdit::singleline(&mut self.feedback.dimension_name)
                            .hint_text("Имя измерения")
                            .desired_width(115.),
                    );
                    if ui
                        .add_enabled(
                            !self.feedback.dimension_name.trim().is_empty(),
                            Button::new("Назначить имя"),
                        )
                        .clicked()
                    {
                        action = Some((true, self.feedback.dimension_name.clone()));
                    }
                }
                if let Some((role, name)) = action
                    && let Err(e) = self.change_role(b, &id, role, &name)
                {
                    self.report = e.to_string()
                }
            });
        }
        for warning in &self.feedback.warnings {
            ui.colored_label(Color32::DARK_RED, warning);
        }
    }
    pub(super) fn focus_condition(&mut self, z: &mut f32, pan: &mut Vec2) {
        let Some(id) = self.feedback.focus.take() else {
            return;
        };
        let Some(ids) = self.scene.participants.get(&id) else {
            return;
        };
        let mut r = Rect::NOTHING;
        for (id, p, _) in &self.scene.points {
            if ids.contains(id) {
                r.extend_with(pos2(p[0] as f32, -p[1] as f32))
            }
        }
        if r.is_finite() {
            *z = (self.view_size.x / r.width().max(1.))
                .min(self.view_size.y / r.height().max(1.))
                .mul_add(0.65, 0.)
                .clamp(0.001, 100.);
            *pan = -r.center().to_vec2() * *z;
        }
    }
}
