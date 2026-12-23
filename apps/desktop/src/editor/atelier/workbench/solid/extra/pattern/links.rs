use super::*;
use std::collections::{BTreeMap, BTreeSet};

impl Editor {
    pub(in crate::editor) fn editing_pattern(&self) -> Option<u64> {
        self.sk_ui.solid.extra.as_ref()?.pattern.edit
    }
    pub(in crate::editor) fn edit_pattern(&mut self, owner: u64) -> Result<()> {
        let d = &self.doc;
        if let Some(i) = d.row_id(owner)
            && let Some(base) = d.parts[i]
                .spec
                .base
                .as_ref()
                .filter(|o| o.key == "pattern.path")
                .cloned()
        {
            self.cancel_body_command();
            self.edit_model(i, None, base);
            return Ok(());
        }
        let def = d
            .pattern_definition(owner)
            .ok_or("Массив недоступен на этом шаге")?
            .clone();
        let key = def.key()?;
        let ids = def
            .seeds
            .iter()
            .map(|&id| d.row_id(id).ok_or("Исходное тело недоступно"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let route = if key == "pattern.path" {
            Some(Route::new(
                def.guides[0]
                    .as_ref()
                    .ok_or("Потеряна траектория массива")?,
            )?)
        } else {
            None
        };
        self.cancel_body_command();
        self.solo = false;
        self.solid_action(key);
        self.pick_group(ids);
        let form = self
            .sk_ui
            .solid
            .extra
            .as_mut()
            .filter(|f| f.key == key)
            .ok_or("Не удалось открыть настройки массива")?;
        form.count = def.count[0];
        form.count_y = def.count[1];
        form.v = def.values;
        let p = &mut form.pattern;
        p.edit = Some(owner);
        p.excluded = def.excluded;
        p.show_checks = !p.excluded.is_empty();
        p.axes = def.axes;
        p.refs = def.guides;
        p.both = def.both;
        p.start = def.start;
        p.follow = def.follow;
        p.extent = def.extent;
        p.route = route;
        p.confirmed = true;
        p.pick = Pick::Ready;
        p.fit = true;
        self.message = "Редактирование массива · измените размеры или выбор тел".into();
        Ok(())
    }
}
impl Pattern {
    pub(in super::super) fn sources(&self, e: &Editor) -> Vec<usize> {
        if self.edit.is_none() {
            return e.selected_bodies();
        }
        // Keep hidden seeds in the definition when editing just the dimensions.
        e.nav
            .picks
            .clone()
            .unwrap_or_else(|| e.doc.selected.into_iter().collect())
            .into_iter()
            .filter(|&i| i < e.doc.parts.len() && self.eligible(e, i))
            .collect()
    }
    pub(super) fn eligible(&self, e: &Editor, i: usize) -> bool {
        !self.edit.is_some_and(|id| {
            e.doc.parts[i]
                .spec
                .array_link()
                .is_some_and(|a| a.owner == id)
        })
    }
}
impl Form {
    pub(super) fn update_pattern(&self, doc: &mut Document, ids: &[usize]) -> Result<()> {
        let p = &self.pattern;
        let poses = self.placements(doc, ids.len())?;
        let mut seeds = ids
            .iter()
            .map(|&i| doc.parts[i].spec.model_id)
            .collect::<Vec<_>>();
        let mut old = BTreeMap::new();
        let mut next = doc.next_id();
        let owner = if let Some(id) = p.edit {
            let first = *doc
                .pattern_definition(id)
                .and_then(|d| d.seeds.first())
                .ok_or("Массив недоступен")?;
            if let Some(i) = seeds.iter().position(|&s| s == first) {
                seeds.swap(0, i);
            }
            for i in doc.pattern_rows(id) {
                let spec = &doc.parts[i].spec;
                if seeds.contains(&spec.model_id) {
                    return Err("Массив не может ссылаться на свои экземпляры".into());
                }
                let link = spec.array_link().unwrap();
                old.insert((spec.array_seed().unwrap(), link.cell), i);
            }
            id
        } else {
            let id = next;
            next += 1;
            id
        };
        if seeds.contains(&0) || seeds.iter().collect::<BTreeSet<_>>().len() != seeds.len() {
            return Err("Проверьте идентификаторы исходных тел".into());
        }
        let mut def = Definition {
            kind: self.key.into(),
            seeds: seeds.clone(),
            count: [self.count, self.count_y],
            excluded: p.excluded.clone(),
            values: self.v,
            axes: p.axes,
            guides: p.refs.clone(),
            both: p.both,
            extent: p.extent,
            start: p.start,
            follow: p.follow,
            fit: p
                .route
                .as_ref()
                .map(|route| route.fit(p.start, self.v[0], p.extent, p.both[0])),
            path_cache: Default::default(),
        };
        def.pin_axes(doc)?;
        // Match by logical cell, not by flattened row number. Increasing X
        // must not redirect a downstream feature on the second row.
        let active = self
            .layout()
            .cells()
            .zip(poses)
            .enumerate()
            .filter(|(_, (cell, _))| !p.excluded.contains(cell))
            .collect::<Vec<_>>();
        let mut master_key = None;
        // Keep the existing carrier whenever possible, otherwise promote a surviving
        // instance. Never reuse the ID of an excluded body for another cell.
        for &(_, (cell, _)) in &active {
            for &seed in &seeds {
                let key = (seed, cell);
                let prior = old.get(&key).map(|&i| &doc.parts[i].spec);
                let rank = if prior.is_some_and(|s| s.array_link().unwrap().definition.is_some()) {
                    0
                } else if prior.is_some() {
                    1
                } else if cell == [1, 0] {
                    2
                } else {
                    3
                };
                if master_key.is_none_or(|(best, _)| rank < best) {
                    master_key = Some((rank, key));
                }
            }
        }
        let master_key = master_key.map(|(_, key)| key);
        let carrier = master_key.map(|key| {
            if let Some(&row) = old.get(&key) {
                doc.parts[row].spec.model_id
            } else if p.edit.is_none() {
                owner
            } else {
                let id = next;
                next += 1;
                id
            }
        });
        doc.views.empty_patterns.remove(&owner);
        if active.is_empty() {
            doc.views.empty_patterns.insert(owner, def.clone());
        }
        let mut keep = BTreeSet::new();
        let hidden = !old.is_empty() && old.values().all(|i| doc.hidden.contains(i));
        let mut selected = owner;
        for (k, (cell, delta)) in active {
            for &seed in &seeds {
                let i = doc.row_id(seed).ok_or("Исходное тело массива не найдено")?;
                let master = Some((seed, cell)) == master_key;
                let prior = old.get(&(seed, cell)).copied();
                let link = Link {
                    owner,
                    carrier: carrier.filter(|&id| id != owner),
                    cell,
                    delta,
                    definition: master.then(|| def.clone()),
                };
                let source = &doc.parts[i];
                let mut spec = if let Some(row) = prior {
                    keep.insert(row);
                    doc.parts[row].spec.clone()
                } else {
                    let model_id = if master {
                        carrier.unwrap()
                    } else {
                        let id = next;
                        next += 1;
                        id
                    };
                    let mut component = source.spec.component.clone();
                    component.name = format!("{} · {}", doc.name(i), k + 2);
                    component.source = None;
                    component.fixed = false;
                    component.mates.clear();
                    Profile {
                        model_id,
                        component,
                        ..Default::default()
                    }
                };
                spec.base = Some(source.instance_base(link)?);
                spec.component.pose = delta.compose(source.spec.component.pose);
                selected = spec.model_id;
                let part = Rc::new(doc.make_instance_or_part(spec)?);
                if let Some(row) = prior {
                    doc.parts[row] = part;
                } else {
                    if let Some(m) = doc.views.materials.get(&seed).cloned() {
                        doc.views.materials.insert(selected, m);
                    }
                    if hidden {
                        doc.hidden.push(doc.parts.len());
                    }
                    doc.parts.push(part);
                }
            }
        }
        let removed = old
            .into_values()
            .filter(|i| !keep.contains(i))
            .collect::<Vec<_>>();
        if !removed.is_empty() {
            for &i in &removed {
                let s = &doc.parts[i].spec;
                if !s.features.is_empty()
                    || !s.details.is_empty()
                    || !s.component.mates.is_empty()
                    || doc.views.uses_output(s.model_id)
                    || doc
                        .views
                        .images
                        .iter()
                        .any(|img| img.body == Some(s.model_id))
                {
                    return Err(format!(
                        "У экземпляра «{}» есть операции или ссылки. Сначала снимите зависимости.",
                        doc.name(i)
                    )
                    .into());
                }
            }
            doc.erase_bodies(&removed)?;
        }
        doc.selected = doc
            .row_id(selected)
            .filter(|i| !doc.hidden.contains(i))
            .or_else(|| doc.row_id(seeds[0]));
        Ok(())
    }
}
