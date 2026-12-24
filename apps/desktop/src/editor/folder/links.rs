//! File-backed occurrences are groups of stable model IDs. Positions can
//! change independently in the source file and the assembly browser.
use super::*;
use std::collections::BTreeSet;

impl Document {
    // Assembly placement and browser order belong to the occurrence, not
    // its source. Compare model-space definitions in the new index order.
    pub(in crate::editor) fn track_local_edits(&mut self, old: &Self) {
        let bodies = |d: &Self| {
            d.parts
                .iter()
                .chain(d.deferred.iter().map(|(p, _)| p))
                .map(|p| (p.spec.model_id, p.clone()))
                .collect::<Vec<_>>()
        };
        let current = bodies(self);
        self.views.local_edits.retain(|id| {
            current
                .iter()
                .any(|(i, b)| id == i && b.spec.component.source.is_some())
        });
        if !current
            .iter()
            .any(|(_, b)| b.spec.component.source.is_some())
        {
            return;
        }
        let previous = bodies(old);
        let map: Vec<_> = previous
            .iter()
            .map(|(key, _)| {
                current
                    .iter()
                    .position(|(id, _)| id == key)
                    .unwrap_or(usize::MAX)
            })
            .collect();
        for (id, part) in &current {
            let Some(link) = &part.spec.component.source else {
                continue;
            };
            let Some((_, before)) = previous.iter().find(|(i, _)| i == id) else {
                continue;
            };
            if Rc::ptr_eq(before, part)
                || before
                    .spec
                    .component
                    .source
                    .as_ref()
                    .is_none_or(|l| l.file != link.file || l.offset != link.offset)
            {
                continue;
            }
            let mut s = before.spec.clone();
            s.component = Default::default();
            let invalid = s.remap_body_positions(&map).is_err();
            s.component = part.spec.component.clone();
            s.variables = part.spec.variables.clone();
            s.resume_at = part.spec.resume_at;
            if invalid || s != part.spec {
                self.views.local_edits.insert(*id);
            }
        }
    }

    pub(super) fn can_refresh(&self, slots: &[usize]) -> Result<()> {
        for &j in slots {
            let s = &self.parts[j].spec;
            if s.resume_at.is_some() {
                return Err(format!("Верните историю тела «{}» к концу", self.name(j)).into());
            }
            if self.views.local_edits.contains(&s.model_id) {
                return Err(format!(
                    "В теле «{}» есть местные изменения. Отмените их или отсоедините экземпляр",
                    self.name(j)
                )
                .into());
            }
        }
        Ok(())
    }

    pub(in crate::editor) fn occurrence(&self, selected: usize) -> Result<Vec<usize>> {
        let invalid = "Состав экземпляра изменился. Вставьте новую версию отдельно";
        let link = self
            .parts
            .get(selected)
            .and_then(|b| b.spec.component.source.as_ref())
            .ok_or("У тела нет файла-источника")?;
        let n = link.bodies.len();
        if n == 0
            || n > self.parts.len()
            || link.offset >= n
            || link.bodies.iter().collect::<BTreeSet<_>>().len() != n
        {
            return Err(invalid.into());
        }
        let slots: Vec<_> = if link.members.is_empty() {
            // Older versions required one contiguous range.
            let first = selected.checked_sub(link.offset).ok_or(invalid)?;
            (first..first + n).collect()
        } else {
            if link.members.len() != n || link.members.contains(&0) {
                return Err(invalid.into());
            }
            link.members
                .iter()
                .map(|id| {
                    self.parts
                        .iter()
                        .position(|p| p.spec.model_id == *id)
                        .ok_or(invalid)
                })
                .collect::<std::result::Result<_, _>>()?
        };
        for (i, &j) in slots.iter().enumerate() {
            let l = self
                .parts
                .get(j)
                .and_then(|p| p.spec.component.source.as_ref())
                .ok_or(invalid)?;
            if link.file != l.file
                || l.bodies != link.bodies
                || l.members != link.members
                || l.offset != i
            {
                return Err(invalid.into());
            }
        }
        if slots[link.offset] != selected {
            return Err(invalid.into());
        }
        Ok(slots)
    }

    pub(in crate::editor) fn index_occurrences(&mut self) -> Result<()> {
        for j in 0..self.parts.len() {
            let Some(link) = &self.parts[j].spec.component.source else {
                continue;
            };
            if !link.members.is_empty() {
                continue;
            }
            let slots = self.occurrence(j)?;
            let ids: Vec<_> = slots.iter().map(|&i| self.parts[i].spec.model_id).collect();
            for i in slots {
                let mut spec = self.parts[i].spec.clone();
                spec.component.source.as_mut().unwrap().members = ids.clone();
                self.parts[i] = Rc::new(spec.make()?);
            }
        }
        Ok(())
    }

    pub(super) fn update_occurrence(&mut self, slots: &[usize], input: &Document) -> Result<()> {
        let link = self.parts[slots[0]]
            .spec
            .component
            .source
            .as_ref()
            .ok_or("Нет источника")?;
        if !input.deferred.is_empty()
            || input.parts.iter().any(|p| p.spec.resume_at.is_some())
            || input.parts.len() != slots.len()
        {
            return Err("В источнике изменилось число тел или есть отложенные операции".into());
        }
        let mut map = Vec::with_capacity(slots.len());
        for body in &input.parts {
            let offset = link
                .bodies
                .iter()
                .position(|&id| id == body.spec.model_id)
                .ok_or("Тело из источника заменено")?;
            map.push(slots[offset]);
        }
        let ids = map
            .iter()
            .map(|&j| self.parts[j].spec.model_id)
            .collect::<Vec<_>>();
        self.merge_component_parameters(input)?;
        for (b, &j) in input.parts.iter().zip(&map) {
            let mut s = b.spec.clone();
            s.model_id = self.parts[j].spec.model_id;
            s.rebase_component(0, &ids, &self.variables)?;
            s.remap_body_positions(&map)?;
            // Assembly placement, name, mates and occurrence identity have
            // precedence over those of the source.
            s.component = self.parts[j].spec.component.clone();
            self.parts[j] = Rc::new(s.make()?);
        }
        Ok(())
    }
}

impl Editor {
    pub(super) fn refresh_links(&mut self, selected: Option<usize>) -> Result<usize> {
        if !self.is_assembly() {
            return Err("Откройте сборку проекта".into());
        }
        if !self.doc.deferred.is_empty() {
            return Err("Перед обновлением верните историю к концу".into());
        }
        let project = self.folder.as_ref().ok_or("Нет проекта")?;
        let mut doc = self.doc.clone();
        let indices: Vec<_> = if let Some(j) = selected {
            vec![j]
        } else {
            doc.parts
                .iter()
                .enumerate()
                .filter_map(|(i, b)| b.spec.component.source.is_some().then_some(i))
                .collect()
        };
        let mut done = BTreeSet::new();
        let mut cache = BTreeMap::new();
        let mut count = 0;
        for i in indices {
            if done.contains(&i) {
                continue;
            }
            let slots = doc.occurrence(i)?;
            doc.can_refresh(&slots)?;
            let file = doc.parts[i]
                .spec
                .component
                .source
                .as_ref()
                .unwrap()
                .file
                .clone();
            if file.eq_ignore_ascii_case(ASSEMBLY) {
                return Err("Ссылка сборки на себя".into());
            }
            let input = match cache.entry(file.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let path = project.path(&file)?;
                    let src = if let Some(tab) = project.tabs.get(&file).filter(|t| t.dirty) {
                        tab.doc.clone()
                    } else {
                        File::load(&path).map_err(|e| format!("{file} · {e}"))?
                    };
                    e.insert(src)
                }
            };
            doc.update_occurrence(&slots, input)
                .map_err(|e| format!("{file} · {e}"))?;
            done.extend(slots);
            count += 1;
        }
        if count == 0 {
            return Err("Внешних деталей нет".into());
        }
        doc.solve()?;
        self.commit_document(doc);
        Ok(count)
    }

    pub(super) fn unlink_occurrence(&mut self) -> Result<()> {
        if !self.is_assembly() || !self.doc.deferred.is_empty() {
            return Err("Верните историю сборки к концу".into());
        }
        let mut d = self.doc.clone();
        let indices = d.occurrence(d.selected.ok_or("Выберите тело экземпляра")?)?;
        for i in indices {
            let mut spec = d.parts[i].spec.clone();
            spec.component.source = None;
            d.parts[i] = Rc::new(spec.make()?);
        }
        d.solve()?;
        self.change(d);
        Ok(())
    }

    pub(super) fn linked_uses(&self, filter: Option<&str>) -> Result<Vec<Usage>> {
        let p = self.folder.as_ref().ok_or("Нет проекта")?;
        let disk;
        let assembly = if self.is_assembly() {
            &self.doc
        } else if let Some(t) = p.tabs.get(ASSEMBLY) {
            &t.doc
        } else {
            disk = File::load(&p.path(ASSEMBLY)?)?;
            &disk
        };
        let mut lines = Vec::new();
        for (b, held) in assembly
            .parts
            .iter()
            .map(|p| (p, false))
            .chain(assembly.deferred.iter().map(|(p, _)| (p, true)))
        {
            let Some(link) = &b.spec.component.source else {
                continue;
            };
            if filter.is_some_and(|s| s != link.file) {
                continue;
            }
            let id = link.bodies.get(link.offset).ok_or("Некорректная ссылка")?;
            let mut states = Vec::new();
            if p.path(&link.file).is_err() {
                states.push("Нет файла");
            }
            if held {
                states.push("Отложено");
            }
            if p.tabs.get(&link.file).is_some_and(|t| t.dirty)
                || (filename(&self.path) == link.file && self.project.dirty)
            {
                states.push("Изменён источник");
            }
            if assembly.views.local_edits.contains(&b.spec.model_id) {
                states.push("Изменено в сборке");
            }
            lines.push(Usage {
                file: link.file.clone(),
                source: *id,
                name: b.spec.component.name.clone(),
                model: b.spec.model_id,
                state: states.join(" · "),
            });
        }
        Ok(lines)
    }

    pub(in crate::editor) fn project_link_menu(&mut self, ui: &mut Ui) {
        if self.folder.is_none() {
            return;
        }
        ui.menu_button("Связи проекта", |ui| {
            if self.is_assembly() && ui.button("Обновить все экземпляры").clicked()
            {
                self.message = match self.refresh_links(None) {
                    Ok(n) => format!("Обновлено экземпляров · {n}"),
                    Err(e) => format!("Обновление отменено · {e}"),
                };
                ui.close_menu();
            }
            if self.is_assembly()
                && self
                    .doc
                    .selected
                    .and_then(|i| self.doc.parts.get(i))
                    .is_some_and(|b| b.spec.component.source.is_some())
                && ui
                    .button("Отсоединить экземпляр")
                    .on_hover_text("Сохранить все тела и их операции без обновления из файла")
                    .clicked()
            {
                self.message = match self.unlink_occurrence() {
                    Ok(()) => "Связь с файлом снята у всего экземпляра".into(),
                    Err(e) => e.to_string(),
                };
                ui.close_menu();
            }
            if ui.button("Где используется").clicked() {
                let filter = (!self.is_assembly()).then(|| filename(&self.path));
                match self.linked_uses(filter) {
                    Ok(v) => self.uses_report = Some(v),
                    Err(e) => self.message = e.to_string(),
                }
                ui.close_menu();
            }
        });
    }

    pub(super) fn usage_dialog(&mut self, ctx: &Context) {
        let Some(rows) = &self.uses_report else {
            return;
        };
        let mut open = true;
        let mut jump = None;
        Window::new("Где используется в сборке проекта")
            .open(&mut open)
            .default_width(550.)
            .vscroll(true)
            .hscroll(true)
            .show(ctx, |ui| {
                if rows.is_empty() {
                    ui.label("В сборке проекта нет ссылок");
                    return;
                }
                ui.small("Снимок на момент запроса. Для перехода нажмите имя тела в сборке.");
                Grid::new("project_usage").striped(true).show(ui, |ui| {
                    ui.strong("Исходный файл");
                    ui.strong("Тело в сборке");
                    ui.strong("Состояние");
                    ui.end_row();
                    for row in rows {
                        ui.label(format!("{} #{}", stem(&row.file), row.source))
                            .on_hover_text(&row.file);
                        if ui.link(format!("{} #{}", row.name, row.model)).clicked() {
                            jump = Some((row.file.clone(), row.model, row.source));
                        }
                        ui.label(&row.state);
                        ui.end_row();
                    }
                });
            });
        if !open || jump.is_some() {
            self.uses_report = None;
        }
        if let Some((file, id, source)) = jump
            && let Err(e) = self.show_occurrence(&file, id, source)
        {
            self.message = e.to_string();
        }
    }

    pub(super) fn show_occurrence(&mut self, file: &str, id: u64, source: u64) -> Result<()> {
        self.switch_tab(ASSEMBLY)?;
        let i =
            self.doc
                .parts
                .iter()
                .position(|p| {
                    p.spec.model_id == id
                        && p.spec.component.source.as_ref().is_some_and(|l| {
                            l.file == file && l.bodies.get(l.offset) == Some(&source)
                        })
                })
                .ok_or("Тело изменено или отложено. Обновите отчёт")?;
        if self.doc.hidden.contains(&i) {
            self.toggle_visibility(i);
        }
        self.cancel_model_tool();
        self.controls = Default::default();
        self.nav.reset_selection();
        self.solo = false;
        self.face = None;
        self.texture = None;
        self.doc.selected = Some(i);
        self.message = format!("Выбрано · {}", self.doc.name(i));
        Ok(())
    }
}
