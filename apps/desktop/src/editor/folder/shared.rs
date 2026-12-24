//! The project owns one parameter table. Membership and stable row IDs live
//! in the project index, never in an absolute path provided by a workbook.
use super::*;
use atelier::Variable;
use atelier::parameters::{checkpoint_sheet, workbook};
use std::collections::BTreeSet;
#[cfg(test)]
mod tests;
mod ui;
mod updates;

pub(in crate::editor) const BOOK: &str = "Параметры проекта.xlsx";
pub(super) const INDEX_LIMIT: u64 = 8_000_000;
type Hash = storage::Hash;
// Global Excel ID -> document ID. A part can have unrelated local parameters
// with exactly the same numeric IDs as rows of the shared sheet.
type Ids = BTreeMap<u64, u64>;
#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct Links {
    rows: Vec<Variable>,
    members: BTreeMap<String, Ids>,
}
impl Links {
    pub(super) fn empty(&self) -> bool {
        self.members.is_empty() && self.rows.is_empty()
    }
    fn check(&self) -> Result<()> {
        if self.empty() {
            return Ok(());
        }
        if self.members.is_empty() || self.rows.is_empty() || self.members.len() > 1024 {
            return Err("Проверьте состав общей таблицы проекта".into());
        }
        atelier::parameters::install(
            &self.rows,
            &mut solidcraft_engine::doc::Document::new("Проект"),
        )?;
        for (name, map) in &self.members {
            if !cad_name(name)
                || map.len() != self.rows.len()
                || map.values().collect::<BTreeSet<_>>().len() != map.len()
                || self.rows.iter().any(|v| !map.contains_key(&v.id))
            {
                return Err(format!("Повреждены связи параметров · {name}").into());
            }
        }
        Ok(())
    }
    fn check_doc(&self, name: &str, doc: &Document) -> Result<()> {
        let Some(map) = self.members.get(name) else {
            return Ok(());
        };
        for r in &self.rows {
            let mut local = r.clone();
            local.id = map[&r.id];
            if !doc.variables.contains(&local) {
                return Err(format!(
                    "{name} · изменён общий параметр «{}». Используйте «Параметры документа»",
                    r.name
                )
                .into());
            }
        }
        Ok(())
    }
}

pub(in crate::editor) struct State {
    index: Manifest,
    index_hash: Hash,
    excel: Option<(Hash, Vec<Variable>)>,
    pub(super) dirty: bool,
    membership_edited: bool,
    snapshot_only: bool,
    setup: Option<ui::Setup>,
    pub(super) warning: String,
}
pub(super) struct Saved {
    index: Hash,
    book: Hash,
}
impl State {
    pub(super) fn new(index: Manifest, index_hash: Hash) -> Self {
        Self {
            index,
            index_hash,
            excel: None,
            dirty: false,
            membership_edited: false,
            snapshot_only: false,
            setup: None,
            warning: String::new(),
        }
    }
    fn links(&self) -> &Links {
        &self.index.parameters
    }
    pub(in crate::editor) fn contains(&self, name: &str) -> bool {
        self.links().members.contains_key(name)
    }
    pub(in crate::editor) fn version(&self) -> (Hash, Option<Hash>) {
        (self.index_hash, self.excel.as_ref().map(|(h, _)| *h))
    }
    pub(super) fn compatible(&self, other: &Self) -> bool {
        // Excel-only updates can make all geometry dirty for persistence
        // without any local edits to the project table.
        !self.dirty
            || (!self.membership_edited && !self.book_changed())
            || self.links() == other.links()
    }
    pub(super) fn available(&self) -> bool {
        !self.snapshot_only
    }
    pub(super) fn protects_draft(
        &self,
        previous: &Self,
        name: &str,
        base: &Document,
        local: &Document,
    ) -> bool {
        let previous_ids = previous
            .links()
            .members
            .get(name)
            .filter(|_| previous.links().check_doc(name, local).is_ok());
        self.links().members.get(name).is_some_and(|map| {
            self.links().rows.iter().any(|r| {
                let id = map[&r.id];
                if previous_ids.and_then(|ids| ids.get(&r.id)) == Some(&id) {
                    return false;
                }
                let before = base.variables.iter().find(|v| v.id == id);
                let current = local.variables.iter().find(|v| v.id == id);
                let mut projected = r.clone();
                projected.id = id;
                before != current && current != Some(&projected)
            })
        })
    }
    pub(super) fn overlay(&self, name: &str, doc: &Document) -> Result<Document> {
        let Some(map) = self.links().members.get(name) else {
            return Ok(doc.clone());
        };
        if self.links().check_doc(name, doc).is_ok() {
            return Ok(doc.clone());
        }
        let mut rows = doc.variables.clone();
        for r in &self.links().rows {
            let mut local = r.clone();
            local.id = map[&r.id];
            if let Some(i) = rows.iter().position(|v| v.id == local.id) {
                rows[i] = local;
            } else {
                rows.push(local);
            }
        }
        let mut updated = doc.reparameterize(rows)?;
        validate(&mut updated, doc)?;
        self.links().check_doc(name, &updated)?;
        Ok(updated)
    }
    pub(in crate::editor) fn close_setup(&mut self) {
        self.setup = None;
    }
    fn book_changed(&self) -> bool {
        self.excel
            .as_ref()
            .is_none_or(|(_, old)| old != &self.links().rows)
    }
    fn index_bytes(&self) -> Result<Vec<u8>> {
        let data = serde_json::to_vec_pretty(&self.index)?;
        if data.len() as u64 > INDEX_LIMIT {
            return Err("Слишком большая таблица связей проекта".into());
        }
        Ok(data)
    }
    pub(super) fn stage(&self, root: &Path, batch: &mut storage::Batch) -> Result<Option<Saved>> {
        if self.snapshot_only {
            return Err("Сначала исправьте общую книгу и обновите проект из Excel".into());
        }
        if self.links().empty() {
            batch.depend_on(root.join(INDEX), self.index_hash);
            return Ok(None);
        }
        let book = root.join(BOOK);
        let index = root.join(INDEX);
        let old = self.excel.as_ref().map(|(h, _)| *h);
        if storage::current(&book)? != old {
            return Err(
                format!("Книга «{BOOK}» изменена. Обновите общие параметры из Excel.").into(),
            );
        }
        if !self.dirty {
            batch.depend_on(index, self.index_hash);
            batch.depend_on(book, old.ok_or("Отсутствует общая книга")?);
            return Ok(None);
        }
        let book_hash = if self.book_changed() {
            let data = checkpoint_sheet(&self.links().rows)?;
            batch.add(&book, &data, old)?;
            storage::digest(&data)
        } else {
            let hash = old.unwrap();
            batch.depend_on(book, hash);
            hash
        };
        let data = self.index_bytes()?;
        batch.add(&index, &data, Some(self.index_hash))?;
        Ok(Some(Saved {
            index: storage::digest(&data),
            book: book_hash,
        }))
    }
    pub(super) fn saved(&mut self, saved: Option<Saved>) {
        if let Some(s) = saved {
            self.index_hash = s.index;
            self.excel = Some((s.book, self.links().rows.clone()));
            self.dirty = false;
            self.membership_edited = false;
            self.warning.clear();
        }
    }
    pub(super) fn stage_member(
        &self,
        batch: &mut storage::Batch,
        path: &Path,
        doc: &Document,
        baseline: &storage::Baseline,
        hash: Hash,
    ) -> Result<storage::Baseline> {
        self.links()
            .check_doc(filename(&path.to_string_lossy()), doc)?;
        if let Some((hash, _)) = &baseline.workbook {
            batch.depend_on(path.with_extension("parameters.xlsx"), *hash);
        }
        let data = doc.model_bytes(false)?;
        batch.add(path, &data, Some(hash))?;
        let mut baseline = storage::Baseline::new(path, &data);
        baseline.base = Some(Rc::new(doc.clone()));
        Ok(baseline)
    }
    pub(super) fn checkpoint(&self, files: &mut session::Files) -> Result<()> {
        if !self.links().empty() {
            files.insert(INDEX.into(), self.index_bytes()?);
            files.insert(BOOK.into(), checkpoint_sheet(&self.links().rows)?);
        }
        Ok(())
    }
}

// Install the shared subset in the part's own namespace. Preserve local-only
// formulas. The existing reparameterizer renames every use by its local ID.
fn integrate(doc: &Document, old: Option<&Ids>, rows: &[Variable]) -> Result<(Document, Ids)> {
    let mut vars = doc.variables.clone();
    let mut next = vars.iter().map(|v| v.id).max().unwrap_or(0);
    let mut map = Ids::new();
    if let Some(prev) = old {
        vars.retain(|v| {
            !prev
                .iter()
                .any(|(global, id)| *id == v.id && !rows.iter().any(|r| r.id == *global))
        });
    }
    for r in rows {
        let existing = old.and_then(|m| m.get(&r.id));
        let found = if let Some(id) = existing {
            Some(
                vars.iter()
                    .position(|v| v.id == *id)
                    .ok_or_else(|| format!("Отсутствует связанный параметр «{}»", r.name))?,
            )
        } else {
            vars.iter().position(|v| v.name == r.name)
        };
        let mut v = r.clone();
        if let Some(i) = found {
            if existing.is_none()
                && old.is_some()
                && (vars[i].expression != v.expression || vars[i].unit != v.unit)
            {
                return Err(format!("Имя «{}» занято локальным параметром", v.name).into());
            }
            if existing.is_none() && vars[i].unit != v.unit {
                return Err(format!(
                    "У параметра «{}» другие единицы. Сначала согласуйте единицы.",
                    v.name
                )
                .into());
            }
            v.id = vars[i].id;
            map.insert(r.id, v.id);
            vars[i] = v;
        } else {
            next += 1;
            v.id = next;
            map.insert(r.id, v.id);
            vars.push(v);
        }
    }
    if vars == doc.variables {
        return Ok((doc.clone(), map));
    }
    Ok((doc.reparameterize(vars)?, map))
}
pub(super) fn validate(doc: &mut Document, old: &Document) -> Result<()> {
    doc.sync_drives(old)?;
    doc.check_contacts(old)?;
    doc.track_configuration_edits(old)?;
    doc.check_build()?;
    for p in &doc.parts {
        p.body()?;
    }
    doc.sync_items();
    doc.refresh_lattices(old)?;
    Ok(())
}

// Direct file loading (exporters and assembly references) must see the
// current spreadsheet even before the snapshots have been saved again.
pub(in crate::editor) fn resolve_single(path: &str, doc: Document) -> Result<Document> {
    let Some(root) = Path::new(path).parent() else {
        return Ok(doc);
    };
    let index = root.join(INDEX);
    if !regular(&index) || index.metadata()?.len() > INDEX_LIMIT {
        return Ok(doc);
    }
    let info: Manifest = serde_json::from_slice(&fs::read(index)?)?;
    let Some(ids) = info.parameters.members.get(filename(path)) else {
        return Ok(doc);
    };
    info.parameters.check()?;
    let (_, rows) = workbook::read(&root.join(BOOK), &info.parameters.rows)?;
    if rows.is_empty() {
        return Err("Общая таблица пуста".into());
    }
    let (mut output, _) = integrate(&doc, Some(ids), &rows)?;
    if doc.variables != output.variables {
        validate(&mut output, &doc)?;
    }
    Ok(output)
}

struct Plan {
    links: Links,
    changes: BTreeMap<String, Tab>,
}
impl Project {
    pub(super) fn load_shared(&mut self) -> Result<()> {
        if self.shared.links().empty() {
            return Ok(());
        }
        self.shared.links().check()?;
        let links = self.shared.links();
        let names = links.members.keys().cloned().collect::<BTreeSet<_>>();
        let load = workbook::read(&self.root.join(BOOK), &links.rows).and_then(|(hash, rows)| {
            let plan = self.prepare_shared(rows.clone(), names.clone(), None)?;
            Ok((plan, (hash, rows)))
        });
        let plan = match load {
            Ok((plan, excel)) => {
                self.shared.excel = Some(excel);
                plan
            }
            Err(error) => {
                // Permit inspection and repair without replacing the bad workbook
                // or mixing new and old geometry in the project.
                let fallback = self.prepare_shared(links.rows.clone(), names, None)?;
                self.shared.snapshot_only = true;
                self.shared.warning = format!("Открыта сохранённая версия проекта · {error}");
                fallback
            }
        };
        self.shared.dirty =
            plan.links != *self.shared.links() || plan.changes.values().any(|t| t.dirty);
        self.shared.index.parameters = plan.links;
        self.tabs = plan.changes;
        Ok(())
    }
    // Read a candidate without moving a tab or modifying its undo history.
    fn candidate(&self, name: &str, active: Option<(&str, &Document)>) -> Result<Tab> {
        if let Some((n, doc)) = active
            && n == name
        {
            return Ok(Tab {
                doc: doc.clone(),
                ..Default::default()
            });
        }
        if let Some(t) = self.tabs.get(name) {
            return Ok(Tab {
                doc: t.doc.clone(),
                ..Default::default()
            });
        }
        let (doc, baseline) = File::open_disk(&self.path(name)?)?;
        let plane = doc.selected.map_or(0, |i| doc.parts[i].spec.plane);
        Ok(Tab {
            doc,
            plane,
            baseline: Some(baseline),
            ..Default::default()
        })
    }
    fn prepare_shared(
        &self,
        rows: Vec<Variable>,
        mut names: BTreeSet<String>,
        active: Option<(&str, &Document)>,
    ) -> Result<Plan> {
        if rows.is_empty() || names.is_empty() {
            return Err("Выберите параметры и файлы проекта".into());
        }
        let mut links = Links {
            rows,
            members: Default::default(),
        };
        let mut changes = BTreeMap::new();
        // Inserted components already use the source's named expressions in
        // assembly space. Rebuild them there, preserving placements and mates.
        if !names.contains(ASSEMBLY) && self.names.iter().any(|n| n == ASSEMBLY) {
            let assembly = self.candidate(ASSEMBLY, active)?;
            if assembly.doc.parts.iter().any(|p| {
                p.spec
                    .component
                    .source
                    .as_ref()
                    .is_some_and(|s| names.contains(&s.file))
            }) {
                names.insert(ASSEMBLY.into());
                changes.insert(ASSEMBLY.to_owned(), assembly);
            }
        }
        for name in names {
            let mut t = match changes.remove(&name) {
                Some(t) => t,
                None => self
                    .candidate(&name, active)
                    .map_err(|e| format!("{name} · {e}"))?,
            };
            let old = self.shared.links().members.get(&name);
            let rebuild = || -> Result<_> {
                let (mut doc, map) = integrate(&t.doc, old, &links.rows)?;
                let dirty = doc.variables != t.doc.variables || old != Some(&map);
                if dirty {
                    validate(&mut doc, &t.doc)?;
                }
                Ok((doc, map, dirty))
            };
            let (doc, map, dirty) = rebuild().map_err(|e| format!("{name} · {e}"))?;
            t.doc = doc;
            t.dirty = dirty;
            links.members.insert(name.clone(), map);
            links.check_doc(&name, &t.doc)?;
            changes.insert(name, t);
        }
        links.check()?;
        Ok(Plan { links, changes })
    }
}
