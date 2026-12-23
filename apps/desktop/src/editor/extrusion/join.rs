//! A join owns one feature on the surviving body. The other input bodies
//! stay in the dependency graph so editing or rolling back can release them.
use super::*;

impl Params {
    pub(in crate::editor) fn has_join_inputs(&self) -> bool {
        !self.joined.is_empty()
    }

    pub(super) fn detach_join(&mut self) {
        for input in &mut self.joined {
            input.id = 0;
        }
    }

    pub(super) fn sync_join(&mut self, doc: &Document, pose: Pose) -> Result<()> {
        // Source records belong to the result's original local coordinates.
        // Moving the result must not pull the operands back to world space.
        let pose = self.join_pose.unwrap_or(pose);
        for input in &mut self.joined {
            if input.id != 0 {
                let src = doc
                    .parts
                    .iter()
                    .find(|p| p.spec.model_id == input.id)
                    .ok_or("Не найдено тело для объединения")?;
                *input = model3::Operand::new(src, pose)?;
            }
        }
        Ok(())
    }

    pub(in crate::editor) fn join_bodies(
        &self,
        base: solidarcad_step::Body,
        tool: solidarcad_step::Body,
        frame: Frame,
        cut: bool,
    ) -> Result<(solidarcad_step::Body, f64)> {
        if cut || self.joined.len() >= 100 {
            return Err("Неверный набор тел для объединения".into());
        }
        let inputs = self
            .joined
            .iter()
            .map(model3::Operand::body)
            .collect::<Result<Vec<_>>>()?;
        solidarcad_step::combine_with_inputs(base, tool, frame, false, inputs)
    }
}

impl Command {
    // When editing a translated or rotated join, reveal the original inputs
    // at their current positions relative to the owning body.
    pub(super) fn restore_join_poses(&self, stock: &mut Document) -> Result<()> {
        let Some((owner, Some(_))) = self.edit else {
            return Ok(());
        };
        let Some(original) = self.initial.params.join_pose else {
            return Ok(());
        };
        let current = stock.parts[owner].spec.component.pose;
        if original != current {
            for input in &self.initial.params.joined {
                if input.id != 0
                    && let Some(part) = stock.parts.iter_mut().find(|p| p.spec.model_id == input.id)
                {
                    let mut spec = part.spec.clone();
                    spec.component.pose = current.compose(spec.component.pose.relative(original));
                    *part = Rc::new(spec.make()?);
                }
            }
        }
        Ok(())
    }
}

impl Profile {
    pub(in crate::editor) fn has_join_inputs(&self) -> bool {
        self.features
            .iter()
            .any(|op| op.pull.as_ref().is_some_and(Params::has_join_inputs))
    }

    pub(super) fn join_sources(&self) -> impl Iterator<Item = u64> + '_ {
        self.features
            .iter()
            .enumerate()
            .filter(|(k, _)| !self.suppressed.contains(k))
            .filter_map(|(_, f)| f.pull.as_ref())
            .flat_map(|p| &p.joined)
            .map(|input| input.id)
            .filter(|&id| id != 0)
    }
}

impl Document {
    pub(in crate::editor) fn joined_stock(&self) -> BTreeSet<u64> {
        let mut ids = BTreeSet::new();
        for part in &self.parts {
            // Exclusions and consumed stock both leave an editable construction
            // history, but contribute no separate solid to the finished model.
            if (part.spec.has_join_inputs()
                || part
                    .spec
                    .details
                    .iter()
                    .any(|d| matches!(d.kind, Kind::Exclude)))
                && let Ok(active) = part.spec.active_inputs()
            {
                ids.extend(active.join_sources());
                if active
                    .details
                    .iter()
                    .any(|d| !d.disabled && matches!(d.kind, Kind::Exclude))
                {
                    ids.insert(active.model_id);
                }
            }
        }
        ids
    }

    pub(in crate::editor) fn user_hidden(&self, i: usize) -> bool {
        self.hidden.contains(&i) && !self.join_hidden.contains(&self.parts[i].spec.model_id)
    }

    // Undo, history markers and feature edits can all expose a former input.
    // Keep an explicitly hidden input hidden when returning it to the model.
    pub(in crate::editor) fn sync_join_visibility(&mut self) {
        let consumed = self.joined_stock();
        if self.join_hidden.is_empty() && consumed.is_empty() {
            return;
        }
        self.hidden
            .retain(|&i| !self.join_hidden.contains(&self.parts[i].spec.model_id));
        self.join_hidden.clear();
        for (i, part) in self.parts.iter().enumerate() {
            let id = part.spec.model_id;
            if consumed.contains(&id) && !self.hidden.contains(&i) {
                self.hidden.push(i);
                self.join_hidden.insert(id);
            }
        }
        if self
            .selected
            .and_then(|i| self.parts.get(i))
            .is_some_and(|part| consumed.contains(&part.spec.model_id))
        {
            self.selected = (0..self.parts.len()).find(|i| !self.hidden.contains(i));
        }
    }
}
