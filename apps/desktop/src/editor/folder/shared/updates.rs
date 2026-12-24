use super::*;

impl Editor {
    pub(in crate::editor) fn shared_save_needed(&self) -> bool {
        self.folder
            .as_ref()
            .is_some_and(|p| p.shared.dirty || p.shared.contains(filename(&self.path)))
    }
    pub(in crate::editor) fn check_shared_history(&self, next: &Document) -> Result<()> {
        if let Some(p) = &self.folder {
            p.shared.links().check_doc(filename(&self.path), next)?;
        }
        Ok(())
    }
    pub(in crate::editor::folder) fn prepare_linked_assembly(
        &self,
        doc: &mut Document,
    ) -> Result<()> {
        let p = self.folder.as_ref().ok_or("Нет проекта")?;
        let (mut output, _) = integrate(doc, None, &p.shared.links().rows)?;
        validate(&mut output, doc)?;
        *doc = output;
        Ok(())
    }
    pub(in crate::editor::folder) fn link_new_assembly(&mut self) -> Result<()> {
        let p = self.folder.as_mut().ok_or("Нет проекта")?;
        let (_, ids) = integrate(&self.doc, None, &p.shared.links().rows)?;
        p.shared
            .index
            .parameters
            .members
            .insert(ASSEMBLY.into(), ids);
        p.shared.dirty = true;
        p.shared.membership_edited = true;
        Ok(())
    }

    // Only this step publishes the validated set. Nothing fallible happens
    // after replacing the first document. Keep each tab's camera and edits.
    fn publish_shared(&mut self, mut plan: Plan) {
        let active = filename(&self.path);
        let mut refresh = false;
        let p = self.folder.as_mut().unwrap();
        p.shared.dirty |= plan.links != *p.shared.links();
        p.shared.index.parameters = plan.links;
        p.shared.warning.clear();
        p.shared.close_setup();
        let count = plan.changes.len();
        if let Some(mut t) = plan.changes.remove(active)
            && t.dirty
        {
            self.next_revision += 1;
            t.doc.revision = self.next_revision;
            self.doc = t.doc;
            self.project.changed();
            self.redo.clear();
            refresh = true;
        }
        for (name, mut candidate) in plan.changes {
            if candidate.dirty {
                self.next_revision += 1;
                candidate.doc.revision = self.next_revision;
                if let Some(tab) = p.tabs.get_mut(&name) {
                    tab.doc = candidate.doc;
                    tab.dirty = true;
                    tab.redo.clear();
                } else {
                    p.tabs.insert(name, candidate);
                }
            }
        }
        if refresh {
            self.nav.reset_selection();
            self.cancel_model_tool();
            self.sheet.invalidate();
            self.assembly.clear();
            self.config_panel = None;
            self.face = None;
            self.texture = None;
            self.controls = Controls::default();
            self.step_list = None;
        }
        self.message =
            format!("Общие параметры применены · файлов {count}. Ctrl+S сохранит проект.");
    }

    pub(super) fn configure_shared(
        &mut self,
        selected: &BTreeSet<u64>,
        names: BTreeSet<String>,
    ) -> Result<()> {
        if self.draft.is_some() {
            return Err("Сначала завершите эскиз".into());
        }
        self.take_edit()?;
        let p = self.folder.as_ref().ok_or("Откройте проект")?;
        let current = p.shared.links();
        if p.shared.snapshot_only {
            return Err("Сначала исправьте общую книгу проекта".into());
        }
        let mut rows = current.rows.clone();
        if rows.is_empty() && p.root.join(BOOK).try_exists()? {
            return Err(format!("В папке уже есть «{BOOK}». Переместите существующий файл перед созданием общей книги.").into());
        }
        let mut next = rows.iter().map(|r| r.id).max().unwrap_or(0);
        for var in self
            .doc
            .variables
            .iter()
            .filter(|v| selected.contains(&v.id))
        {
            if rows.iter().any(|r| r.name == var.name) {
                continue;
            }
            next += 1;
            let mut r = var.clone();
            r.id = next;
            rows.push(r);
        }
        if !names.contains(filename(&self.path)) {
            return Err("Отметьте текущую деталь".into());
        }
        // Unlinking leaves a standalone copy. Never replace an unrelated
        // earlier personal workbook when the user eventually saves the part.
        for name in current.members.keys().filter(|n| !names.contains(*n)) {
            let book = p.root.join(name).with_extension("parameters.xlsx");
            if book.try_exists()? {
                return Err(format!(
                    "Для отключения {name} сначала переместите прежнюю личную книгу {}",
                    book.display()
                )
                .into());
            }
        }
        let plan = p.prepare_shared(rows, names, Some((filename(&self.path), &self.doc)))?;
        if plan.links.members != current.members {
            self.folder.as_mut().unwrap().shared.membership_edited = true;
        }
        self.publish_shared(plan);
        Ok(())
    }

    pub(in crate::editor) fn apply_shared_edits(&mut self, new_doc: &Document) -> Result<bool> {
        if new_doc.variables != self.doc.variables {self.take_edit()?;}
        let Some(p) = &self.folder else {
            return Ok(false);
        };
        let name = filename(&self.path);
        let links = p.shared.links();
        let Some(ids) = links.members.get(name) else {
            return Ok(false);
        };
        let mut rows = Vec::new();
        for row in &links.rows {
            if let Some(mut v) = new_doc
                .variables
                .iter()
                .find(|r| r.id == ids[&row.id])
                .cloned()
            {
                v.id = row.id;
                rows.push(v);
            }
        }
        if rows == links.rows {
            return Ok(false);
        }
        if p.shared.snapshot_only {
            return Err("Сначала исправьте общую книгу проекта".into());
        }
        let names = links.members.keys().cloned().collect();
        let mut plan = p.prepare_shared(rows, names, Some((name, new_doc)))?;
        validate(&mut plan.changes.get_mut(name).unwrap().doc, &self.doc)?;
        plan.changes.get_mut(name).unwrap().dirty = true;
        self.publish_shared(plan);
        Ok(true)
    }

    pub(in crate::editor) fn reload_shared(&mut self, explicit: bool) -> Result<()> {
        if self.draft.is_some() {
            return Err("Сначала завершите эскиз".into());
        }
        let p = self.folder.as_ref().ok_or("Откройте проект")?;
        if p.shared.excel.is_none() && !p.shared.snapshot_only {
            return Err("Сначала сохраните общую книгу проекта".into());
        }
        let old = p
            .shared
            .excel
            .as_ref()
            .map_or(&p.shared.links().rows, |(_, old)| old);
        storage::check(&p.root.join(INDEX), Some(p.shared.index_hash))?;
        let (new_hash, rows) = workbook::read(&p.root.join(BOOK), old)?;
        if p.shared
            .excel
            .as_ref()
            .is_some_and(|(hash, _)| new_hash == *hash)
            && !explicit
        {
            return Ok(());
        }
        if !p.shared.snapshot_only && p.shared.book_changed() && !explicit {
            return Err(
                "Excel и CAD изменены одновременно. «Обновить из Excel» заменит общие правки CAD."
                    .into(),
            );
        }
        let names = p.shared.links().members.keys().cloned().collect();
        let plan =
            p.prepare_shared(rows.clone(), names, Some((filename(&self.path), &self.doc)))?;
        self.publish_shared(plan);
        let state = &mut self.folder.as_mut().unwrap().shared;
        state.excel = Some((new_hash, rows));
        state.snapshot_only = false;
        Ok(())
    }
}
