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
mod aspects;
pub(in crate::editor) use aspects::Aspects;
use aspects::{Aspect, Cell, Field};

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
            self.views.aspects.validate(t)?;
        } else if !self.views.aspects.empty() {
            return Err("Отсутствует таблица конфигураций".into());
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
            let a = &mut self.views.aspects;
            for row in a.rows.values_mut() {
                for (col, cell) in a.columns.iter().zip(&mut row.cells) {
                    if col.size()
                        && let Cell::Text(text) = cell
                    {
                        *text = parameters::rewrite(text, changes);
                    }
                }
            }
            for row in &mut table.rows {
                for cell in &mut Arc::make_mut(row).cells {
                    *cell = parameters::rewrite(cell, changes);
                }
            }
        }
        if let Some(row) = table
            .rows
            .iter_mut()
            .find(|r| Some(&r.name) == table.active.as_ref())
        {
            for (i, c) in table.columns.iter().enumerate() {
                if let Column::Param(n) = c
                    && let Some(v) = vars.iter().find(|v| v.name == *n)
                    && self
                        .variables
                        .iter()
                        .find(|o| o.id == v.id)
                        .is_some_and(|o| {
                            parameters::rewrite(&o.expression, changes) != v.expression
                        })
                {
                    Arc::make_mut(row).cells[i] = v.expression.clone();
                }
            }
        }
        validate(vars, table)
    }

    pub(in crate::editor) fn resolve_configuration(
        &self,
        table: &ConfigTable,
        name: &str,
    ) -> Result<Self> {
        validate(&self.variables, table)?;
        self.views.aspects.validate(table)?;
        self.rebuild_row(table, &self.views.aspects, name)
    }
    fn rebuild_row(&self, table: &ConfigTable, aspects: &Aspects, name: &str) -> Result<Self> {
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
        let row = d.configs.active_row().ok_or("Не найдена активная строка")?;
        let mut next = aspects.rebuild(&mut base, row.id, vars, &d)?;
        next.views.aspects = aspects.clone();
        next.views.configs = Some(std::mem::take(&mut d.configs));
        next.check_configurations()?;
        Ok(next)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Table,
    Properties,
    Variants,
}

pub(in crate::editor) struct ConfigPanel {
    revision: u64,
    move_panel: bool,
    table: ConfigTable,
    aspects: Aspects,
    rules: String,
    report: String,
    image: Option<egui::TextureHandle>,
    tab: Tab,
    selected: u64,
    body: Option<u64>,
    copies: usize,
    series_col: usize,
    series: String,
    confirm_drop: bool,
    scroll_to_row: bool,
}
impl ConfigPanel {
    pub(in crate::editor) fn new(doc: &Document) -> Self {
        let table = doc.views.configs.clone().unwrap_or_default();
        Self {
            revision: doc.revision,
            move_panel: false,
            rules: serde_json::to_string_pretty(&table.rules).unwrap_or_default(),
            selected: table
                .active_row()
                .map_or_else(|| table.rows.first().map_or(0, |r| r.id), |r| r.id),
            table,
            aspects: doc.views.aspects.clone(),
            report: String::new(),
            image: None,
            tab: Tab::Table,
            body: doc
                .selected
                .and_then(|i| doc.parts.get(i))
                .or_else(|| doc.parts.first())
                .map(|p| p.spec.model_id),
            copies: 1,
            series_col: 0,
            series: String::new(),
            confirm_drop: false,
            scroll_to_row: false,
        }
    }

    fn begin(doc: &Document, command: &str) -> Result<Self> {
        let mut p = Self::new(doc);
        let fresh = p.table.rows.is_empty();
        if fresh {
            if p.table.columns.is_empty() {
                for v in doc.variables.iter().filter(|v| v.favorite) {
                    p.toggle(v);
                }
            }
            p.add(&doc.variables)?;
            let r = Arc::make_mut(&mut p.table.rows[0]);
            r.name = "Основное".into();
            p.table.active = Some(r.name.clone());
        }
        if p.aspects.empty() {
            let props = p.aspects.capture(doc)?;
            for row in &p.table.rows {
                p.aspects.rows.insert(row.id, props.clone());
            }
        }
        if command == "new_config" {
            p.add(&doc.variables)?;
        }
        if command == "variants" || (command == "new_config" && fresh) {
            p.tab = Tab::Variants;
        }
        Ok(p)
    }

    fn clear(&mut self) {
        self.report.clear();
        self.image = None;
        self.confirm_drop = false;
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
        self.series_col = 0;
        self.clear()
    }
    fn toggle_aspect(&mut self, doc: &Document, col: Aspect) -> Result<()> {
        if let Some(i) = self.aspects.columns.iter().position(|c| c == &col) {
            self.aspects.columns.remove(i);
            for row in self.aspects.rows.values_mut() {
                row.cells.remove(i);
            }
        } else {
            let value = col.read(doc).ok_or("Операция недоступна")?;
            self.aspects.columns.push(col);
            for row in self.aspects.rows.values_mut() {
                row.cells.push(value.clone());
            }
        }
        self.series_col = 0;
        self.clear();
        Ok(())
    }
    fn selected_index(&self) -> usize {
        self.table
            .rows
            .iter()
            .position(|r| r.id == self.selected)
            .unwrap_or(0)
    }
    fn add(&mut self, vars: &[Variable]) -> Result<()> {
        self.duplicate(vars, self.table.active_row().map(|r| r.id), 1)
    }
    fn duplicate(&mut self, vars: &[Variable], source: Option<u64>, count: usize) -> Result<()> {
        if count == 0 || count > config::MAX_ROWS - self.table.rows.len() {
            return Err("Проверьте число строк. Предел — 2000".into());
        }
        let mut design = configured(vars, &self.table)?;
        let cells = match source.and_then(|id| self.table.row(config::RowKey::Id(id))) {
            Some(row) => row.cells.clone(),
            None => capture(vars, &self.table)?,
        };
        let props = source
            .and_then(|id| self.aspects.rows.get(&id))
            .or_else(|| self.aspects.rows.values().next())
            .cloned();
        let names = self
            .table
            .rows
            .iter()
            .map(|r| r.name.as_str())
            .collect::<BTreeSet<_>>();
        let mut n = 1;
        let mut added = Vec::new();
        for _ in 0..count {
            while names.contains(format!("Вариант {n}").as_str()) {
                n += 1;
            }
            added.push(design.add_configuration_row(format!("Вариант {n}"), cells.clone())?);
            n += 1;
        }
        self.selected = added[0];
        if let Some(props) = props {
            for id in added {
                self.aspects.rows.insert(id, props.clone());
            }
        }
        self.table = std::mem::take(&mut design.configs);
        self.scroll_to_row = true;
        self.clear();
        Ok(())
    }
    fn series(&mut self, doc: &Document) -> Result<()> {
        let col = self.series_col;
        let vars = self.table.columns.len();
        if col >= vars
            && !self
                .aspects
                .columns
                .get(col - vars)
                .is_some_and(Aspect::size)
        {
            return Err("Сначала отметьте параметр или размер".into());
        }
        let values = self
            .series
            .split([';', '\n'])
            .map(parameters::decimal)
            .collect::<Vec<_>>();
        if values.iter().any(|v| v.is_empty()) || values.len() > 100 {
            return Err("Введите до 100 значений через точку с запятой".into());
        }
        let start = self.table.rows.len();
        self.duplicate(
            &doc.variables,
            self.table.active_row().map(|r| r.id),
            values.len(),
        )?;
        for (r, value) in self.table.rows[start..].iter_mut().zip(values) {
            if col < vars {
                Arc::make_mut(r).cells[col] = value;
            } else if let Some(data) = self.aspects.rows.get_mut(&r.id) {
                data.cells[col - vars] = Cell::Text(value);
            }
        }
        self.series.clear();
        self.tab = Tab::Table;
        Ok(())
    }
    fn replace(&mut self, vars: &[Variable], i: usize) -> Result<()> {
        let values = capture(vars, &self.table)?;
        Arc::make_mut(&mut self.table.rows[i]).cells = values;
        self.clear();
        Ok(())
    }
    fn remove(&mut self, i: usize) {
        if i == 0 {
            return;
        }
        let row = self.table.rows.remove(i);
        Arc::make_mut(&mut self.table.row_identities).remove(&row.id);
        self.aspects.rows.remove(&row.id);
        if self.table.active.as_ref() == Some(&row.name) {
            self.table.active = Some(self.table.rows[0].name.clone())
        }
        self.selected = self.table.rows[i.min(self.table.rows.len() - 1)].id;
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
        self.aspects.validate(&table)?;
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
            lines.push(match doc.rebuild_row(t, &self.aspects, &row.name) {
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

#[derive(Clone, Copy)]
enum Action {
    Add,
    Duplicate(usize),
    Series,
    Cancel,
    Remove(usize),
    Capture(usize),
    Move(usize, usize),
    Sort(bool),
    Preview(usize),
    Apply(usize),
    Activate(usize),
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
        if matches!(
            action,
            Action::Save
                | Action::Preview(_)
                | Action::Apply(_)
                | Action::Activate(_)
                | Action::Check
        ) {
            for row in self.aspects.rows.values_mut() {
                for (col, cell) in self.aspects.columns.iter().zip(&mut row.cells) {
                    if col.size()
                        && let Cell::Text(text) = cell
                    {
                        *text = parameters::decimal(text);
                    }
                }
            }
        }
        match action {
            Action::Cancel => return Ok(true),
            Action::Add => self.duplicate(
                &e.doc.variables,
                self.table.active_row().map(|r| r.id),
                self.copies,
            )?,
            Action::Duplicate(i) => {
                self.duplicate(&e.doc.variables, Some(self.table.rows[i].id), 1)?
            }
            Action::Series => self.series(&e.doc)?,
            Action::Capture(i) => {
                let data = self.aspects.capture(&e.doc)?;
                self.replace(&e.doc.variables, i)?;
                self.aspects.rows.insert(self.table.rows[i].id, data);
            }
            Action::Remove(i) => self.remove(i),
            Action::Move(i, j) => {
                if i != 0 && j != 0 && i < self.table.rows.len() && j < self.table.rows.len() {
                    self.table.rows.swap(i, j);
                }
                self.clear();
            }
            Action::Sort(desc) => {
                self.table.rows[1..].sort_by_key(|r| r.name.to_lowercase());
                if desc {
                    self.table.rows[1..].reverse();
                }
                self.clear();
            }
            Action::Check => self.report = self.report_all(&e.doc, &self.draft()?)?,
            Action::Preview(i) | Action::Apply(i) | Action::Activate(i) => {
                let t = self.draft()?;
                validate(&e.doc.variables, &t)?;
                let name = &t.rows[i].name;
                let next = e.doc.rebuild_row(&t, &self.aspects, name)?;
                self.report = Self::summary(name, &next);
                if !matches!(action, Action::Preview(_)) {
                    e.commit_configuration(next)?;
                    e.message = self.report.clone();
                    if matches!(action, Action::Apply(_)) {
                        return Ok(true);
                    }
                    self.revision = e.doc.revision;
                    self.selected = t.rows[i].id;
                    self.table = e.doc.views.configs.clone().unwrap();
                    self.aspects = e.doc.views.aspects.clone();
                    return Ok(false);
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
                        crate::view::scene(&parts, Camera::default(), [400, 180], None);
                    self.image =
                        Some(ctx.load_texture("Исполнение", image, egui::TextureOptions::LINEAR));
                } else {
                    self.report.push_str(" · нет видимых тел");
                }
            }
            Action::Save | Action::Drop => {
                let drop = matches!(action, Action::Drop);
                let mut next = e.doc.clone();
                if drop {
                    next.views.configs = None;
                    next.views.aspects = Aspects::default();
                } else {
                    let t = self.draft()?;
                    validate(&next.variables, &t)?;
                    if let Some(name) = &t.active {
                        next = e.doc.rebuild_row(&t, &self.aspects, name)?;
                    } else {
                        next.views.configs = (!t.is_empty()).then_some(t);
                        next.views.aspects = self.aspects.clone();
                    }
                }
                if e.doc.views.configs != next.views.configs
                    || e.doc.views.aspects != next.views.aspects
                {
                    e.commit_configuration(next)?;
                }
                e.message = if drop {
                    "Таблица удалена".into()
                } else {
                    "Таблица сохранена в документе".into()
                };
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
pub(in crate::editor) mod family;
mod panel;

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
