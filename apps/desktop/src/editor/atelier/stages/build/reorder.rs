//! Reorder visible assembly events in one transaction. The slot is a
//! boundary in the original history, before extracting the selected rows.
use super::*;

struct Layout {
    events: Vec<BuildEvent>,
    marker: usize,
}

fn layout(
    before: &[BuildEvent],
    at: usize,
    rows: &BTreeSet<usize>,
    slot: usize,
    active: Option<bool>,
) -> Result<Layout> {
    if rows.is_empty() || rows.last().is_some_and(|&i| i >= before.len()) || at > before.len() {
        return Err("Отметьте существующие этапы сборки".into());
    }
    let slot = slot.min(before.len());
    let insert = slot - rows.range(..slot).count();
    let mut placed = Vec::new();
    let mut moving = Vec::new();
    for (i, &key) in before.iter().enumerate() {
        if rows.contains(&i) {
            moving.push((key, active.unwrap_or(i < at)));
        } else {
            placed.push((key, i < at));
        }
    }
    placed.splice(insert..insert, moving);
    let marker = if active.is_some() {
        let n = placed.iter().take_while(|(_, on)| *on).count();
        if placed[n..].iter().any(|(_, on)| *on) {
            return Err("Эта позиция меняет состояние других этапов. Выберите другую позицию или сохраните номер указателя.".into());
        }
        n
    } else {
        at
    };
    Ok(Layout {
        events: placed.into_iter().map(|(key, _)| key).collect(),
        marker,
    })
}

impl Document {
    // Implicit split bodies are stored as bases in the file but travel with
    // their producer. A legacy output that was explicitly activated later
    // remains an independent row, always after its producer.
    fn apply_assembly_order(&mut self, events: &[BuildEvent]) -> Result<()> {
        self.views.build.check_folders(events)?;
        let origins = self.split_origins();
        let visible = events.iter().copied().collect::<BTreeSet<_>>();
        let mut hidden = BTreeMap::<Step, Vec<BuildEvent>>::new();
        for e in self.stored_build() {
            if let Base(id) = e
                && !visible.contains(&e)
            {
                let key = origins.get(&id).ok_or("Не найден источник части")?;
                hidden.entry(*key).or_default().push(e);
            }
        }
        let mut order = Vec::new();
        let mut done = BTreeSet::new();
        let mut steps = Vec::new();
        for &e in events {
            match e {
                Operation(key) => {
                    if let Some(bases) = hidden.remove(&key) {
                        order.extend(bases);
                    }
                    done.insert(key);
                    steps.push(key);
                }
                Base(id) if origins.get(&id).is_some_and(|k| !done.contains(k)) => {
                    return Err("Нельзя переместить часть перед её разделением".into());
                }
                _ => {}
            }
            order.push(e);
        }
        if !hidden.is_empty() {
            return Err("Потерян шаг разделения".into());
        }
        for p in &mut self.parts {
            let s = &p.spec;
            let ids = steps
                .iter()
                .filter(|k| k[0] == s.model_id)
                .map(|k| k[1])
                .collect::<Vec<_>>();
            let local = s.order();
            if local.iter().map(|q| q.id(s)).eq(ids.iter().copied()) {
                continue;
            }
            let mut available = local
                .into_iter()
                .map(|q| (q.id(s), q))
                .collect::<BTreeMap<_, _>>();
            let sorted = ids
                .iter()
                .map(|id| available.remove(id).ok_or("Потеряна операция детали"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            if !available.is_empty() {
                return Err("Потеряна операция детали".into());
            }
            *p = Rc::new(s.in_order(sorted)?.make()?);
        }
        self.views.sequence = steps;
        self.views.build.order = order;
        self.check_sequence()?;
        self.check_build()?;
        self.solve()?;
        if self.build_order() != events {
            return Err("Порядок не соответствует результатам перестроения".into());
        }
        Ok(())
    }

    fn reordered_build(
        &self,
        rows: &BTreeSet<usize>,
        slot: usize,
        active: Option<bool>,
    ) -> Result<Option<Document>> {
        self.place_events(rows, slot, active, None)
    }

    pub(super) fn place_events(
        &self,
        rows: &BTreeSet<usize>,
        slot: usize,
        active: Option<bool>,
        folders: Option<Build>,
    ) -> Result<Option<Document>> {
        let (at, n) = self.build_range();
        let at = at.ok_or("Для перестановки сначала выберите этап общей истории")?;
        let old = self.build_order();
        let Layout { events, marker } = layout(&old, at, rows, slot, active)?;
        if old == events {
            let mut next = if at == marker {
                self.clone()
            } else {
                self.build_at(marker)?
            };
            if let Some(b) = folders {
                next.views.build.folders = b.folders;
            }
            next.check_build()?;
            return Ok(
                (at != marker || self.views.build.folders != next.views.build.folders)
                    .then_some(next),
            );
        }
        let mut full = self.build_at(n)?;
        if let Some(b) = folders {
            full.views.build.folders = b.folders;
        }
        full.apply_assembly_order(&events)?;
        // A successful final solve alone misses a sketch moved after its
        // extrusion. Check every changed prefix, including parked rows.
        let first = old.iter().zip(&events).position(|(a, b)| a != b).unwrap();
        let last = old.iter().zip(&events).rposition(|(a, b)| a != b).unwrap();
        let mut result = None;
        for pos in first + 1..=last {
            let d = full
                .build_at(pos)
                .map_err(|e| format!("Этап {pos} не строится · {e}"))?;
            if pos == marker {
                result = Some(d);
            }
        }
        if result.is_none() {
            result = Some(full.build_at(marker)?);
        }
        Ok(result)
    }
}

pub(super) fn placement_controls(
    ui: &mut Ui,
    at: Option<usize>,
    n: usize,
    slot: &mut usize,
    active: &mut Option<bool>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label("После строки");
        ui.add(DragValue::new(slot).range(0..=n));
        if ui.button("В начало").clicked() {
            *slot = 0;
        }
        if let Some(k) = at
            && ui.button("К указателю").clicked()
        {
            *slot = k;
        }
        if ui.button("В конец").clicked() {
            *slot = n;
        }
    });
    ui.small("Номер строки до перестановки. Ноль означает начало истории.");
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(active, None, "Сохранить номер указателя");
        ui.selectable_value(active, Some(true), "Активировать");
        ui.selectable_value(active, Some(false), "Отложить");
    });
}

impl Editor {
    pub(in crate::editor) fn reorder_menu(&mut self, ui: &mut Ui) {
        let mut apply = false;
        ui.menu_button("Порядок", |ui| {
            ui.set_width(390.);
            let (names, _) = self.event_names();
            let order = self.doc.build_order();
            let (at, n) = self.doc.build_range();
            let p = &mut self.project;
            ui.small("Отметьте этапы. Их взаимный порядок сохранится.");
            event_list(ui, "order_stages", order.len()).show(ui, |ui| {
                for (i, key) in order.iter().enumerate() {
                    let Some(name) = names.get(key) else {
                        continue;
                    };
                    let mut checked = p.reorder_rows.contains(&i);
                    let after = if at.is_some_and(|k| i >= k) {
                        " · отложено"
                    } else {
                        ""
                    };
                    if ui
                        .checkbox(&mut checked, format!("{} · {name}{after}", i + 1))
                        .changed()
                    {
                        if checked {
                            p.reorder_rows.insert(i);
                        } else {
                            p.reorder_rows.remove(&i);
                        }
                    }
                }
            });
            ui.separator();
            placement_controls(ui, at, n, &mut p.reorder_slot, &mut p.reorder_active);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!p.reorder_rows.is_empty(), Button::new("Переставить"))
                    .clicked()
                {
                    apply = true;
                    ui.close_menu();
                }
                if ui.button("Снять все").clicked() {
                    p.reset_reorder();
                }
            });
        });
        if apply {
            let p = &self.project;
            let change =
                self.doc
                    .reordered_build(&p.reorder_rows, p.reorder_slot, p.reorder_active);
            self.project.delete_preview = None;
            self.project.impact = None;
            match change {
                Ok(Some(next)) => {
                    let (at, n) = next.build_range();
                    let rev = self.doc.revision;
                    self.change(next);
                    if self.doc.revision != rev {
                        self.message =
                            format!("Порядок сохранён в истории · этап {}/{n}", at.unwrap_or(n));
                        self.nav.build_mode = true;
                    }
                }
                Ok(None) => {
                    self.project.impact =
                        Some("Этапы уже в этой позиции. Указатель не изменился.".into())
                }
                Err(e) => self.project.impact = Some(format!("Перестановка отклонена · {e}")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cascade() -> Result<Document> {
        File::load(&home::sample_path("view3d-cascade-before.sldrcad"))?.build_at(3)
    }
    #[test]
    fn reorder_layout_protects_the_unselected_prefix_for_every_slot() {
        let before = [
            Base(1),
            Sketch(2),
            Operation([1, 1]),
            Sketch(5),
            Operation([1, 2]),
        ];
        for at in 0..=5 {
            for mask in 1usize..32 {
                let rows = (0..5)
                    .filter(|i| mask & (1usize << *i) != 0)
                    .collect::<BTreeSet<_>>();
                for slot in 0..=6 {
                    for active in [None, Some(false), Some(true)] {
                        let outcome = layout(&before, at, &rows, slot, active);
                        let mut expected = Vec::new();
                        for i in 0..=5 {
                            if i == slot.min(5) {
                                expected.extend(rows.iter().copied());
                            }
                            if i < 5 && !rows.contains(&i) {
                                expected.push(i);
                            }
                        }
                        let enabled = expected
                            .iter()
                            .map(|&i| {
                                if rows.contains(&i) {
                                    active.unwrap_or(i < at)
                                } else {
                                    i < at
                                }
                            })
                            .collect::<Vec<_>>();
                        let compatible =
                            active.is_none() || !enabled.windows(2).any(|p| p == [false, true]);
                        assert_eq!(outcome.is_ok(), compatible);
                        if let Ok(plan) = outcome {
                            assert!(
                                plan.events
                                    .iter()
                                    .copied()
                                    .eq(expected.iter().map(|&i| before[i]))
                            );
                            assert_eq!(plan.marker, enabled.iter().filter(|v| **v).count());
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn reorder_assembly_active_marker_includes_implicit_outputs_after_reopen() -> Result<()> {
        let d = cascade()?;
        let initial = d.bytes()?;
        for (case, rows, slot, active, indices, at, count) in [
            ("one", vec![3], 1, Some(true), [0, 3, 1, 2, 4], 4, 3),
            ("two", vec![3, 1], 0, Some(true), [1, 3, 0, 2, 4], 4, 3),
            ("same", vec![4, 3], 3, Some(true), [0, 1, 2, 3, 4], 5, 4),
            ("hold", vec![2], 3, Some(false), [0, 1, 2, 3, 4], 2, 1),
            ("fixed", vec![3], 1, None, [0, 3, 1, 2, 4], 3, 1),
        ] {
            let new = d
                .reordered_build(&rows.into_iter().collect(), slot, active)?
                .unwrap();
            let original = d.build_order();
            assert!(
                new.build_order()
                    .iter()
                    .copied()
                    .eq(indices.iter().map(|&k| original[k]))
            );
            assert_eq!(new.build_range(), (Some(at), 5));
            assert_eq!(new.parts.len(), count);
            let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
            e.doc = d.clone();
            e.change(new);
            assert_eq!(e.undo.len(), 1);
            let bytes = e.doc.bytes()?;
            if let Some(dir) = std::env::var_os("REORDER_EXAMPLE") {
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("view3d-reorder-{case}.sldrcad")),
                    &bytes,
                )?;
            }
            e.travel(false);
            assert_eq!(initial, e.doc.bytes()?);
            e.travel(true);
            assert_eq!(bytes, e.doc.bytes()?);
            let opened = File::restore(serde_json::from_slice(&bytes)?)?;
            assert_eq!(opened.build_range(), (Some(at), 5));
            for k in 0..=5 {
                let model = opened.build_at(k)?;
                let expected = indices[..k]
                    .iter()
                    .map(|i| [1usize, 0, 2, 0, 1][*i])
                    .sum::<usize>();
                assert_eq!(model.parts.len(), expected, "{case} {k}");
            }
        }
        Ok(())
    }
    #[test]
    fn reorder_assembly_rejects_split_before_sketch_gaps_and_invalid_marker() -> Result<()> {
        let d = cascade()?;
        let before = d.bytes()?;
        for (index, slot, active) in [
            (2, 1, None),
            (3, 1, Some(false)),
            (2, 5, Some(false)),
            (0, 5, None),
            (3, 5, None),
        ] {
            assert!(
                d.reordered_build(&BTreeSet::from([index]), slot, active)
                    .is_err(),
                "{index} {slot}"
            );
        }
        assert!(d.reordered_build(&BTreeSet::from([2]), 3, None)?.is_none());
        assert_eq!(before, d.bytes()?);
        let folders = File::load(&home::sample_path("view3d-folders.sldrcad"))?;
        assert!(
            folders
                .reordered_build(&BTreeSet::from([3]), 1, None)
                .is_err()
        );
        let mates = File::load(&home::sample_path("view3d-mates-result.sldrcad"))?;
        assert!(
            mates
                .reordered_build(&BTreeSet::from([2]), 0, None)
                .is_err()
        );
        Ok(())
    }
}
