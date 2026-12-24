use super::*;
type Hash = storage::Hash;
fn hash(files: &Files, name: &str) -> Option<Hash> {
    files.get(name).map(|s| s.hash)
}
fn book(name: &str) -> String {
    Path::new(name)
        .with_extension("parameters.xlsx")
        .to_string_lossy()
        .into_owned()
}
fn matches_disk(state: &storage::Baseline, root: &Path, name: &str, files: &Files) -> bool {
    state.expected(&root.join(name)) == hash(files, name)
        && state
            .workbook
            .as_ref()
            .is_none_or(|(h, _)| Some(*h) == hash(files, &book(name)))
}
pub(super) fn equivalent(a: &Document, b: &Document) -> Result<bool> {
    let mut left = a.clone();
    left.selected = b.selected;
    Ok(left.bytes()? == b.bytes()?)
}
fn disk_tab(project: &mut Project, name: &str, files: &Files) -> Result<Tab> {
    let tab = if let Some(t) = project.tabs.remove(name) {
        t
    } else {
        let (doc, baseline) = File::open_disk(&project.path(name)?)?;
        let plane = doc.selected.map_or(0, |i| doc.parts[i].spec.plane);
        Tab {
            doc,
            plane,
            baseline: Some(baseline),
            ..Default::default()
        }
    };
    if !matches_disk(tab.baseline.as_ref().unwrap(), &project.root, name, files) {
        return Err(format!("Продолжается запись · {name}").into());
    }
    Ok(tab)
}

// Compare the saved common ancestor after applying the *same* table on
// both sides. A mass rewrite caused solely by updated dimensions is not
// a second geometry edit. Never combine distinct geometry edits by guessing.
fn reconcile_part(
    name: &str,
    local: &Document,
    saved: &storage::Baseline,
    dirty: bool,
    mut incoming: Tab,
    previous: &shared::State,
    table: &shared::State,
) -> Result<Option<Tab>> {
    let projected = table.overlay(name, &incoming.doc)?;
    incoming.dirty |= projected.variables != incoming.doc.variables;
    incoming.doc = projected;
    if !dirty {
        return Ok(Some(incoming));
    }
    let Some(base) = saved.base.as_deref() else {
        return Ok(None);
    };
    if table.protects_draft(previous, name, base, local) {
        return Ok(None);
    }
    let ancestor = table.overlay(name, base)?;
    let mine = table.overlay(name, local)?;
    if equivalent(&mine, &incoming.doc)? || equivalent(&ancestor, &mine)? {
        return Ok(Some(incoming));
    }
    if equivalent(&ancestor, &incoming.doc)? {
        incoming.doc = mine;
        incoming.dirty = true;
        return Ok(Some(incoming));
    }
    Ok(None)
}

impl Document {
    // Update every occurrence, including duplicates. A source may change a
    // local expression which was copied into the assembly on insertion.
    fn team_occurrences(&self, inputs: &BTreeMap<String, Document>) -> Result<Self> {
        let mut next = self.clone();
        let mut rows = self.variables.clone();
        let mut definitions = BTreeMap::new();
        for src in inputs.values() {
            for v in &src.variables {
                if let Some((unit, expr)) =
                    definitions.insert(v.name.clone(), (&v.unit, &v.expression))
                    && (unit != &v.unit || expr != &v.expression)
                {
                    return Err(format!("В деталях различаются определения «{}»", v.name).into());
                }
                if let Some(row) = rows.iter_mut().find(|r| r.name == v.name)
                    && (row.unit != v.unit || row.expression != v.expression)
                {
                    row.unit = v.unit.clone();
                    row.expression = v.expression.clone();
                }
            }
        }
        if rows != self.variables {
            next = self.reparameterize(rows)?;
        }
        let mut done = BTreeSet::new();
        for i in 0..next.parts.len() {
            if done.contains(&i) {
                continue;
            }
            let Some(link) = &next.parts[i].spec.component.source else {
                continue;
            };
            let Some(src) = inputs.get(&link.file) else {
                continue;
            };
            let slots = next.occurrence(i)?;
            next.can_refresh(&slots)?;
            next.update_occurrence(&slots, src)?;
            done.extend(slots);
        }
        next.solve()?;
        shared::validate(&mut next, self)?;
        Ok(next)
    }
}

impl Editor {
    pub(super) fn reconcile(&mut self, files: Files) -> Result<()> {
        let p = self.folder.as_ref().ok_or("Нет открытого проекта")?;
        let team = &p.team;
        if !team.assembly
            && files == team.seen
            && team.problem.is_empty()
            && team.conflicts.is_empty()
        {
            return Ok(());
        }
        let active = filename(&self.path).to_owned();
        let (index, book_hash) = p.shared.version();
        let group = Some(index) != hash(&files, INDEX)
            || (book_hash.is_some() || !p.shared.available())
                && (book_hash != hash(&files, shared::BOOK) || !p.shared.available());
        let mut remote = if group {
            Project::open(p.root.clone())?
        } else {
            Project::read_index(p.root.clone())?
        };
        let (remote_index, remote_book) = remote.shared.version();
        if Some(remote_index) != hash(&files, INDEX)
            || remote_book.is_some() && remote_book != hash(&files, shared::BOOK)
        {
            return Err("Идёт запись параметров. Повторная проверка автоматически.".into());
        }
        if group && !remote.shared.available() {
            return Err(remote.shared.warning.clone().into());
        }
        if group && !p.shared.compatible(&remote.shared) {
            return Err("Общие параметры изменены и у вас, и в общей папке. Сохраните копию своей версии перед загрузкой.".into());
        }
        let mut conflicts = BTreeSet::new();
        let mut changed = BTreeMap::new();
        let mut removed = Vec::new();
        let mut names: BTreeSet<_> = p.tabs.keys().cloned().collect();
        names.insert(active.clone());
        if group {
            names.extend(remote.tabs.keys().cloned());
        }
        for name in names {
            let mine = if name == active {
                Some((&self.doc, self.project.dirty, self.baseline.as_ref()))
            } else {
                p.tabs
                    .get(&name)
                    .map(|t| (&t.doc, t.dirty, t.baseline.as_ref()))
            };
            let Some((doc, dirty, Some(base))) = mine else {
                if mine.is_none() {
                    let tab = disk_tab(&mut remote, &name, &files)?;
                    changed.insert(name, tab);
                }
                continue;
            };
            if !files.contains_key(&name) {
                if dirty || name == active || p.shared.contains(&name) {
                    conflicts.insert(name);
                } else {
                    removed.push(name);
                }
                continue;
            }
            if matches_disk(base, &p.root, &name, &files)
                && !(group && (p.shared.contains(&name) || remote.shared.contains(&name)))
            {
                continue;
            }
            let tab = disk_tab(&mut remote, &name, &files)?;
            let target = if group { &remote.shared } else { &p.shared };
            match reconcile_part(&name, doc, base, dirty, tab, &p.shared, target)
                .map_err(|e| format!("{name} · {e}"))?
            {
                Some(update) => {
                    changed.insert(name, update);
                }
                None => {
                    conflicts.insert(name);
                }
            }
        }
        if group
            && conflicts
                .iter()
                .any(|n| p.shared.contains(n) || remote.shared.contains(n))
        {
            return Err(format!(
                "Сначала разрешите конфликт общих параметров · {}",
                conflicts.into_iter().collect::<Vec<_>>().join(", ")
            )
            .into());
        }

        let assembly = if active == ASSEMBLY {
            Some((&self.doc, self.project.dirty, self.baseline.as_ref()))
        } else {
            p.tabs
                .get(ASSEMBLY)
                .map(|t| (&t.doc, t.dirty, t.baseline.as_ref()))
        };
        let mut assembly_warning = None;
        let mut derived = false;
        if let Some((doc, dirty, state)) = assembly
            && !conflicts.contains(ASSEMBLY)
        {
            let next = changed.get(ASSEMBLY).map_or(doc, |t| &t.doc);
            let sources: BTreeSet<_> = next
                .parts
                .iter()
                .filter_map(|b| b.spec.component.source.as_ref().map(|l| l.file.clone()))
                .collect();
            let update = sources.iter().any(|n| {
                team.assembly
                    || changed.contains_key(ASSEMBLY)
                    || hash(&team.seen, n) != hash(&files, n)
                    || hash(&team.seen, &book(n)) != hash(&files, &book(n))
            });
            if update && !sources.is_empty() {
                let rebuild = || -> Result<Document> {
                    let mut inputs = BTreeMap::new();
                    for name in sources {
                        if name == ASSEMBLY || !cad_name(&name) || conflicts.contains(&name) {
                            return Err(format!("Проверьте источник «{name}»").into());
                        }
                        let doc = if let Some(t) = changed.get(&name) {
                            t.doc.clone()
                        } else {
                            let tab = disk_tab(&mut remote, &name, &files)?;
                            let target = if group { &remote.shared } else { &p.shared };
                            target.overlay(&name, &tab.doc)?
                        };
                        inputs.insert(name, doc);
                    }
                    next.team_occurrences(&inputs)
                };
                match rebuild() {
                    Ok(rebuilt) if !equivalent(&rebuilt, next)? => {
                        let t = changed.entry(ASSEMBLY.into()).or_insert_with(|| Tab {
                            dirty,
                            baseline: state.cloned(),
                            ..Default::default()
                        });
                        t.doc = rebuilt;
                        derived = true;
                    }
                    Ok(_) => (),
                    Err(e) => assembly_warning = Some(format!("Сборка не обновлена · {e}")),
                }
            }
        }
        storage::journal::ensure_clean(&p.root)?;
        let p = self.folder.as_mut().unwrap();
        if group {
            p.shared = remote.shared;
        }
        p.names = remote.names;
        for name in &conflicts {
            if !p.names.contains(name) {
                p.names.push(name.clone());
            }
        }
        for name in removed {
            p.tabs.remove(&name);
        }
        let report = changed.keys().cloned().collect::<Vec<_>>().join(", ");
        let current = changed.remove(&active);
        for (name, mut t) in changed {
            self.next_revision += 1;
            t.doc.revision = self.next_revision;
            if !t.dirty {
                t.saved_revision = t.doc.revision;
            }
            if let Some(prev) = p.tabs.get_mut(&name) {
                t.camera = prev.camera;
                if t.dirty {
                    t.checkpoint = std::mem::take(&mut prev.checkpoint);
                } else {
                    prev.checkpoint.finish();
                }
            }
            p.tabs.insert(name, t);
        }
        p.team.seen = files;
        p.team.assembly = assembly_warning.is_some();
        p.team.conflicts = conflicts;
        p.team.problem = assembly_warning.unwrap_or_default();
        if !report.is_empty() {
            p.team.status = format!("Обновлено · {report}");
        }
        if group {
            p.team.status = format!("Обновлены общие параметры · {report}");
        }
        if let Some(t) = current {
            self.next_revision += 1;
            self.doc = t.doc;
            self.doc.revision = self.next_revision;
            self.baseline = t.baseline;
            if !t.dirty {
                self.checkpoint.finish();
                self.saved_revision = self.next_revision;
            }
            self.undo.clear();
            self.redo.clear();
            self.project.changed();
            self.project.dirty = t.dirty;
            self.uses_report = None;
            self.nav.reset_selection();
            self.step_list = None;
            self.face = None;
            self.texture = None;
            self.solo = false;
            self.sheet.invalidate();
            self.assembly.clear();
            self.controls = Controls::default();
            self.sketch_overlay = Default::default();
            if self.parameter_panel.is_some() {
                self.parameter_panel = Some(self.doc.variables.clone());
            }
        }
        if !report.is_empty() || derived {
            self.message = p.team.status.clone();
        }
        if let Some(name) = p.team.conflicts.first() {
            self.message = format!("Конфликт · {name}. Откройте «Команда».");
        }
        if !p.team.problem.is_empty() {
            self.message = p.team.problem.clone();
        }
        Ok(())
    }
}
