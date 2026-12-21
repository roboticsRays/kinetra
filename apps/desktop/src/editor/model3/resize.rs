//! Resize an existing ordered set of outputs in the panel's trial document.
//! Array/plane positions are ordinal. A surviving shaped cut must follow its solid.
use super::*;

// Operands are in the same local frame, before later features or assembly
// placements. Identical envelopes alone cannot distinguish complementary cuts.
struct Fragment {
    body: solidarcad_step::Body,
    bounds: BodyBox,
    volume: f64,
}
impl Fragment {
    fn read(src: &Operand) -> Result<Self> {
        let (body, _) =
            solidarcad_step::Body::from_record(&serde_json::from_str(&src.record)?, false)?;
        let bounds = body.bounds()?;
        let volume = body.volume(1e-9)?;
        if !valid_box(&bounds) || !volume.is_finite() || volume <= 0. {
            return Err("Повреждена геометрия части".into());
        }
        Ok(Self {
            body,
            bounds,
            volume,
        })
    }
    fn same(&self, other: &Self) -> Result<bool> {
        let eps = 1e-7 * self.volume.min(other.volume);
        if (self.volume - other.volume).abs() > eps
            || (0..3).any(|k| {
                (self.bounds.0[k] - other.bounds.0[k]).abs() > 1e-6
                    || (self.bounds.1[k] - other.bounds.1[k]).abs() > 1e-6
            })
        {
            return Ok(false);
        }
        let common = solidarcad_step::overlap(&self.body, &other.body)?;
        Ok((common - self.volume).abs() <= eps && (common - other.volume).abs() <= eps)
    }
}

// Return previous piece number per new output. Match unmodified solids
// first. Only the remaining edited pieces use the kernel's relative order.
fn match_pieces(previous: &[&Operand], next: &[Operand]) -> Result<Vec<Option<usize>>> {
    let a = previous
        .iter()
        .map(|o| Fragment::read(o))
        .collect::<Result<Vec<_>>>()?;
    let b = next
        .iter()
        .map(Fragment::read)
        .collect::<Result<Vec<_>>>()?;
    let mut matched = vec![None; b.len()];
    let mut free = vec![true; a.len()];
    for (j, new) in b.iter().enumerate() {
        for (i, old) in a.iter().enumerate() {
            if free[i] && (previous[i].record == next[j].record || old.same(new)?) {
                matched[j] = Some(i);
                free[i] = false;
                break;
            }
        }
    }
    let mut remaining = (0..free.len()).filter(|&i| free[i]);
    for slot in &mut matched {
        if slot.is_none() {
            *slot = remaining.next();
        }
    }
    Ok(matched)
}

fn generated_label(label: &str, name: &str, stage: u64, piece: usize, anonymous: bool) -> bool {
    label == Editor::split_label(name, 1, piece)
        || anonymous
            && (1..=100).any(|n| {
                [1, stage]
                    .into_iter()
                    .any(|k| label == Editor::split_label(&format!("Тело {n}"), k, piece))
            })
}

impl Document {
    // Called in solver order, once the new sketch links, operands and
    // projections are known. A later split sees the result of earlier
    // splits, not the geometry cached when the edit started.
    pub(in crate::editor) fn resize_splits(
        &mut self,
        mut i: usize,
        spec: &mut Profile,
        floor: u64,
    ) -> Result<(usize, bool)> {
        let selection = self
            .selected
            .and_then(|k| self.parts.get(k))
            .map(|p| p.spec.model_id);
        let mut changed = false;
        for j in 0..spec.active_counts()?.1 {
            let step = &spec.details[j];
            if step.disabled {
                continue;
            }
            let Kind::Model(op) = &step.kind else {
                continue;
            };
            if op.key != "split_body" || !op.shaped_cut() {
                continue;
            }
            // The input can lack earlier steps deleted in this transaction.
            // Find the old row by identity, not the new detail index.
            let old = self.parts[i]
                .spec
                .details
                .iter()
                .position(|d| d.id == step.id)
                .ok_or("Исходное разделение не найдено")?;
            let mut panel = Panel::new(op.clone(), Target::Edit(i, Some(old)), Some(i));
            let ids = self
                .parts
                .iter()
                .map(|p| p.spec.model_id)
                .collect::<Vec<_>>();
            panel
                .resize_outputs(self, Some(spec), floor)
                .map_err(|e| format!("Разделение B{} · шаг {} · {e}", spec.model_id, step.id))?;
            let Target::Edit(next, _) = panel.target else {
                unreachable!()
            };
            // Retiring a sibling also shifts index-based references in the
            // pending profile. The document remapper has already checked that
            // no live mate/projection points at a retired body.
            if ids.len() != self.parts.len() {
                changed = true;
                if ids.len() > self.parts.len() {
                    for (k, &id) in ids.iter().enumerate().rev() {
                        if self.parts.iter().any(|p| p.spec.model_id == id) {
                            continue;
                        }
                        spec.shift_links(k)?;
                        for m in &mut spec.component.mates {
                            if m.target == k {
                                return Err("Сначала удалите сопряжение".into());
                            }
                            if m.target > k {
                                m.target -= 1;
                            }
                        }
                    }
                }
            }
            i = next;
            spec.details[j].kind = Kind::Model(panel.op);
        }
        self.selected = selection.map(|id| {
            self.parts
                .iter()
                .position(|p| p.spec.model_id == id)
                .unwrap_or(i)
        });
        Ok((i, changed))
    }

    pub(in crate::editor) fn retire_split(&mut self, id: u64) -> Result<()> {
        let i = self
            .parts
            .iter()
            .position(|p| p.spec.model_id == id)
            .ok_or("Удалён результат разделения")?;
        let spec = &self.parts[i].spec;
        let op = spec.base.as_ref().ok_or("Не найдена основа")?;
        let [owner, stage] = op.split_origin().ok_or("Нет источника разделения")?;
        let j = self
            .parts
            .iter()
            .position(|p| p.spec.model_id == owner)
            .ok_or("Не найден источник разделения")?;
        let piece = op.args.get("piece").and_then(V::as_u64).unwrap_or(1) as usize;
        let parent = &self.parts[j].spec.component;
        let anonymous = parent.name.trim().is_empty() && parent.code.is_empty();
        let mut expected = project::Component::default();
        expected.pose = parent.pose;
        expected.name = Editor::split_label(&self.name(j), stage, piece + 1);
        if generated_label(
            &spec.component.name,
            &self.name(j),
            stage,
            piece + 1,
            anonymous,
        ) {
            expected.name.clone_from(&spec.component.name);
        }
        let selected = self
            .selected
            .and_then(|k| self.parts.get(k))
            .map(|p| p.spec.model_id);
        self.retire_output(i, expected)?;
        self.selected =
            selected.and_then(|id| self.parts.iter().position(|p| p.spec.model_id == id));
        Ok(())
    }
    fn retire_output(&mut self, i: usize, generated: project::Component) -> Result<()> {
        let p = &self.parts[i].spec;
        let id = p.model_id;
        if id == 0
            || p.component != generated
            || !p.features.is_empty()
            || !p.details.is_empty()
            || p.book.is_some()
            || p.shared.is_some()
            || !p.rules.is_empty()
            || self.views.uses_output(id)
            || self.drawing.references_output(id)
        {
            return Err(format!("У детали B{id} есть изменения или ссылки. Сначала отсоедините её или снимите зависимости.").into());
        }
        // This checks mates, base references and feature dependencies, and
        // adjusts all index-based sketch links before removing a row.
        self.unlink(i)?;
        self.parts.remove(i);
        self.hidden.retain(|&j| j != i);
        for j in &mut self.hidden {
            if *j > i {
                *j -= 1;
            }
        }
        self.views.items.remove(&id);
        Ok(())
    }
}
impl Panel {
    pub(super) fn resize_outputs(
        &mut self,
        d: &mut Document,
        input: Option<&Profile>,
        floor: u64,
    ) -> Result<()> {
        let Target::Edit(i, slot) = self.target else {
            return Ok(());
        };
        let spec = &d.parts.get(i).ok_or("Тело удалено")?.spec;
        let owner = spec.model_id;
        let mut operands = Vec::new();
        let mut shaped = false;
        let (old, new, step) = match (self.op.key.as_str(), slot) {
            ("pattern.path", None) => {
                let old = spec
                    .base
                    .as_ref()
                    .and_then(|op| op.derived.as_ref())
                    .ok_or("Не найден массив")?;
                let count = self.op.result_count()?;
                if old.piece != 0 || old.owner != 0 {
                    return Err("Измените первую копию массива".into());
                }
                (old.total, count, None)
            }
            ("split_body", Some(j)) => {
                let detail = spec.details.get(j).ok_or("Операция удалена")?;
                let Kind::Model(before) = &detail.kind else {
                    return Err("Нет шага разделения".into());
                };
                if before.key != "split_body" {
                    return Err("Исходный шаг разделения заменён".into());
                }
                shaped = before.shaped_cut() && self.op.shaped_cut();
                if self.op.shaped_cut() || before.cut_count()? < self.op.cut_count()? {
                    let mut original = input.unwrap_or(spec).clone();
                    original.resume_at = Some(detail.id);
                    original.component.pose = Default::default();
                    operands = self.op.split_operands(&original.make()?)?;
                }
                (before.cut_count()?, self.op.cut_count()?, Some(detail.id))
            }
            _ => return Ok(()),
        };
        if old == new && (!shaped || old < 2) {
            return Ok(());
        }
        if old != new && (owner == 0 || !d.deferred.is_empty() || spec.component.source.is_some()) {
            return Err(
                "Для смены количества восстановите историю и выберите локальную операцию".into(),
            );
        }
        if d.parts.len() + new.saturating_sub(old) > 100 {
            return Err("Предел проекта — 100 тел".into());
        }
        let mut existing = std::collections::BTreeMap::new();
        for (index, p) in d.parts.iter().enumerate() {
            let Some(op) = p.spec.base.as_ref() else {
                continue;
            };
            let piece = if let Some(source) = step {
                if op.key != "split_result"
                    || op.tool.as_ref().map(|t| t.id) != Some(owner)
                    || op.args["source_step"].as_u64() != Some(source)
                {
                    continue;
                }
                let n = op
                    .args
                    .get("piece")
                    .map_or(Some(1), V::as_u64)
                    .ok_or("Нет номера части")?;
                n.checked_sub(1).ok_or("Нет номера части")? as usize
            } else {
                if index != i && op.owner() != Some(owner) {
                    continue;
                }
                op.derived.as_ref().ok_or("Потерян номер копии")?.piece
            };
            if piece >= old || existing.insert(piece, index).is_some() {
                return Err("Нарушена нумерация связанных тел".into());
            }
        }
        if existing.len() != old && old == new {
            // An independent copy has explicitly left the feature.
            return Ok(());
        }
        if existing.len() != old {
            return Err("В операции есть удалённые или независимые части. Восстановите комплект перед сменой количества.".into());
        }
        let layout = if shaped {
            let previous = existing
                .values()
                .map(|&j| {
                    d.parts[j]
                        .spec
                        .base
                        .as_ref()
                        .and_then(|op| op.tool.as_ref())
                        .ok_or_else(|| "Нет геометрии части".into())
                })
                .collect::<Result<Vec<_>>>()?;
            match_pieces(&previous, &operands)?
        } else {
            (0..new).map(|p| (p < old).then_some(p)).collect()
        };
        let ids = existing
            .values()
            .map(|&j| d.parts[j].spec.model_id)
            .collect::<Vec<_>>();
        let name = d.name(i);
        let numbered = spec.component.name.trim().is_empty() && spec.component.code.is_empty();
        let pose = spec.component.pose;
        let metadata = |piece: usize, id: u64| {
            let mut c = project::Component::default();
            if let Some(step) = step {
                c.pose = pose;
                c.name = Editor::split_label(&name, step, piece + 2);
            } else {
                c.name = format!("Массив по пути · B{id}");
            }
            c
        };
        if let Some(src) = self.op.derived.as_mut() {
            src.total = new;
        }
        if new < old {
            let mut retired = existing
                .iter()
                .filter(|(n, _)| !layout.contains(&Some(**n)))
                .map(|(&n, &j)| (j, n))
                .collect::<Vec<_>>();
            retired.sort_unstable();
            for (j, piece) in retired.into_iter().rev() {
                let spec = &d.parts[j].spec;
                let mut expected = metadata(piece, spec.model_id);
                // Anonymous source names are row numbers. Their original
                // number remains in a generated label after a browser reorder.
                if let Some(stage) = step
                    && generated_label(&spec.component.name, &name, stage, piece + 2, numbered)
                {
                    expected.name.clone_from(&spec.component.name);
                }
                d.retire_output(j, expected)?;
            }
        }
        for (piece, previous) in layout.into_iter().enumerate() {
            if previous == Some(piece) {
                continue;
            }
            let mut op = self.op.clone();
            if let Some(id) = step {
                op.key = "split_result".into();
                op.args["source_step"] = json!(id);
                op.args["piece"] = json!(piece + 1);
                op.tool = Some(
                    operands
                        .get(piece)
                        .ok_or("Потерян результат разделения")?
                        .clone(),
                );
                op.chain = None;
            } else {
                let src = op.derived.as_mut().ok_or("Потерян источник массива")?;
                src.owner = owner;
                src.piece = piece;
            }
            if let Some(old_piece) = previous {
                // Retirement can shift every browser index.
                let id = ids[old_piece];
                let j = d
                    .parts
                    .iter()
                    .position(|p| p.spec.model_id == id)
                    .ok_or("Потеряна часть разделения")?;
                let mut profile = d.parts[j].spec.clone();
                if profile.component.name == metadata(old_piece, id).name
                    || step.is_some()
                        && profile.component.name == Editor::split_label(&name, 1, old_piece + 2)
                {
                    profile.component.name = metadata(piece, id).name;
                }
                profile.base = Some(op);
                d.parts[j] = Rc::new(profile.make()?);
                continue;
            }
            let id = d.next_id().max(floor);
            let mut result = Profile {
                base: Some(op),
                model_id: id,
                component: metadata(piece, id),
                ..Default::default()
            };
            result.seed(&d.variables);
            d.parts.push(Rc::new(result.make()?));
        }
        let i = d
            .parts
            .iter()
            .position(|p| p.spec.model_id == owner)
            .ok_or("Потерян источник операции")?;
        self.target = Target::Edit(i, slot);
        d.selected = Some(i);
        Ok(())
    }
}
