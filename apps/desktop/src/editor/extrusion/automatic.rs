//! Choose a target using the actual swept solid in assembly coordinates.
//! The applied feature records a concrete operation, never a dynamic rule.
use super::*;

impl Input {
    fn exclusions(&mut self) -> &mut BTreeSet<u64> {
        if self.mode == Mode::Join {
            &mut self.excluded_join
        } else {
            &mut self.excluded
        }
    }

    pub(super) fn set_included(&mut self, doc: &Document, i: usize, included: bool) {
        let id = doc.parts[i].spec.model_id;
        if included {
            self.exclusions().remove(&id);
        } else {
            self.exclusions().insert(id);
        }
    }
}

impl Command {
    pub(super) fn includes(&self, doc: &Document, i: usize) -> bool {
        let excluded = if self.input.mode == Mode::Join {
            &self.input.excluded_join
        } else {
            &self.input.excluded
        };
        !excluded.contains(&doc.parts[i].spec.model_id)
    }

    pub(super) fn resolve_result(
        &mut self,
        doc: &Document,
        source: &Profile,
        params: &Params,
    ) -> Result<()> {
        let mut stock = doc.clone();
        self.restore_join_poses(&mut stock)?;
        let mut fixed = (!self.input.automatic).then_some(self.input.mode);
        if let Some((i, slot)) = self.edit {
            if slot.is_none() {
                self.input.mode = self.initial.mode;
                self.input.target = Some(i);
                return Ok(());
            }
            let reversed = params.direction == Direction::One
                && self.initial.params.direction == Direction::One
                && params.reverse != self.initial.params.reverse;
            if fixed.is_none() && !reversed {
                fixed = Some(self.initial.mode);
            }
            // Test against the material before the feature, including bodies
            // that were consumed by a previous version of this join.
            for (&j, &k) in &self.edited_slots {
                let mut spec = doc.parts[j].spec.clone();
                spec.resume_at = Some(spec.features[k].id);
                stock.parts[j] = Rc::new(spec.make()?);
            }
        }

        let tool = self.sweep(source, params)?;
        let (lo, hi) = tool.bounds()?;
        let mut hits = vec![];
        let mut contacts = vec![];
        for (i, part) in stock.finished_parts() {
            if part
                .world_box()
                .is_some_and(|(a, b)| (0..3).any(|k| a[k] > hi[k] + 1e-7 || b[k] < lo[k] - 1e-7))
            {
                continue;
            }
            if penetrates(part, &tool)? {
                hits.push(i);
            } else if fixed != Some(Mode::Cut) && joins_face(part, &tool)? {
                contacts.push(i);
            }
        }
        let visible = |i: &usize| !doc.user_hidden(*i) || self.edited_slots.contains_key(i);
        let mode = if let Some(mode) = fixed {
            mode
        } else if hits.iter().any(visible) {
            // A boss leaving a face remains additive when its far end
            // reaches another body. Starting inside stock remains a cut.
            if !params.is_revolve()
                && params.direction == Direction::One
                && contacts.iter().any(visible)
                && self.starts_on_face(&stock, source, params, &hits, &contacts)?
            {
                Mode::Join
            } else {
                Mode::Cut
            }
        } else if contacts.iter().any(visible) || self.edit.is_some() {
            Mode::Join
        } else {
            Mode::Body
        };
        self.input.mode = mode;
        if mode == Mode::Body {
            self.input.target = doc.selected;
            return Ok(());
        }
        if mode == Mode::Join {
            hits.extend(contacts);
            hits.sort_unstable();
        }
        self.targets = hits;
        if self.targets.is_empty() {
            self.input.target = None;
            let tool = if params.is_revolve() { "Тело вращения" } else { "Выдавливание" };
            return Err(if mode == Mode::Cut {
                format!("{tool} не пересекает ни одного тела")
            } else {
                format!("{tool} не соединяется ни с одним телом")
            }
            .into());
        }
        if self.initial.mode == mode
            && self.previous.is_none()
            && self.input.params == self.initial.params
        {
            for &i in &self.targets {
                let id = doc.parts[i].spec.model_id;
                let saved = self.edited_slots.contains_key(&i)
                    || self.initial.params.joined.iter().any(|o| o.id == id);
                if !saved {
                    self.initial.set_included(doc, i, false);
                    self.input.set_included(doc, i, false);
                }
            }
        }
        let preferred = self.edit.map(|(i, _)| i).or(doc.selected);
        self.input.target = self
            .targets
            .iter()
            .copied()
            .filter(|&i| self.includes(doc, i))
            .min_by_key(|i| (doc.user_hidden(*i), Some(*i) != preferred));
        if self.input.target.is_none() {
            return Err(if mode == Mode::Cut {
                "Выберите хотя бы одно тело для выреза"
            } else {
                "Выберите хотя бы одно тело для объединения"
            }
            .into());
        }
        Ok(())
    }

    fn starts_on_face(
        &self,
        stock: &Document,
        source: &Profile,
        params: &Params,
        hits: &[usize],
        contacts: &[usize],
    ) -> Result<bool> {
        // Only the start cap can establish the initial direction. In particular,
        // ending a through cut on the next plate does not turn it into a boss.
        let mut probe = params.clone();
        let mut sketch = source.clone();
        let book = sketch.book.as_mut().ok_or("Пустой эскиз")?;
        book.resolve_lengths(&mut probe.distance[0], &mut probe.start)?;
        book.depth_expr.clear();
        probe.limits[0] = None;
        // Leave headroom above the 0.001 mm minimum after subtracting
        // a non-zero start offset in floating point.
        probe.distance[0] = 0.002;
        let prefix = self.sweep(&sketch, &probe)?;
        for &i in hits {
            if !stock.user_hidden(i) && penetrates(&stock.parts[i], &prefix)? {
                return Ok(false);
            }
        }
        for &i in contacts {
            if !stock.user_hidden(i) && joins_face(&stock.parts[i], &prefix)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn apply_features(
        &self,
        doc: &Document,
        source: Profile,
        mut p: Params,
    ) -> Result<Document> {
        let cut = self.input.mode == Mode::Cut;
        let primary = self.input.target.ok_or("Выберите тело для операции")?;
        let mut targets: BTreeSet<_> = self
            .targets
            .iter()
            .copied()
            .filter(|&i| self.includes(doc, i))
            .collect();
        let mut out = doc.clone();
        self.restore_join_poses(&mut out)?;
        p.join_pose = None;
        if cut {
            p.joined.clear();
        } else {
            // Only the surviving body owns the new stage. Each operand is in
            // that body's frame. Keep detached snapshots when editing copies.
            p.joined.retain(|input| input.id == 0);
            let pose = out.parts[primary].spec.component.pose;
            if targets.len() > 1 {
                p.join_pose = Some(pose);
            }
            for &i in &targets {
                if i != primary {
                    let part = if let Some(&slot) = self.edited_slots.get(&i) {
                        let mut spec = doc.parts[i].spec.clone();
                        spec.remove_feature_at(slot)?;
                        Rc::new(spec.make()?)
                    } else {
                        out.parts[i].clone()
                    };
                    p.joined.push(model3::Operand::new(&part, pose)?);
                }
            }
            targets = BTreeSet::from([primary]);
        }
        p.cut_group = if cut && targets.len() > 1 {
            Some(match p.cut_group {
                Some(group) => group,
                None => doc
                    .parts
                    .iter()
                    .chain(doc.deferred.iter().map(|(p, _)| p))
                    .flat_map(|part| part.spec.cut_groups())
                    .max()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or("Исчерпаны номера групп вырезов")?,
            })
        } else {
            None
        };
        // Build every affected body on a private copy. Publish all changes in
        // one undo step only if every boolean and the assembly solve succeed.
        let mut affected = targets.clone();
        affected.extend(self.edited_slots.keys());
        let mut staged = BTreeMap::new();
        for i in affected {
            let mut base = out
                .parts
                .get(i)
                .ok_or("Не найдено целевое тело")?
                .spec
                .clone();
            let slot = self.edited_slots.get(&i).copied();
            if targets.contains(&i) {
                let feature = Feature {
                    outer_support: false,
                    reserve: None,
                    id: slot.map_or(0, |k| base.features[k].id),
                    frame: Pose::from_frame(self.frame)
                        .relative(base.component.pose)
                        .frame(),
                    pull: Some(p.clone()),
                    book: source.book.clone(),
                    rules: vec![],
                    witness: None,
                    tool: Tool::Poly,
                    points: vec![],
                    cut,
                    depth: 1.,
                };
                if let Some(k) = slot {
                    base.features[k] = feature;
                } else {
                    base.insert_feature(feature);
                }
            } else if let Some(k) = slot {
                base.remove_feature_at(k)?;
            }
            base.seed(&doc.variables);
            staged.insert(base.model_id,base);
        }
        if !cut {
            out.hidden.retain(|v| *v != primary);
        }
        out.selected = Some(primary);
        if self.edit.is_some() {
            // Assemble the entire cut group before resolving any dependent step.
            out.rebuild_profiles(true, |s| {
                if let Some(base)=staged.remove(&s.model_id) { *s=base; }
                Ok(())
            })?;
        } else {
            for (id,base) in staged {
                let i=out.row_id(id).ok_or("Тело не найдено")?;
                out.parts[i]=Rc::new(base.make().map_err(|e| format!("{} · {e}",doc.name(i)))?);
            }
            out.solve()?;
        }
        Ok(out)
    }

    fn sweep(&self, source: &Profile, params: &Params) -> Result<solidarcad_step::Body> {
        let book = source.book.as_ref().ok_or("Пустой эскиз")?;
        let mut p = params.clone();
        book.resolve_lengths(&mut p.distance[0], &mut p.start)?;
        let (offset, depth) = p.interval(Some(book))?;
        let (body, volume) = book.extrude_with_params("XY", offset, depth, Some(&p))?;
        let (body, _) = p.trim(body, volume, XY)?;
        if self.frame != XY {
            Pose::from_frame(self.frame).apply(&body)?;
        }
        Ok(body)
    }
}

fn penetrates(part: &Part, tool: &solidarcad_step::Body) -> Result<bool> {
    match part.body()?.interiors_disjoint(tool)? {
        Some(disjoint) => Ok(!disjoint),
        None => Ok(solidarcad_step::overlap(part.body()?, tool)? > 1e-8),
    }
}

fn joins_face(part: &Part, tool: &solidarcad_step::Body) -> Result<bool> {
    Ok(solidarcad_step::combine(part.body()?.copy()?, tool.copy()?, XY, false).is_ok())
}
