//! Values belonging to the desktop model, keyed by stable row, body and stage IDs.
//! The kernel table continues to own parameter expressions, rules and identities.
use super::*;
use crate::editor::Kind as Operation;
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Field {
    Visible,
    Material,
    Appearance,
    Code,
    Description,
    Dimension(String),
    Depth,
    Finish,
    Suppressed,
}
use Field::*;

const SIZES: &[(&str, &str)] = &[
    ("length", "Длина"),
    ("width", "Ширина"),
    ("height", "Высота"),
    ("radius", "Радиус"),
    ("top_radius", "Верхний радиус"),
    ("major", "Большой радиус"),
    ("minor", "Малый радиус"),
    ("diameter", "Диаметр"),
    ("section_size", "Сечение"),
    ("thickness", "Толщина"),
    ("distance", "Расстояние"),
    ("offset", "Смещение"),
    ("spacing", "Шаг"),
    ("margin", "Припуск"),
    ("wall", "Стенка"),
];

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) struct Aspect {
    pub body: u64,
    pub stage: u64,
    pub field: Field,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Cell {
    Text(String),
    Flag(bool),
    Stock(Option<(String, f64)>),
    Look(Option<(String, [u8; 4])>),
}
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
pub(super) struct Properties {
    pub code: String,
    pub description: String,
    pub cells: Vec<Cell>,
}
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
pub(in crate::editor) struct Aspects {
    pub(super) columns: Vec<Aspect>,
    pub(super) rows: BTreeMap<u64, Properties>,
}

fn length(b: &Option<Book>, p: &Option<extrusion::Params>, depth: f64) -> Option<String> {
    let value = match p {
        Some(p) => p.configuration_length()?,
        None => depth,
    };
    Some(
        b.as_ref()
            .map(|b| &b.depth_expr)
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| value.to_string()),
    )
}
fn set_length(
    b: &mut Option<Book>,
    p: &mut Option<extrusion::Params>,
    depth: &mut f64,
    text: &str,
    design: &Design,
) -> Result<()> {
    let n = design.eval(text, expr::Kind::Length)?;
    if let Some(p) = p {
        p.set_configuration_length(n)?
    } else {
        *depth = n
    }
    if let Some(b) = b {
        b.depth_expr = if text.parse::<f64>().is_ok() {
            String::new()
        } else {
            text.into()
        };
    }
    Ok(())
}

impl Aspect {
    pub fn choices(s: &Profile) -> Vec<Self> {
        let mut items = vec![];
        let mut add = |stage, field| {
            items.push(Aspect {
                body: s.model_id,
                stage,
                field,
            })
        };
        for f in [Visible, Material, Appearance, Code, Description] {
            add(0, f);
        }
        let mut op_sizes = |stage, op: &model3::Op| {
            for &(key, _) in SIZES {
                if matches!(op.args.get(key), Some(V::Number(_) | V::String(_))) {
                    add(stage, Dimension(key.into()));
                }
            }
        };
        if let Some(op) = &s.base {
            op_sizes(0, op);
        }
        for d in &s.details {
            if let Operation::Model(op) = &d.kind {
                op_sizes(d.id, op);
            }
        }
        if s.base.is_none() && length(&s.book, &s.pull, s.depth).is_some() {
            add(0, Depth);
        }
        for f in &s.features {
            if length(&f.book, &f.pull, f.depth).is_some() {
                add(f.id, Depth);
            }
            add(f.id, Suppressed);
        }
        for d in &s.details {
            if matches!(d.kind, Operation::Finish { .. }) {
                add(d.id, Finish);
            }
            add(d.id, Suppressed);
        }
        items
    }
    pub fn title(&self) -> &str {
        match &self.field {
            Visible => "Видимость",
            Material => "Материал",
            Appearance => "Цвет",
            Code => "Обозначение",
            Description => "Примечание",
            Depth => "Глубина",
            Finish => "Размер",
            Suppressed => "Подавить",
            Dimension(key) => SIZES.iter().find(|v| v.0 == key).map_or("Размер", |v| v.1),
        }
    }
    pub fn source(&self, doc: &Document) -> String {
        let Some(i) = doc.parts.iter().position(|p| p.spec.model_id == self.body) else {
            return format!("Тело #{}", self.body);
        };
        let name = doc.name(i);
        if self.stage == 0 {
            return name;
        }
        let s = &doc.parts[i].spec;
        let op = s
            .details
            .iter()
            .find(|d| d.id == self.stage)
            .map(|d| d.title())
            .or_else(|| {
                s.features
                    .iter()
                    .find(|f| f.id == self.stage)
                    .map(|f| f.name().to_owned())
            })
            .unwrap_or_default();
        format!("{name} · {op} #{}", self.stage)
    }
    pub fn size(&self) -> bool {
        matches!(self.field, Dimension(_) | Depth | Finish)
    }
    pub fn read(&self, doc: &Document) -> Option<Cell> {
        let (i, p) = doc
            .parts
            .iter()
            .enumerate()
            .find(|(_, p)| p.spec.model_id == self.body)?;
        let s = &p.spec;
        let stage = self.stage;
        let feature = s.features.iter().position(|f| f.id == stage);
        let detail = s.details.iter().find(|d| d.id == stage);
        Some(match &self.field {
            Visible => Cell::Flag(!doc.user_hidden(i)),
            Material => Cell::Stock(doc.views.materials.get(&self.body).cloned()),
            Appearance => Cell::Look(doc.body_look(self.body)),
            Code => Cell::Text(s.component.code.clone()),
            Description => Cell::Text(s.component.remark.clone()),
            Suppressed => Cell::Flag(if let Some(k) = feature {
                s.suppressed.contains(&k)
            } else {
                detail?.disabled
            }),
            Dimension(key) => {
                let op = if stage == 0 {
                    s.base.as_ref()?
                } else if let Operation::Model(op) = &detail?.kind {
                    op
                } else {
                    return None;
                };
                let v = op.args.get(key)?;
                Cell::Text(match v {
                    V::String(s) => s.clone(),
                    V::Number(n) => n.to_string(),
                    _ => return None,
                })
            }
            Finish => {
                let d = detail?;
                let Operation::Finish { size, .. } = &d.kind else {
                    return None;
                };
                Cell::Text(if d.expressions[0].is_empty() {
                    size.to_string()
                } else {
                    d.expressions[0].clone()
                })
            }
            Depth => Cell::Text(if stage == 0 && s.base.is_none() {
                length(&s.book, &s.pull, s.depth)?
            } else {
                let f = &s.features[feature?];
                length(&f.book, &f.pull, f.depth)?
            }),
        })
    }

    fn set_profile(&self, s: &mut Profile, cell: &Cell, design: &Design) -> Result<()> {
        let id = self.stage;
        let missing = "Операция конфигурации больше не существует";
        match (&self.field, cell) {
            (Code, Cell::Text(v)) => s.component.code = v.clone(),
            (Description, Cell::Text(v)) => s.component.remark = v.clone(),
            (Suppressed, Cell::Flag(value)) => {
                if let Some(k) = s.features.iter().position(|f| f.id == id) {
                    s.suppressed.retain(|i| *i != k);
                    if *value {
                        s.suppressed.push(k);
                    }
                } else {
                    s.details
                        .iter_mut()
                        .find(|d| d.id == id)
                        .ok_or(missing)?
                        .disabled = *value;
                }
            }
            (Dimension(key), Cell::Text(value)) => {
                let op = if id == 0 {
                    s.base.as_mut().ok_or(missing)?
                } else {
                    let d = s.details.iter_mut().find(|d| d.id == id).ok_or(missing)?;
                    let Operation::Model(op) = &mut d.kind else {
                        return Err(missing.into());
                    };
                    op
                };
                let n = design.eval(value, expr::Kind::Length)?;
                let slot = op.args.get_mut(key).ok_or(missing)?;
                *slot = if value.parse::<f64>().is_ok() {
                    json!(n)
                } else {
                    V::String(value.clone())
                };
            }
            (Depth, Cell::Text(value)) => {
                if id == 0 {
                    set_length(&mut s.book, &mut s.pull, &mut s.depth, value, design)?;
                } else {
                    let f = s.features.iter_mut().find(|f| f.id == id).ok_or(missing)?;
                    set_length(&mut f.book, &mut f.pull, &mut f.depth, value, design)?;
                }
            }
            (Finish, Cell::Text(value)) => {
                let d = s.details.iter_mut().find(|d| d.id == id).ok_or(missing)?;
                d.expressions[0] = value.clone();
            }
            (Visible | Material | Appearance, _) => {}
            _ => return Err("Проверьте тип значения в таблице".into()),
        }
        Ok(())
    }
}

impl Aspects {
    pub(in crate::editor) fn empty(&self) -> bool {
        self.rows.is_empty() && self.columns.is_empty()
    }
    pub fn validate(&self, t: &ConfigTable) -> Result<()> {
        if self.empty() {
            return Ok(());
        }
        let invalid = "Некорректные столбцы или свойства конфигурации";
        if t.columns.len() + self.columns.len() > config::MAX_COLUMNS
            || self.columns.iter().collect::<BTreeSet<_>>().len() != self.columns.len()
            || self.rows.len() != t.rows.len()
            || t.rows.is_empty()
        {
            return Err(invalid.into());
        }
        let text = |s: &str| s.len() <= 4096 && !s.chars().any(char::is_control);
        for col in &self.columns {
            if col.body == 0
                || match &col.field {
                    Dimension(key) => !SIZES.iter().any(|v| v.0 == key),
                    Depth => false,
                    Suppressed | Finish => col.stage == 0,
                    _ => col.stage != 0,
                }
            {
                return Err(invalid.into());
            }
        }
        for r in &t.rows {
            let row = self.rows.get(&r.id).ok_or(invalid)?;
            if row.cells.len() != self.columns.len() || !text(&row.code) || !text(&row.description)
            {
                return Err(invalid.into());
            }
            for (col, v) in self.columns.iter().zip(&row.cells) {
                let ok = match (&col.field, v) {
                    (Code | Description, Cell::Text(s)) => text(s),
                    (Dimension(_) | Depth | Finish, Cell::Text(s)) => {
                        text(s) && !s.trim().is_empty()
                    }
                    (Visible | Suppressed, Cell::Flag(_)) => true,
                    (Material, Cell::Stock(m)) => m.as_ref().is_none_or(|(s, rho)| {
                        text(s)
                            && !s.trim().is_empty()
                            && s.len() <= 120
                            && (0.01..=50000.).contains(rho)
                    }),
                    (Appearance, Cell::Look(l)) => l.as_ref().is_none_or(|(s, _)| {
                        text(s) && !s.trim().is_empty() && s.chars().count() <= 96
                    }),
                    _ => false,
                };
                if !ok {
                    return Err(format!("«{}» · проверьте поле «{}»", r.name, col.title()).into());
                }
            }
        }
        Ok(())
    }

    pub(super) fn capture(&self, doc: &Document) -> Result<Properties> {
        Ok(Properties {
            code: doc.drawing.code.clone(),
            description: doc.drawing.note.clone(),
            cells: self
                .columns
                .iter()
                .map(|c| {
                    c.read(doc)
                        .ok_or_else(|| format!("{} · нет операции", c.source(doc)))
                })
                .collect::<std::result::Result<_, _>>()?,
        })
    }
    pub fn rebuild(
        &self,
        base: &mut Document,
        id: u64,
        vars: Vec<Variable>,
        design: &Design,
    ) -> Result<Document> {
        base.views.aspects = Self::default();
        if self.empty() {
            return base.reparameterize(vars);
        }
        let row = self.rows.get(&id).ok_or("Отсутствует строка свойств")?;
        base.drawing.code = row.code.clone();
        base.drawing.note = row.description.clone();
        for (c, v) in self.columns.iter().zip(&row.cells) {
            let i = base
                .parts
                .iter()
                .position(|p| p.spec.model_id == c.body)
                .ok_or_else(|| {
                    format!(
                        "Тело #{} недоступно. Удалите столбец или верните тело в модель",
                        c.body
                    )
                })?;
            if c.read(base).is_none() {
                return Err(format!("{} · операция недоступна", c.source(base)).into());
            }
            match v {
                Cell::Flag(visible) if c.field == Visible => {
                    base.hidden.retain(|k| *k != i);
                    base.join_hidden.remove(&c.body);
                    if !visible {
                        base.hidden.push(i);
                    }
                }
                Cell::Stock(m) => {
                    if let Some(value) = m {
                        base.views.materials.insert(c.body, value.clone());
                    } else {
                        base.views.materials.remove(&c.body);
                    }
                }
                Cell::Look(l) => base.set_body_look(c.body, l.clone()),
                _ => {}
            }
        }
        base.sync_join_visibility();
        if base.selected.is_some_and(|i| base.hidden.contains(&i)) {
            base.selected = (0..base.parts.len()).find(|i| !base.hidden.contains(i));
        }
        base.reparameterize_with(vars, |s| {
            let id = s.model_id;
            for (c, v) in self
                .columns
                .iter()
                .zip(&row.cells)
                .filter(|(c, _)| c.body == id)
            {
                c.set_profile(s, v, design)
                    .map_err(|e| format!("{} · {} · {e}", c.source(base), c.title()))?
            }
            Ok(())
        })
    }
}

impl Document {
    // When the user edits the active model outside the table, only update the
    // columns actually touched. Re-capturing the whole row would erase formulas.
    pub(in crate::editor) fn track_configuration_edits(&mut self, old: &Self) -> Result<()> {
        if self.views.aspects.empty()
            || old.views.aspects != self.views.aspects
            || self.views.configs != old.views.configs
            || self.views.build.at.is_some()
            || old.views.build.at.is_some()
        {
            return Ok(());
        }
        let Some(t) = self.views.configs.as_ref() else {
            return Ok(());
        };
        let active = t.active_row().map(|r| r.id);
        let mut data = std::mem::take(&mut self.views.aspects);
        for i in (0..data.columns.len()).rev() {
            let c = &data.columns[i];
            let Some(before) = c.read(old) else { continue };
            match c.read(self) {
                Some(after) if after != before => {
                    if let Some(row) = active.and_then(|id| data.rows.get_mut(&id)) {
                        row.cells[i] = after;
                    }
                }
                None if !self.deferred.iter().any(|(p, _)| p.spec.model_id == c.body) => {
                    // A removed body ID may later be reused. Do not bind a new
                    // part to that stale column. Undo restores the whole table.
                    data.columns.remove(i);
                    for row in data.rows.values_mut() {
                        row.cells.remove(i);
                    }
                }
                _ => {}
            }
        }
        if let Some(row) = active.and_then(|id| data.rows.get_mut(&id)) {
            if old.drawing.code != self.drawing.code {
                row.code = self.drawing.code.clone();
            }
            if old.drawing.note != self.drawing.note {
                row.description = self.drawing.note.clone();
            }
        }
        self.views.aspects = data;
        self.views.aspects.validate(t)
    }
}
