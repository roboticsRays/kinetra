//! Parameter configurations are native SolidCraft rows. Preview and validation
//! run against independent document copies, with the same rebuild as activation.
use super::*;
use eframe::egui;
use solidcraft_engine::doc::{
    Document as Design,
    config::{self, Column, ConfigRule, ConfigTable},
    expr,
};
use std::collections::BTreeSet;
use std::sync::Arc;

fn configured(vars: &[Variable], table: &ConfigTable) -> Result<Box<Design>> {
    let mut design = Box::new(Design::new("Исполнения"));
    parameters::install(vars, &mut design)?;
    design.configs = table.clone();
    if let Some(max) = table.rows.iter().map(|r| r.id).max() {
        design.next_id = design
            .next_id
            .max(max.checked_add(1).ok_or("Недопустимый номер исполнения")?);
    }
    Ok(design)
}

fn variable<'a>(vars: &'a [Variable], col: &Column) -> Result<&'a Variable> {
    match col {
        Column::Param(name) => vars.iter().find(|v| v.name == *name).ok_or_else(|| {
            format!("В таблице используется отсутствующий параметр «{name}»").into()
        }),
        _ => Err("В этой версии можно менять только параметры документа".into()),
    }
}

fn capture(vars: &[Variable], table: &ConfigTable) -> Result<Vec<String>> {
    table
        .columns
        .iter()
        .map(|col| Ok(variable(vars, col)?.expression.clone()))
        .collect()
}

fn validate(vars: &[Variable], table: &ConfigTable) -> Result<()> {
    if table.columns.len() > config::MAX_COLUMNS || table.rows.len() > config::MAX_ROWS {
        return Err("Превышен размер таблицы исполнений".into());
    }
    let mut columns = BTreeSet::new();
    for col in &table.columns {
        if !columns.insert(&variable(vars, col)?.name) {
            return Err("Повтор параметра в таблице".into());
        }
    }
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let params = vars
        .iter()
        .map(|v| v.name.as_str())
        .collect::<BTreeSet<_>>();
    for row in &table.rows {
        if row.id == 0
            || row.id > u32::MAX as u64
            || !ids.insert(row.id)
            || row.name.trim() != row.name
            || row.name.is_empty()
            || row.name.chars().count() > 128
            || row.name.chars().any(char::is_control)
            || !names.insert(&row.name)
            || row.cells.len() != table.columns.len()
        {
            return Err(format!(
                "Проверьте номер, имя и число ячеек исполнения «{}»",
                row.name
            )
            .into());
        }
        for cell in &row.cells {
            if cell.trim().is_empty() || cell.len() > 4096 {
                return Err(format!("Проверьте ячейки исполнения «{}»", row.name).into());
            }
            if let Some(name) = expr::references(cell)
                .into_iter()
                .find(|n| !params.contains(n.as_str()))
            {
                return Err(format!(
                    "Исполнение «{}» ссылается на отсутствующий параметр «{name}»",
                    row.name
                )
                .into());
            }
        }
    }
    let mut identities = BTreeSet::new();
    if table
        .row_identities
        .iter()
        .any(|(id, v)| !ids.contains(id) || *v == 0 || !identities.insert(v))
        || table.active.as_ref().is_some_and(|n| !names.contains(n))
    {
        return Err("Повреждены идентификаторы или активное исполнение".into());
    }
    config::validate_rules_json(&json!({"configs":{"rules":table.rules}}))?;
    let mut rule_ids = BTreeSet::new();
    for rule in &table.rules {
        if !rule_ids.insert(&rule.id)
            || !rule.feature_references().is_empty()
            || rule
                .parameter_references()
                .iter()
                .any(|n| !params.contains(n.as_str()))
        {
            return Err(format!(
                "Проверьте идентификатор и ссылки на параметры правила «{}»",
                rule.name
            )
            .into());
        }
    }
    if table.rules.iter().any(|r| r.enforce_on_edit) {
        configured(vars, table)?.check_edit_limits()?;
    }
    Ok(())
}

impl Document {
    pub(in crate::editor) fn check_configurations(&self) -> Result<()> {
        if let Some(t) = &self.views.configs {
            validate(&self.variables, t)?;
        }
        Ok(())
    }
    pub(super) fn revise_configurations(
        &mut self,
        changes: &[(String, String)],
        vars: &[Variable],
    ) -> Result<()> {
        let Some(table) = &mut self.views.configs else {
            return Ok(());
        };
        for (old, new) in changes {
            for c in &mut table.columns {
                if let Column::Param(name) = c
                    && name == old
                {
                    *name = new.clone();
                }
            }
            for rule in &mut table.rules {
                rule.rename_parameter(old, new, expr::rename_reference);
            }
        }
        if !changes.is_empty() {
            for row in &mut table.rows {
                for cell in &mut Arc::make_mut(row).cells {
                    *cell = parameters::rewrite(cell, changes);
                }
            }
        }
        if self.variables.iter().any(|v| {
            vars.iter().find(|new| new.id == v.id).is_none_or(|new| {
                new.expression != parameters::rewrite(&v.expression, changes) || new.unit != v.unit
            })
        }) {
            table.active = None;
        }
        validate(vars, table)
    }

    pub(in crate::editor) fn resolve_configuration(
        &self,
        table: &ConfigTable,
        name: &str,
    ) -> Result<Self> {
        validate(&self.variables, table)?;
        self.rebuild_row(table, name)
    }
    fn rebuild_row(&self, table: &ConfigTable, name: &str) -> Result<Self> {
        let mut d = configured(&self.variables, table)?;
        d.apply_configuration(name).map_err(|err| {
            let msg = err.to_string();
            if let Some((_, tail)) = msg.split_once("configuration rules: rule `")
                && let Some(rule) = tail.strip_suffix("` restricts the final value")
            {
                return format!(
                    "Исполнение «{name}» нарушает правило «{rule}». Проверьте значения параметров."
                );
            }
            msg
        })?;
        let mut vars = self.variables.clone();
        for v in &mut vars {
            v.expression = d
                .config_current(&Column::Param(v.name.clone()))
                .ok_or("Нет значения в исполнении")?;
        }
        let mut base = self.clone();
        // Ignore the old table (and its edit limits) when applying a new draft.
        base.views.configs = None;
        let mut next = base.reparameterize(vars)?;
        next.views.configs = Some(std::mem::take(&mut d.configs));
        next.check_configurations()?;
        Ok(next)
    }
}

pub(in crate::editor) struct ConfigPanel {
    revision: u64,
    move_panel: bool,
    table: ConfigTable,
    rules: String,
    report: String,
    image: Option<egui::TextureHandle>,
}
impl ConfigPanel {
    pub(in crate::editor) fn new(doc: &Document) -> Self {
        let table = doc.views.configs.clone().unwrap_or_default();
        Self {
            revision: doc.revision,
            move_panel: false,
            rules: serde_json::to_string_pretty(&table.rules).unwrap_or_default(),
            table,
            report: String::new(),
            image: None,
        }
    }
    fn clear(&mut self) {
        self.table.active = None;
        self.report.clear();
        self.image = None;
    }
    fn toggle(&mut self, var: &Variable) {
        let column = Column::Param(var.name.clone());
        if let Some(i) = self.table.columns.iter().position(|c| c == &column) {
            self.table.columns.remove(i);
            for row in &mut self.table.rows {
                Arc::make_mut(row).cells.remove(i);
            }
        } else {
            self.table.columns.push(column);
            for row in &mut self.table.rows {
                Arc::make_mut(row).cells.push(var.expression.clone());
            }
        }
        self.clear()
    }
    fn add(&mut self, vars: &[Variable]) -> Result<()> {
        let mut design = configured(vars, &self.table)?;
        let n = (1..)
            .find(|n| {
                !self
                    .table
                    .rows
                    .iter()
                    .any(|r| r.name == format!("Вариант {n}"))
            })
            .unwrap();
        design.add_configuration_row(format!("Вариант {n}"), capture(vars, &self.table)?)?;
        self.table = std::mem::take(&mut design.configs);
        self.clear();
        Ok(())
    }
    fn replace(&mut self, vars: &[Variable], i: usize) -> Result<()> {
        let values = capture(vars, &self.table)?;
        Arc::make_mut(&mut self.table.rows[i]).cells = values;
        self.clear();
        Ok(())
    }
    fn remove(&mut self, i: usize) {
        let id = self.table.rows.remove(i).id;
        Arc::make_mut(&mut self.table.row_identities).remove(&id);
        self.clear();
    }
    fn draft(&self) -> Result<ConfigTable> {
        let mut table = self.table.clone();
        let data: V = serde_json::from_str(&self.rules)?;
        config::validate_rules_json(&json!({"configs":{"rules":data}}))?;
        table.rules = serde_json::from_value::<Vec<ConfigRule>>(data)?;
        for row in &mut table.rows {
            if row.cells.iter().any(|v| v.contains(',') || v.trim() != v) {
                for cell in &mut Arc::make_mut(row).cells {
                    *cell = parameters::decimal(cell);
                }
            }
        }
        Ok(table)
    }
    fn summary(name: &str, d: &Document) -> String {
        let volume = d.parts.iter().map(|b| b.volume).sum::<f64>();
        format!(
            "{} · тел {} · сумма объёмов {:.3} мм³",
            name,
            d.parts.len(),
            volume
        )
    }
    fn report_all(&self, doc: &Document, t: &ConfigTable) -> Result<String> {
        validate(&doc.variables, t)?;
        if t.rows.is_empty() {
            return Err("Добавьте исполнение".into());
        }
        let mut count = 0;
        let mut lines = vec![];
        for row in &t.rows {
            lines.push(match doc.rebuild_row(t, &row.name) {
                Ok(d) => Self::summary(&row.name, &d),
                Err(err) => {
                    count += 1;
                    format!("{} · ошибка · {err}", row.name)
                }
            });
        }
        Ok(format!(
            "Проверено {} · с ошибками {count}\n{}",
            lines.len(),
            lines.join("\n")
        ))
    }
}

enum Action {
    Add,
    Remove(usize),
    Capture(usize),
    Move(usize, usize),
    Preview(usize),
    Apply(usize),
    Check,
    Save,
    Drop,
}
impl ConfigPanel {
    fn perform(&mut self, action: Action, e: &mut Editor, ctx: &Context) -> Result<bool> {
        if self.revision != e.doc.revision {
            return Err("Документ изменился. Откройте таблицу заново".into());
        }
        self.image = None;
        match action {
            Action::Add => self.add(&e.doc.variables)?,
            Action::Capture(i) => self.replace(&e.doc.variables, i)?,
            Action::Remove(i) => self.remove(i),
            Action::Move(i, j) => {
                self.table.rows.swap(i, j);
                self.report.clear();
            }
            Action::Check => self.report = self.report_all(&e.doc, &self.draft()?)?,
            Action::Preview(i) | Action::Apply(i) => {
                let t = self.draft()?;
                let name = &t.rows[i].name;
                let next = e.doc.resolve_configuration(&t, name)?;
                self.report = Self::summary(name, &next);
                if matches!(action, Action::Apply(_)) {
                    e.change(next);
                    e.message = self.report.clone();
                    return Ok(true);
                }
                let parts = next
                    .parts
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !next.hidden.contains(i))
                    .map(|(_, b)| (&b.mesh, false))
                    .collect::<Vec<_>>();
                if !parts.is_empty() {
                    let (image, _) =
                        crate::view::scene(&parts, Camera::default(), [432, 230], None);
                    self.image =
                        Some(ctx.load_texture("Исполнение", image, egui::TextureOptions::LINEAR));
                }
            }
            Action::Save | Action::Drop => {
                let mut next = e.doc.clone();
                next.views.configs = if matches!(action, Action::Drop) {
                    None
                } else {
                    let t = self.draft()?;
                    validate(&next.variables, &t)?;
                    (!t.is_empty()).then_some(t)
                };
                if e.doc.views.configs != next.views.configs {
                    e.change(next);
                }
                e.message = if matches!(action, Action::Drop) {
                    "Таблица удалена".into()
                } else {
                    "Таблица сохранена в документе".into()
                };
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn ui(&mut self, ui: &mut Ui, doc: &Document) -> Option<Action> {
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Параметры в столбцах");
            ui.checkbox(&mut self.move_panel, "Перемещать окно");
        });
        if doc.variables.is_empty() {
            ui.small("Создайте параметры через «Правка → Параметры документа».");
        }
        ui.horizontal_wrapped(|ui| {
            for v in &doc.variables {
                let mut checked = self.table.columns.contains(&Column::Param(v.name.clone()));
                if ui
                    .checkbox(&mut checked, format!("{} · {}", v.name, v.unit))
                    .changed()
                {
                    self.toggle(v);
                    if checked && self.table.rows.is_empty() {
                        if let Err(err) = self.add(&doc.variables) {
                            self.report = err.to_string();
                        } else {
                            Arc::make_mut(&mut self.table.rows[0]).name = "Основное".into();
                        }
                    }
                }
            }
        });
        ui.strong(self.table.active.as_ref().map_or_else(
            || "Черновик таблицы".to_owned(),
            |name| format!("Активно · {name}"),
        ));
        let mut edited = false;
        ui.separator();
        let size = self.table.rows.len();
        egui::ScrollArea::both()
            .id_salt("variants")
            .max_height(225.)
            .show(ui, |ui| {
                egui::Grid::new("configurations")
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Исполнение");
                        for col in &self.table.columns {
                            if let Column::Param(n) = col {
                                ui.strong(n);
                            }
                        }
                        ui.strong("Действия");
                        ui.end_row();
                        for (i, row) in self.table.rows.iter_mut().enumerate() {
                            let row = Arc::make_mut(row);
                            let id = row.id;
                            edited |= ui
                                .add_sized(
                                    [128., 20.],
                                    egui::TextEdit::singleline(&mut row.name)
                                        .id(Id::new(("edition", id))),
                                )
                                .changed();
                            for (cell, c) in row.cells.iter_mut().zip(&self.table.columns) {
                                if let Column::Param(n) = c {
                                    edited |= ui
                                        .add_sized(
                                            [110., 20.],
                                            egui::TextEdit::singleline(cell).id(Id::new((
                                                "edition_value",
                                                id,
                                                n,
                                            ))),
                                        )
                                        .changed();
                                }
                            }
                            ui.horizontal(|ui| {
                                if ui.button("Просмотр").clicked() {
                                    action = Some(Action::Preview(i))
                                }
                                if ui.button("Применить").clicked() {
                                    action = Some(Action::Apply(i))
                                }
                                if ui
                                    .button("Из модели")
                                    .on_hover_text("Записать в строку выражения из текущей модели")
                                    .clicked()
                                {
                                    action = Some(Action::Capture(i))
                                }
                                if ui.add_enabled(i > 0, Button::new("Выше")).clicked() {
                                    action = Some(Action::Move(i, i - 1))
                                }
                                if ui.add_enabled(i + 1 < size, Button::new("Ниже")).clicked() {
                                    action = Some(Action::Move(i, i + 1))
                                }
                                if ui.button("×").on_hover_text("Удалить строку").clicked()
                                {
                                    action = Some(Action::Remove(i))
                                }
                            });
                            ui.end_row();
                        }
                    });
            });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.table.columns.is_empty(),
                    Button::new("+ Из текущей модели"),
                )
                .clicked()
            {
                action = Some(Action::Add);
            }
            if ui
                .add_enabled(size > 0, Button::new("Проверить все"))
                .clicked()
            {
                action = Some(Action::Check);
            }
            if ui.button("Сохранить таблицу").clicked() {
                action = Some(Action::Save);
            }
            if doc.views.configs.is_some() && ui.button("Удалить таблицу").clicked() {
                action = Some(Action::Drop);
            }
        });
        ui.collapsing("Правила параметров · JSON",|ui|{
            ui.small("Правила выполняются по порядку при применении. Для ограничений при ручном вводе включите enforce_on_edit.");
            if let Some(Column::Param(name))=self.table.columns.first()
                && ui.button(format!("+ Диапазон для {name}")).clicked() {
                match serde_json::from_str::<Vec<V>>(&self.rules){
                    Ok(mut data)=>{
                        let id=(1..).map(|k|format!("R{k}")).find(|k|data.iter().all(|r|r["id"]!=*k)).unwrap();
                        data.push(json!({"id":id,"name":name,"enabled":true,"condition":{"type":"always"},"effect":{"type":"parameter_range","parameter":name,"minimum":"0","maximum":"100"}}));
                        self.rules=serde_json::to_string_pretty(&data).unwrap();
                        edited=true;
                    }
                    Err(err)=>self.report=err.to_string(),
                }
            }
            edited|=ui.add(egui::TextEdit::multiline(&mut self.rules).desired_width(f32::INFINITY).desired_rows(5).code_editor()).changed();
        });
        if edited {
            self.clear();
        }
        if !self.report.is_empty() {
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("configuration_report")
                .max_height(146.)
                .show(ui, |ui| {
                    ui.label(&self.report);
                });
        }
        if let Some(img) = &self.image {
            ui.image((img.id(), img.size_vec2()));
        }
        action
    }
}
impl Editor {
    pub(in crate::editor) fn config_window(&mut self, ctx: &Context) {
        let Some(mut panel) = self.config_panel.take() else {
            return;
        };
        if self.draft.is_some() || self.doc.revision != panel.revision {
            return;
        }
        let mut open = true;
        let mut action = None;
        Window::new("Конфигурации модели")
            .movable(panel.move_panel)
            .open(&mut open)
            .default_width((ctx.screen_rect().width() - 60.).clamp(360., 845.))
            .default_height((ctx.screen_rect().height() - 110.).clamp(260., 570.))
            .vscroll(true)
            .show(ctx, |ui| {
                action = panel.ui(ui, &self.doc);
            });
        if let Some(action) = action {
            match panel.perform(action, self, ctx) {
                Ok(done) => open &= !done,
                Err(err) => panel.report = err.to_string(),
            }
        }
        if open {
            self.config_panel = Some(panel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> Result<Editor> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-params.sldrcad"))?;
        Ok(e)
    }
    fn populated(doc: &Document) -> Result<ConfigPanel> {
        let mut p = ConfigPanel::new(doc);
        p.toggle(&doc.variables[0]);
        for v in ["5,0", "10", "15 mm"] {
            p.add(&doc.variables)?;
            Arc::make_mut(p.table.rows.last_mut().unwrap()).cells[0] = v.into();
        }
        p.rules=json!([{"id":"R1","name":"Высота","enabled":true,"condition":{"type":"always"},"effect":{"type":"parameter_range","parameter":"Height3","minimum":"2 mm","maximum":"20 mm"}}]).to_string();
        Ok(p)
    }
    #[test]
    fn config_preview_activation_rebuild_and_history() -> Result<()> {
        let mut e = setup()?;
        let mut p = populated(&e.doc)?;
        let ctx = Context::default();
        let initial = e.doc.bytes()?;
        assert!(!p.perform(Action::Preview(0), &mut e, &ctx)?);
        assert!(p.image.is_some());
        assert!(p.report.contains("4000.000"), "{}", p.report);
        p.perform(Action::Check, &mut e, &ctx)?;
        assert!(
            p.report.contains("с ошибками 0") && p.report.contains("12000.000"),
            "{}",
            p.report
        );
        assert_eq!(initial, e.doc.bytes()?);
        assert!(p.perform(Action::Apply(2), &mut e, &ctx)?);
        assert!((e.doc.parts[0].volume - 12000.).abs() < 1e-4);
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/22");
        let copy = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        let t = copy.views.configs.as_ref().unwrap();
        assert_eq!(t.active.as_deref(), Some("Вариант 3"));
        assert_eq!(t.rows[0].cells[0], "5.0");
        assert!(t.row_identity(t.rows[0].id).is_some());
        assert!((copy.resolve_configuration(t, "Вариант 1")?.parts[0].volume - 4000.).abs() < 1e-5);
        assert!(p.perform(Action::Drop, &mut e, &ctx).is_err());
        e.travel(false);
        assert_eq!(e.doc.bytes()?, initial);
        e.travel(true);
        assert!((e.doc.parts[0].volume - 12000.).abs() < 1e-4);
        Ok(())
    }
    #[test]
    fn config_rule_failure_and_invalid_file_are_atomic() -> Result<()> {
        let mut e = setup()?;
        let mut p = populated(&e.doc)?;
        let ctx = Context::default();
        let initial = e.doc.bytes()?;
        Arc::make_mut(&mut p.table.rows[1]).cells[0] = "21".into();
        assert!(p.perform(Action::Apply(1), &mut e, &ctx).is_err());
        p.perform(Action::Check, &mut e, &ctx)?;
        assert!(p.report.contains("с ошибками 1"), "{}", p.report);
        assert!(!p.move_panel);
        assert!(
            p.report.contains("нарушает правило «Высота»"),
            "{}",
            p.report
        );
        p.rules = "[]".into();
        Arc::make_mut(&mut p.table.rows[1]).cells[0] = "0".into();
        assert!(p.perform(Action::Apply(1), &mut e, &ctx).is_err());
        assert_eq!(e.doc.bytes()?, initial);
        p.replace(&e.doc.variables, 1)?;
        p.perform(Action::Save, &mut e, &ctx)?;
        let v: V = serde_json::from_slice(&e.doc.bytes()?)?;
        for (k, value) in [
            ("active", json!("Нет")),
            ("columns", json!([{"suppress":1}])),
            ("rows", json!([])),
            ("rules", json!([{"id":"bad"}])),
        ] {
            let mut bad = v.clone();
            bad["views"]["configs"][k] = value;
            assert!(
                serde_json::from_value::<File>(bad)
                    .ok()
                    .and_then(|f| File::restore(f).ok())
                    .is_none(),
                "{k}"
            );
        }
        Ok(())
    }
    #[test]
    fn config_columns_rules_rename_and_row_identity() -> Result<()> {
        let mut e = setup()?;
        let mut p = populated(&e.doc)?;
        let vars = &e.doc.variables;
        p.toggle(&vars[1]);
        assert_eq!(p.table.rows[1].cells[1], "Height3 / 2");
        p.remove(1);
        assert_eq!(p.table.row_identities.len(), 2);
        p.add(vars)?;
        let ctx = Context::default();
        p.perform(Action::Move(0, 1), &mut e, &ctx)?;
        p.perform(Action::Save, &mut e, &ctx)?;
        let mut vars = e.doc.variables.clone();
        vars[0].name = "SizeZ".into();
        let doc = e.doc.reparameterize(vars)?;
        let table = doc.views.configs.as_ref().unwrap();
        assert_eq!(table.columns[0], Column::Param("SizeZ".into()));
        assert_eq!(table.rows[0].cells[1], "SizeZ / 2");
        assert!(
            table.rules[0]
                .parameter_references()
                .contains(&"SizeZ".into())
        );
        assert!(
            (doc.resolve_configuration(table, "Вариант 1")?.parts[0].volume - 4000.).abs() < 1e-4
        );
        assert!(doc.reparameterize(doc.variables[..1].to_vec()).is_err());
        Ok(())
    }
    #[test]
    fn config_rule_drives_expression_without_overwriting_row() -> Result<()> {
        let e = setup()?;
        let mut p = populated(&e.doc)?;
        p.rules=json!([{"id":"R1","name":"Размер","condition":{"type":"always"},"effect":{"type":"drive_parameter","parameter":"Height3","expression":"12 mm"}}]).to_string();
        let d = e.doc.resolve_configuration(&p.draft()?, "Вариант 1")?;
        assert!((d.parts[0].volume - 9600.).abs() < 1e-5);
        assert_eq!(d.views.configs.unwrap().rows[0].cells[0], "5.0");
        Ok(())
    }
}
