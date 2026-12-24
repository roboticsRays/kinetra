use super::*;
use eframe::egui;
use solidcraft_engine::doc::{
    Document as Design,
    expr::{self, Kind},
};
use std::collections::BTreeSet;
mod formula;
pub(in crate::editor) mod workbook;
mod xlsx;

pub(in crate::editor) fn checkpoint_sheet(vars: &[Variable]) -> Result<Vec<u8>> {
    xlsx::write(vars)
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Variable {
    pub(in crate::editor) id: u64,
    pub(in crate::editor) name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(in crate::editor) favorite: bool,
    pub(in crate::editor) expression: String,
    pub(in crate::editor) unit: String,
    #[serde(default)]
    comment: String,
}
impl Variable {
    pub(super) fn length(id: u64, name: &str, value: &str) -> Self {
        Self {
            id,
            name: name.into(),
            expression: value.into(),
            unit: "mm".into(),
            comment: String::new(),
            favorite: false,
        }
    }
}
pub(super) fn decimal(s: &str) -> String {
    let s = s.trim();
    if !s.contains('(') && s.matches(',').count() == 1 {
        s.replace(',', ".")
    } else {
        s.to_owned()
    }
}
pub(in crate::editor) fn install(vars: &[Variable], doc: &mut Design) -> Result<()> {
    if vars.len() > 256 {
        return Err("Предел — 256 параметров".into());
    }
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for v in vars {
        if v.id == 0
            || v.id > u32::MAX as u64
            || !ids.insert(v.id)
            || !names.insert(v.name.clone())
            || v.name.trim() != v.name
            || v.name.is_empty()
        {
            return Err(format!("Проверьте имя и номер параметра «{}»", v.name).into());
        }
    }
    let mut left: Vec<_> = vars
        .iter()
        .map(|v| (v, expr::references(&decimal(&v.expression))))
        .collect();
    while !left.is_empty() {
        let Some(i) = left
            .iter()
            .position(|(_, refs)| refs.iter().all(|n| !names.contains(n)))
        else {
            return Err(format!(
                "Цикл параметров · {}",
                names.into_iter().collect::<Vec<_>>().join(", ")
            )
            .into());
        };
        let (v, _) = left.remove(i);
        doc.set_param(
            &v.name,
            &decimal(&v.expression),
            Some(&v.unit),
            Some(&v.comment),
        )
        .map_err(|e| {
            let reason = e
                .to_string()
                .replace(
                    "expression: expected a length, got an angle",
                    "вместо длины указан угол",
                )
                .replace(
                    "expression: expected an angle, got a length",
                    "вместо угла указана длина",
                )
                .replace("expression: unknown parameter", "неизвестный параметр");
            format!("{} · {}", v.name, diagnostics::message(&reason))
        })?;
        let n = doc.eval(&v.name, Kind::from_unit(&v.unit))?;
        if !n.is_finite() {
            return Err(format!("Неверное значение {}", v.name).into());
        }
        if v.favorite {
            doc.set_favorite(&v.name, true)?;
        }
        names.remove(&v.name);
    }
    Ok(())
}
pub(super) fn rewrite(s: &str, changes: &[(String, String)]) -> String {
    let mut r = s.to_owned();
    for (a, b) in changes {
        r = expr::rename_reference(&r, a, b)
    }
    r
}
pub(super) fn arguments(v: &mut V, changes: &[(String, String)]) {
    match v {
        V::String(s) => *s = rewrite(s, changes),
        V::Array(a) => {
            for item in a {
                arguments(item, changes)
            }
        }
        V::Object(o) => {
            for (k, arg) in o {
                if !matches!(
                    k.as_str(),
                    "unit"
                        | "name"
                        | "new_name"
                        | "comment"
                        | "text"
                        | "type"
                        | "kind"
                        | "command"
                        | "entity"
                        | "entities"
                        | "constraint"
                        | "curve"
                        | "curves"
                        | "plane"
                        | "axis"
                        | "layer"
                        | "data"
                        | "svg"
                        | "dxf"
                ) {
                    arguments(arg, changes)
                }
            }
        }
        _ => (),
    }
}
impl Book {
    pub(super) fn guard(&self, k: &str, v: &V) -> Result<()> {
        if k.starts_with("parameters.")
            && self.variables.iter().any(|a| {
                let n = a.name.as_str();
                v["name"] == n || v["new_name"] == n || v["changes"].get(n).is_some()
            })
        {
            return Err("Имя занято параметром документа. Используйте «Правка / Параметры документа» или другое имя".into());
        }
        Ok(())
    }
    pub(super) fn install_variables(&self, s: &mut Session) -> Result<()> {
        if !self.variables.is_empty() {
            install(&self.variables, std::sync::Arc::make_mut(&mut s.doc))?;
        }
        Ok(())
    }
    fn rename_inputs(&mut self, changes: &[(String, String)]) {
        if changes.is_empty() {
            return;
        }
        for c in self.clips.iter_mut().filter_map(|c| c.frozen.as_mut()) {
            Rc::make_mut(c).rename(changes);
        }
        self.depth_expr = rewrite(&self.depth_expr, changes);
        self.offset_expr = rewrite(&self.offset_expr, changes);
        for (_, v) in self.ops.iter_mut().chain(&mut self.source_ops) {
            arguments(v, changes)
        }
    }
    pub(in crate::editor) fn resolve_lengths(&self, d: &mut f64, o: &mut f64) -> Result<()> {
        if self.depth_expr.is_empty() && self.offset_expr.is_empty() {
            return Ok(());
        }
        let s = self.replay()?;
        for (v, t) in [(d, &self.depth_expr), (o, &self.offset_expr)] {
            if !t.is_empty() {
                *v = s.doc.eval(&decimal(t), Kind::Length)?;
                if !v.is_finite() {
                    return Err("Ошибка формулы".into());
                }
            }
        }
        Ok(())
    }
}
impl Profile {
    pub(in crate::editor) fn rebase_component(
        &mut self,
        base: usize,
        ids: &[u64],
        vars: &[Variable],
    ) -> Result<()> {
        self.shared = None;
        self.freeze_pulls();
        self.seed(vars);
        for b in self.books_mut() {
            b.source = None;
            // A component import copies the evaluated profile without its
            // source document's standalone sketches.
            b.links.retain(|l| l.sketch_curve.is_none());
            for l in &mut b.links {
                if l.frozen {
                    l.source = usize::MAX;
                    continue;
                }
                l.source_id = *ids.get(l.source).ok_or("Недоступен источник в сборке")?;
                l.source += base;
            }
            if let Some(r) = &mut b.reference
                && let Some(i) = &mut r.source
            {
                r.source_id = *ids.get(*i).ok_or("Недоступно опорное тело")?;
                *i += base;
            }
        }
        Ok(())
    }
    pub(in crate::editor) fn prepare_stages(&mut self) -> Result<()> {
        if self.stage_labels.len() > 128
            || self
                .stage_labels
                .values()
                .flatten()
                .any(|name| name.chars().count() > 80 || name.contains(['\n', '\r']))
        {
            return Err("Проверьте имена операций и групп".into());
        }
        let mut ids = BTreeSet::new();
        for n in self
            .features
            .iter()
            .map(|x| x.id)
            .chain(self.details.iter().map(|x| x.id))
        {
            if n > 0 && !ids.insert(n) {
                return Err("Повторный номер операции".into());
            }
            self.next_stage = self.next_stage.max(n);
        }
        for n in self
            .features
            .iter_mut()
            .map(|x| &mut x.id)
            .chain(self.details.iter_mut().map(|x| &mut x.id))
        {
            if *n == 0 {
                self.next_stage = self
                    .next_stage
                    .checked_add(1)
                    .ok_or("Недопустимый номер операции")?;
                *n = self.next_stage
            }
        }
        self.stage_labels.retain(|id, _| ids.contains(id));
        Ok(())
    }
    fn resolve_details(&mut self) -> Result<()> {
        use crate::editor::{Kind as Operation, detail::Layout2};
        if !self
            .details
            .iter()
            .any(|d| d.expressions.iter().any(|s| !s.is_empty()))
        {
            return Ok(());
        }
        let mut doc = Design::new("Обработки");
        install(&self.variables, &mut doc)?;
        for d in &mut self.details {
            let value = |k: usize, x: &mut f64, kind: Kind| -> Result<()> {
                if !d.expressions[k].is_empty() {
                    let n = doc.eval(&decimal(&d.expressions[k]), kind)?;
                    *x = if kind == Kind::Angle {
                        n.to_degrees()
                    } else {
                        n
                    };
                }
                Ok(())
            };
            let count = |k, n: &mut usize| -> Result<()> {
                let mut x = *n as f64;
                value(k, &mut x, Kind::Unitless)?;
                if !(1.0..=64.).contains(&x) || x.fract() != 0. {
                    return Err("Количество должно быть целым от 1 до 64".into());
                }
                *n = x as usize;
                Ok(())
            };
            match &mut d.kind {
                Operation::Model(_) | Operation::Exclude => {}
                Operation::Finish { size, .. } => value(0, size, Kind::Length)?,
                Operation::Repeat { layout, .. } => match layout {
                    Layout2::Grid { nx, ny, du, dv } => {
                        count(0, nx)?;
                        count(1, ny)?;
                        value(2, du, Kind::Length)?;
                        value(3, dv, Kind::Length)?
                    }
                    Layout2::Mirror { offset, .. } => value(0, offset, Kind::Length)?,
                    Layout2::Polar {
                        count: n,
                        center,
                        angle,
                    } => {
                        count(0, n)?;
                        value(1, angle, Kind::Angle)?;
                        value(2, &mut center[0], Kind::Length)?;
                        value(3, &mut center[1], Kind::Length)?
                    }
                },
            }
        }
        Ok(())
    }
    fn books_mut(&mut self) -> impl Iterator<Item = &mut Book> {
        self.book
            .iter_mut()
            .chain(self.features.iter_mut().filter_map(|f| f.book.as_mut()))
    }
    pub(in crate::editor) fn seed(&mut self, v: &[Variable]) {
        if self.variables != v {
            self.variables = v.to_vec()
        }
        for b in self.books_mut() {
            if b.variables != v {
                b.variables = v.to_vec();
            }
        }
    }
    pub(in crate::editor) fn resolve_values(&mut self) -> Result<()> {
        self.resolve_details()?;
        if self.pull.is_none()
            && let Some(b) = &self.book
        {
            b.resolve_lengths(&mut self.depth, &mut self.offset)?
        }
        for f in &mut self.features {
            if f.pull.is_none()
                && let Some(b) = &f.book
            {
                b.resolve_lengths(&mut f.depth, &mut 0.)?
            }
        }
        self.resolve_pull_values()
    }
    pub(in crate::editor) fn inherit(&mut self, src: &Profile) -> Result<()> {
        let mut b = match &src.book {
            Some(book) => book.clone(),
            None => extrusion::raw_profile(src.clone())?.book.ok_or("Источник без журнала")?,
        };
        let prev = self
            .book
            .as_ref()
            .ok_or("У потребителя отсутствует журнал")?;
        b.depth_expr = prev.depth_expr.clone();
        b.offset_expr = prev.offset_expr.clone();
        b.boundary = prev.boundary.clone();
        b.choices = prev.choices.clone();
        b.region = prev.region;
        self.book = Some(b);
        self.plane = src.plane;
        self.mount = src.mount;
        Ok(())
    }
}
impl File {
    pub(in crate::editor) fn prepare(&mut self) -> Result<()> {
        install(&self.variables, &mut Design::new("Параметры"))?;
        let mut ids = BTreeSet::new();
        for p in self.sketches.iter().chain(&self.profiles) {
            if p.model_id > u32::MAX as u64 || (p.model_id != 0 && !ids.insert(p.model_id)) {
                return Err("Повторный идентификатор объекта".into());
            }
        }
        let mut next = ids.last().copied().unwrap_or(0) + 1;
        for p in self.sketches.iter_mut().chain(&mut self.profiles) {
            if p.model_id == 0 {
                p.model_id = next;
                next += 1;
            }
            p.seed(&self.variables);
            for b in p.books_mut() {
                // Even a current file can have been authored by a script with
                // only a region number. Resolve that hint once, before edits.
                if b.choices.is_empty() && b.region != usize::MAX {
                    let mut s = b.replay()?;
                    let scene = Scene::read(&mut s)?;
                    if let Some(i) = b.selected(&scene) {
                        b.select_region(&scene, i)
                    }
                }
            }
        }
        Ok(())
    }
}
impl Document {
    fn consumers(&self, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        let uses = |s: &str| expr::references(s).iter().any(|a| a == name);
        for var in &self.variables {
            if uses(&var.expression) {
                out.push(format!("Параметр {}", var.name))
            }
        }
        for (prefix, p) in self
            .sketches
            .iter()
            .chain(&self.deferred_sketches)
            .enumerate()
            .map(|(i, p)| (format!("Эскиз {}", i + 1), p))
            .chain(
                self.parts
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (format!("Тело {}", i + 1), &p.spec)),
            )
        {
            for op in p.operations3() {
                let mut v = op.args.clone();
                arguments(&mut v, &[(name.into(), "_dependency_".into())]);
                if v != op.args {
                    out.push(format!("{prefix} · {}", op.title()));
                }
            }
            for (stage, b) in p.book.iter().map(|b| (0, b)).chain(
                p.features
                    .iter()
                    .filter_map(|f| Some((f.id, f.book.as_ref()?))),
            ) {
                for (title, v) in [("глубина", &b.depth_expr), ("смещение", &b.offset_expr)]
                {
                    if uses(v) {
                        out.push(format!("{prefix} · #{stage} · {title}"))
                    }
                }
                for c in &b.clips {
                    if c.frozen.as_ref().is_some_and(|f| f.expressions().any(uses)) {
                        out.push(format!("{prefix} · #{stage} · {} · Вставка", c.paste + 1));
                    }
                }
                for (i, (key, v)) in b.ops.iter().enumerate() {
                    let mut target = v.clone();
                    arguments(&mut target, &[(name.into(), "_dependency_".into())]);
                    if &target != v {
                        out.push(format!("{prefix} · #{stage} · {} · {}", i + 1, label(key)))
                    }
                }
            }
            for d in &p.details {
                if d.expressions.iter().any(|x| uses(x)) {
                    out.push(format!("{prefix} · #{} · {}", d.id, d.title()))
                }
            }
        }
        out
    }
    pub(in crate::editor) fn merge_component_parameters(
        &mut self,
        other: &Self,
    ) -> Result<Vec<u64>> {
        let mut rows = self.variables.clone();
        for v in &other.variables {
            if let Some(prev) = rows.iter().find(|p| p.name == v.name) {
                if prev.unit != v.unit || prev.expression != v.expression {
                    return Err(format!(
                        "Конфликт {} · переименуйте параметр в одном из документов",
                        v.name
                    )
                    .into());
                }
            } else {
                let mut new = v.clone();
                new.id = rows.iter().map(|p| p.id).max().unwrap_or(0) + 1;
                rows.push(new);
            }
        }
        if rows != self.variables {
            *self = self.reparameterize(rows)?;
        }
        Ok((0..other.parts.len())
            .map(|i| self.next_id() + i as u64)
            .collect())
    }
    pub(in crate::editor) fn next_id(&self) -> u64 {
        self.sketches
            .iter()
            .chain(&self.deferred_sketches)
            .chain(self.parts.iter().map(|p| &p.spec))
            .chain(self.deferred.iter().map(|(p, _)| &p.spec))
            .map(|p| p.model_id.max(p.array_link().map_or(0, |a| a.owner)))
            .chain(self.views.empty_patterns.keys().copied())
            .chain(self.dimension_bodies())
            .max()
            .unwrap_or(0)
            + 1
    }
    pub(in crate::editor) fn used_by_body(&self, id: u64) -> bool {
        self.views.empty_patterns.values().any(|d| d.guides.iter().flatten()
            .filter_map(|g| g.binding.as_ref()).any(|b|b.sketch()==Some(id))) || self.parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .any(|p| p.spec.uses_sketch(id))
            || self
                .sketches
                .iter()
                .chain(&self.deferred_sketches)
                .any(|p| p.uses_sketch(id))
    }
    pub(in crate::editor) fn matches_source(&self, p: &Profile, id: u64) -> bool {
        let mut q = p.clone();
        self.sketches
            .iter()
            .find(|s| s.model_id == id)
            .is_some_and(|s| q.inherit(s).is_ok() && q == *p)
    }
    fn prepare_variables(
        &self,
        vars: &mut [Variable],
        design: &mut Design,
    ) -> Result<Vec<(String, String)>> {
        let mut changes = vec![];
        for v in vars.iter() {
            if let Some(a) = self
                .variables
                .iter()
                .find(|a| a.id == v.id && a.name != v.name)
            {
                if self.variables.iter().any(|p| p.name == v.name) {
                    return Err("Имя уже используется. Переименуйте через свободное имя".into());
                }
                changes.push((a.name.clone(), v.name.clone()));
            }
        }
        for v in vars.iter_mut() {
            v.expression = decimal(&rewrite(&v.expression, &changes));
        }
        install(vars, design)?;
        Ok(changes)
    }
    pub(in crate::editor) fn reparameterize(&self, vars: Vec<Variable>) -> Result<Self> {
        self.reparameterize_with(vars, |_| Ok(()))
    }
    // Apply row-specific features before the first rebuild. A disabled feature may
    // be invalid at the new dimensions, even though the complete row is valid.
    pub(super) fn reparameterize_with(
        &self, mut vars: Vec<Variable>, edit: impl Fn(&mut Profile) -> Result<()>,
    ) -> Result<Self> {
        let changes = self.prepare_variables(&mut vars, &mut Design::new("Проверка"))?;
        let mut doc = self.clone();
        doc.revise_configurations(&changes, &vars)?;
        let update = |s: &mut Profile| {
            s.seed(&vars);
            if let Some(op) = &mut s.base {
                arguments(&mut op.args, &changes)
            }
            for f in &mut s.details {
                if let crate::editor::Kind::Model(op) = &mut f.kind {
                    arguments(&mut op.args, &changes)
                }
                for e in &mut f.expressions {
                    *e = rewrite(e, &changes);
                }
            }
            for b in s.books_mut() {
                b.rename_inputs(&changes)
            }
        };
        for p in &mut doc.sketches {
            // Live sketches are validated after the projection sources are ready.
            update(p);
        }
        for p in &mut doc.deferred_sketches {
            update(p);
            p.validate_sketch().map_err(|e| format!("Эскиз #{} · {e}", p.model_id))?;
        }
        doc.variables = vars.clone();
        doc.rebuild_profiles(true, |s| {
            update(s);
            edit(s)
        })?;
        Ok(doc)
    }
}
impl Editor {
    pub(in crate::editor) fn parameter_window(&mut self, ctx: &Context) {
        let Some(mut rows) = self.parameter_panel.take() else {
            return;
        };
        if self.draft.is_some() {
            return;
        }
        let mut open = true;
        let mut apply = false;
        let mut reload = false;
        Window::new("Параметры документа").default_width((ctx.screen_rect().width()-60.).clamp(320.,800.)).default_height(490.).open(&mut open).resizable(true).vscroll(true).show(ctx,|ui|{
            let owner = self.edit_owner().map(str::to_owned);
            ui.horizontal_wrapped(|ui| {
                if ui.link("Параметры и формулы · инструкция со скриншотами").clicked() {
                    self.shell.guide.parameters();
                }
                if let Some(owner) = &owner {
                    ui.strong(format!("Только просмотр · редактирует {owner}"));
                }
            });
            if owner.is_some() {ui.disable();}
            let current=rows==self.doc.variables;
            reload = self.shared_controls(ui, &rows);
            if current && rows!=self.doc.variables {rows=self.doc.variables.clone();}
            if !self.shared_member() && !self.shared_setup_open() && self.workbook_bar(ui, &rows) {
                match self.reload_parameters(){
                    Ok(())=>{rows=self.doc.variables.clone();self.message="Модель обновлена из Excel".into();}
                    Err(e)=>self.message=e.to_string(),
                }
            }
            ui.separator();
            ui.small("Числа допускают запятую. В функциях используйте точку и разделяйте аргументы запятой.");
            let mut edited = false;
            let mut remove=None;
            let mut movement=None;
            let total=rows.len();
            let mut design=Design::new("Значения");
            if let Err(e)=self.doc.prepare_variables(&mut rows.clone(),&mut design){ui.colored_label(ui.colors().error,e.to_string());}
            egui::ScrollArea::both().id_salt("document_parameter_rows").max_height(380.).show(ui,|ui|{
                egui::Grid::new("parameters").striped(true).show(ui,|ui|{
                    for h in ["Имя","Выражение","Ед.","Значение","Комментарий","Избр.","Порядок",""]{ui.strong(h);}ui.end_row();
                    for (i,v) in rows.iter_mut().enumerate(){
                        for (field,s,w) in [("name",&mut v.name,90.),("expression",&mut v.expression,140.),("unit",&mut v.unit,42.)]{
                            let cell = ui.add_sized([w,19.],egui::TextEdit::singleline(s).id(Id::new(("document_parameter",v.id,field))));
                            edited |= cell.changed();
                            if !s.is_empty(){cell.on_hover_text(s.as_str());}
                        }
                        let display = expr::unit_info(&v.unit).and_then(|(kind,scale)| {
                            design.eval(&v.name,kind).ok().map(|x|format!("{:.4}", x/scale))
                        });
                        let number=display.as_deref().unwrap_or("—");
                        if self.shared_id(v.id) {
                            ui.colored_label(ui.visuals().hyperlink_color,format!("{number} · общ.")).on_hover_text("Общий параметр проекта");
                        } else {ui.label(number);}
                        let note = ui.add_sized([180., 19.], egui::TextEdit::singleline(&mut v.comment).id(Id::new(("document_parameter",v.id,"comment"))));
                        edited |= note.changed();
                        if !v.comment.is_empty() { note.on_hover_text(&v.comment); }
                        edited |= ui.checkbox(&mut v.favorite,"").on_hover_text("Избранный параметр").changed();
                        ui.horizontal(|ui|{
                            if ui.add_enabled(i>0,Button::new("Выше").small()).clicked(){movement=Some((i,i-1));}
                            if ui.add_enabled(i+1<total,Button::new("Ниже").small()).clicked(){movement=Some((i,i+1));}
                        });
                        if ui.small_button("×").clicked(){remove=Some(i)}ui.end_row();
                    }
                });
            });
            if let Some(i)=remove{rows.remove(i); edited = true;}
            if let Some((a,b))=movement{rows.swap(a,b);edited=true;}
            ui.collapsing("Обмен таблицей · CSV и JSON",|ui|{
                ui.small("Вставьте таблицу или скопируйте выгрузку. Импорт изменит черновик. Для сохранения нажмите «Перестроить всё».");
                ui.horizontal_wrapped(|ui|{
                    for format in ["csv","json"]{
                        if ui.button(format!("Выгрузить {}",format.to_uppercase())).clicked(){
                            match export_table(&rows,format){
                                Ok(s)=>{self.parameter_text=s;self.message.clear();}
                                Err(err)=>self.message=err.to_string()
                            }
                        }
                    }
                    if ui.button("Импортировать текст").clicked(){
                        let first=self.doc.variables.iter().map(|p|p.id).max().unwrap_or(0)+1;
                        match import_table(&rows,&self.parameter_text,first){
                            Ok(next)=>{rows=next;edited=true;}
                            Err(err)=>self.message=err.to_string()
                        }
                    }
                });
                ScrollArea::vertical().id_salt("exchange").max_height(100.).show(ui,|ui|{
                    ui.add(TextEdit::multiline(&mut self.parameter_text).code_editor().desired_rows(3).desired_width(f32::INFINITY).char_limit(1_000_000));
                });
            });
            ui.collapsing("Где используются параметры",|ui|{for p in &self.doc.variables{ui.collapsing(&p.name,|ui|{for item in self.doc.consumers(&p.name){ui.label(item);}});}});
            ui.horizontal(|ui|{
                if ui.button("+ Параметр").clicked(){
                    let mut id=rows.iter().chain(&self.doc.variables).map(|p|p.id).max().unwrap_or(0)+1;
                    while rows.iter().chain(&self.doc.variables).any(|p|p.name==format!("P{id}")) {id+=1;}
                    rows.push(Variable::length(id,&format!("P{id}"),"10"));
                    edited = true;
                }
                apply=ui.button("Перестроить всё").clicked();
            });
            if edited {
                if self.begin_edit() { self.message.clear(); }
                else {rows=self.doc.variables.clone(); apply=false;}
            }
            ui.label(&self.message);
        });
        if reload {
            match self.reload_shared(true) {
                Ok(()) => {
                    rows = self.doc.variables.clone();
                    self.message = "Проект обновлён из Excel".into();
                }
                Err(e) => self.message = e.to_string(),
            }
        } else if apply {
            match self.doc.reparameterize(rows.clone()) {
                Ok(doc) => {
                    if doc.variables != self.doc.variables {
                        match self.apply_shared_edits(&doc) {
                            Ok(true)=>return,
                            Ok(false)=>(),
                            Err(e)=>{self.message=e.to_string();self.parameter_panel=Some(rows);return;}
                        }
                        let rev = self.doc.revision;
                        self.change(doc);
                        if self.doc.revision == rev {
                            self.parameter_panel = Some(rows);
                            return;
                        }
                    }
                    self.message = "Параметры проверены".into();
                    return;
                }
                Err(e) => { self.offer_binding(&*e); self.message = e.to_string(); },
            }
        }
        if open {
            self.parameter_panel = Some(rows)
        } else if let Some(p) = &mut self.folder {
            p.shared.close_setup();
        }
    }
}
fn parameter_session(rows: &[Variable]) -> Result<Box<Session>> {
    solidcraft_engine::cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
    let mut design = Design::new("Параметры");
    install(rows, &mut design)?;
    for pair in rows.windows(2) {
        design.move_user_param(&pair[1].name, &pair[0].name, true)?;
    }
    Ok(Box::new(Session::new(design)))
}
fn export_table(rows: &[Variable], format: &str) -> Result<String> {
    let out = parameter_session(rows)?.execute("parameters.export", &json!({"format":format}))?;
    Ok(out["text"].as_str().ok_or("Нет таблицы")?.to_owned())
}
// The engine imports values, units and comments but ignores the optional
// favorite column it exports. Read just that metadata after its validation.
fn favorites(text: &str) -> Result<std::collections::BTreeMap<String, bool>> {
    let mut flags = std::collections::BTreeMap::new();
    if text.trim_start().starts_with('[') {
        for row in serde_json::from_str::<Vec<V>>(text)? {
            if let (Some(name), Some(flag)) = (row["name"].as_str(), row["favorite"].as_bool()) {
                flags.insert(name.to_owned(), flag);
            }
        }
    } else {
        fn fields(s: &str, delimiter: char) -> impl Iterator<Item = &str> {
            let mut quoted = false;
            s.split(move |c| {
                if c == '"' {
                    quoted = !quoted;
                }
                !quoted && c == delimiter
            })
        }
        let mut lines = fields(text.trim_start_matches('\u{feff}'), '\n');
        let header = fields(lines.next().unwrap_or_default(), ',')
            .map(|s| s.trim().trim_matches('"').to_ascii_lowercase())
            .collect::<Vec<_>>();
        let col = |key: &str| header.iter().position(|v| v == key);
        if let (Some(n), Some(f)) = (col("name"), col("favorite")) {
            for line in lines {
                let get = |i| {
                    fields(line, ',')
                        .nth(i)
                        .unwrap_or_default()
                        .trim()
                        .trim_matches('"')
                        .trim()
                };
                if let Ok(value) = get(f).to_ascii_lowercase().parse::<bool>() {
                    flags.insert(get(n).to_owned(), value);
                }
            }
        }
    }
    Ok(flags)
}
fn import_table(rows: &[Variable], text: &str, first_free: u64) -> Result<Vec<Variable>> {
    if text.trim().is_empty() || text.len() > 1_000_000 {
        return Err("Вставьте CSV или JSON до 1 МБ".into());
    }
    let mut session = parameter_session(rows)?;
    session.execute("parameters.import", &json!({"text":text}))?;
    let flags = favorites(text)?;
    let mut next = first_free.max(rows.iter().map(|p| p.id).max().unwrap_or(0) + 1);
    let mut result = Vec::new();
    for row in session
        .doc
        .param_rows()
        .into_iter()
        .filter(|v| v.source == "user")
    {
        if row.text.is_some() {
            return Err("Ожидаются числовые параметры".into());
        }
        let id = rows
            .iter()
            .find(|p| p.name == row.name)
            .map(|p| p.id)
            .unwrap_or_else(|| {
                next += 1;
                next - 1
            });
        result.push(Variable {
            id,
            favorite: flags.get(&row.name).copied().unwrap_or(row.favorite),
            name: row.name,
            expression: row.expression,
            unit: row.unit,
            comment: row.comment,
        });
    }
    install(&result, &mut Design::new("Проверка"))?;
    Ok(result)
}
impl Document {
    pub(in crate::editor) fn parameter_report(&self, key: &str, args: &V) -> Result<V> {
        if matches!(key, "parameters.graph" | "parameters.complete") {
            let mut session = parameter_session(&self.variables)?;
            let mut output = session.execute(key, args)?;
            if key == "parameters.graph" {
                output["consumers"] = V::Object(
                    self.variables
                        .iter()
                        .map(|p| (p.name.clone(), json!(self.consumers(&p.name))))
                        .collect(),
                );
            }
            return Ok(output);
        }
        let cases: Vec<V> = match key {
            "inspect.parameter_sweep" => {
                let name = args["parameter"].as_str().ok_or("Укажите имя параметра")?;
                if !self.variables.iter().any(|v| v.name == name) {
                    return Err("Неизвестный параметр".into());
                }
                let values = if let Some(v) = args.get("values") {
                    v.as_array()
                        .filter(|v| (1..=200).contains(&v.len()))
                        .ok_or("Укажите от 1 до 200 значений")?
                        .clone()
                } else {
                    let from = args["from"].as_f64().ok_or("Укажите начало диапазона")?;
                    let to = args["to"].as_f64().ok_or("Укажите конец диапазона")?;
                    let n = args
                        .get("steps")
                        .map_or(Some(10), V::as_u64)
                        .filter(|i| (1..=199).contains(i))
                        .ok_or("Число шагов от 1 до 199")?;
                    (0..=n)
                        .map(|i| json!(from + (to - from) * (i as f64 / n as f64)))
                        .collect()
                };
                values
                    .into_iter()
                    .map(|x| json!({"name":x.to_string(),"value":x,"set":{(name):x}}))
                    .collect()
            }
            "inspect.parameter_variants" => args["variants"]
                .as_array()
                .filter(|v| (1..=12).contains(&v.len()))
                .ok_or("Укажите от 1 до 12 вариантов")?
                .clone(),
            _ => return Err("Нет такой проверки".into()),
        };
        let stats = |doc: &Document| json!({"bodies":doc.parts.len(),"volume_mm3":doc.parts.iter().map(|p|p.volume).sum::<f64>()});
        let mut results = vec![];
        let mut passed = 0;
        for mut case in cases {
            let set = case["set"]
                .as_object()
                .filter(|s| (1..=16).contains(&s.len()))
                .ok_or("Нужно от 1 до 16 параметров")?;
            if !case["name"].as_str().is_some_and(|s| !s.trim().is_empty()) {
                return Err("Задайте имя варианта".into());
            }
            let mut rows = self.variables.clone();
            for (name, value) in set {
                let p = rows
                    .iter_mut()
                    .find(|p| p.name == *name)
                    .ok_or_else(|| format!("Нет параметра {name}"))?;
                p.expression = match value {
                    V::Number(n) => n.to_string(),
                    V::String(s) => s.clone(),
                    _ => return Err("Нужно число или выражение".into()),
                };
            }
            let start = std::time::Instant::now();
            match self.reparameterize(rows) {
                Ok(doc) => {
                    case["ok"] = json!(true);
                    case["result"] = stats(&doc);
                    passed += 1;
                }
                Err(e) => {
                    case["ok"] = json!(false);
                    case["error"] = json!(e.to_string());
                }
            }
            case["ms"] = json!(start.elapsed().as_secs_f64() * 1000.);
            results.push(case);
        }
        Ok(
            json!({"baseline":stats(self),"results":results,"summary":{"values":results.len(),"ok":passed,"failed":results.len()-passed}}),
        )
    }
}
#[test]
fn parameter_exchange_order_and_favorites() {
    let mut a = Variable::length(7, "Width3", "24");
    a.favorite = true;
    a.comment = "Размер, мм".into();
    let b = Variable::length(8, "Half3", "Width3 / 2");
    let rows = vec![b, a];
    for format in ["csv", "json"] {
        let text = export_table(&rows, format).unwrap();
        let data = import_table(&[], &text, 11).unwrap();
        assert_eq!(data.len(), 2);
        let x = data.iter().find(|p| p.name == "Width3").unwrap();
        assert!(x.favorite);
        assert_eq!(x.comment, "Размер, мм");
        assert_eq!(data[0].name, "Half3");
        assert_eq!(data[0].id, 11);
        assert!(import_table(&rows, "name,expression\nWidth3,not_existing", 42).is_err());
    }
    let mut doc = Document::default();
    doc.variables = rows;
    assert!(
        !doc.parameter_report("parameters.graph", &json!({}))
            .unwrap()["edges"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        !doc.parameter_report("parameters.complete", &json!({"prefix":"Wid"}))
            .unwrap()["suggestions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
