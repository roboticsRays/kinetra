//! Inspect dependencies on the complete model, including the suspended suffix.
//! No transaction or save is started by the report.
use super::*;

#[derive(Default)]
pub(super) struct Impact {
    links: BTreeSet<String>,
    direct: BTreeSet<String>,
    missing_base: BTreeSet<String>,
    outputs: BTreeSet<String>,
    problem: Option<String>,
}

impl Impact {
    pub(super) fn describe(&self, label: &str) -> String {
        let mut lines = vec![format!("Удаление без зависимых этапов · {label}")];
        for (caption, items) in [
            ("Требуют исходный эскиз", &self.direct),
            ("Потеряют основу", &self.missing_base),
            ("Результаты операции", &self.outputs),
            ("Связи для проверки", &self.links),
        ] {
            if !items.is_empty() {
                lines.push(format!("{caption} · {}", items.len()));
                lines.extend(items.iter().map(|s| format!("• {s}")));
            }
        }
        lines.push(match &self.problem {
            Some(e) => format!("Первая причина отказа · {e}"),
            None => "Пробное перестроение прошло. Проверьте форму остальных деталей.".to_owned(),
        });
        lines.join("\n")
    }
}

impl Document {
    pub(super) fn impact(&self, key: BuildEvent) -> Result<Impact> {
        // Recreate the suffix even when it contains a separate body cursor.
        let full = self
            .build_at(self.build_range().1)
            .map_err(|e| format!("Не удалось восстановить историю для проверки · {e}"))?;
        let mut report = Impact::default();
        let mut sources = BTreeSet::new();
        let mut downstream = BTreeSet::new();
        match key {
            Base(id) => {
                sources.insert(id);
            }
            Sketch(id) => {
                downstream.insert(id);
                for part in &full.parts {
                    let s = &part.spec;
                    let owner = s.model_id;
                    for k in s.sketch_consumers(id) {
                        let text = match k {
                            Base(_) => format!("B{owner} · основа"),
                            Operation([_, step]) => {
                                let stage = s
                                    .order()
                                    .into_iter()
                                    .find(|q| q.id(s) == step)
                                    .ok_or("Нет операции")?;
                                let title = match stage {
                                    Stage::Detail(k) => s.details[k].title(),
                                    Stage::Feature(k) => s.features[k].name().to_owned(),
                                };
                                format!("B{owner} · #{step} · {title}")
                            }
                            _ => continue,
                        };
                        report.direct.insert(text);
                    }
                }
            }
            Datum(_) => {}
            Operation([id, step]) => {
                let body = full
                    .parts
                    .iter()
                    .find(|p| p.spec.model_id == id)
                    .ok_or("Нет тела")?;
                let s = &body.spec;
                for stage in s
                    .order()
                    .into_iter()
                    .skip_while(|q| q.id(s) != step)
                    .skip(1)
                {
                    if s.stage_enabled(stage) {
                        report
                            .links
                            .insert(format!("B{id} · следующий шаг #{}", stage.id(s)));
                    }
                }
                sources.insert(id);
            }
            Mate(id, _) => {
                sources.insert(id);
            }
        }
        // A split result reads an intermediate shape, not the finished body.
        // Keep separate inputs for each producer. A later cut can change the
        // final body without affecting an earlier branch, even several links
        // away from the sketch. Resolve these edges by stable step ID.
        let mut edges = Vec::new();
        let mut producers = BTreeMap::new();
        let targets = full.split_origins().into_values().collect::<BTreeSet<_>>();
        for (i, p) in full.parts.iter().enumerate() {
            let s = &p.spec;
            let id = s.model_id;
            let origin = s.base.as_ref().and_then(|op| op.split_origin());
            let mut end = std::borrow::Cow::Borrowed(s);
            if let Some([owner, stage]) = origin {
                end.to_mut().base = None;
                if key == Base(owner) || key == Operation([owner, stage]) {
                    report.outputs.insert(format!("B{id} · {}", full.name(i)));
                    sources.insert(id);
                }
            }
            let order = s.order();
            for (slot, q) in order.iter().enumerate() {
                let step = q.id(s);
                if !targets.contains(&[id, step]) {
                    continue;
                }
                let mut prefix = end.clone().into_owned();
                let features = order[..=slot]
                    .iter()
                    .filter(|q| matches!(q, Stage::Feature(_)))
                    .count();
                prefix.features.truncate(features);
                prefix.details.truncate(slot + 1 - features);
                producers.insert([id, step], (origin, prefix));
            }
            edges.push((i, origin, end));
        }
        let mut changed = BTreeSet::<Step>::new();
        loop {
            let count = sources.len() + downstream.len() + changed.len();
            let datum = if let Datum(i) = key { Some(i) } else { None };
            let names = full.views.related_datums(&sources, datum);
            for &name in &names {
                if datum.and_then(|i| full.views.datum_names().nth(i)) != Some(name) {
                    report.links.insert(format!("Построение · {name}"));
                }
            }
            for (&id, name) in &full.views.supports {
                if names.contains(name.as_str()) && downstream.insert(id) {
                    report
                        .links
                        .insert(format!("S{id} · на плоскости «{name}»"));
                }
            }
            for s in &full.sketches {
                if downstream.contains(&s.model_id) {
                    continue;
                }
                if downstream.iter().any(|&id| s.uses_sketch(id)) || full.reads_body(s, &sources)? {
                    downstream.insert(s.model_id);
                    report
                        .links
                        .insert(format!("S{} · связанный эскиз", s.model_id));
                }
            }
            for (&[id, step], (origin, prefix)) in &producers {
                if changed.contains(&[id, step]) {
                    continue;
                }
                let own = match key {
                    Base(b) | Mate(b, _) => b == id,
                    Operation([b, op]) => b == id && (step == op || prefix.follows(step, Some(op))),
                    _ => false,
                };
                if own
                    || origin.is_some_and(|p| changed.contains(&p))
                    || downstream.iter().any(|&k| prefix.uses_sketch(k))
                    || full.reads_body(prefix, &sources)?
                {
                    changed.insert([id, step]);
                }
            }
            for (i, origin, s) in &edges {
                let id = s.model_id;
                if sources.contains(&id) {
                    continue;
                }
                if origin.is_some_and(|p| changed.contains(&p))
                    || downstream.iter().any(|&k| s.uses_sketch(k))
                    || full.reads_body(s, &sources)?
                {
                    sources.insert(id);
                    report.links.insert(format!("B{id} · {}", full.name(*i)));
                }
            }
            if count == sources.len() + downstream.len() + changed.len() {
                break;
            }
        }
        if let Base(id) = key
            && let Some(part) = full.parts.iter().find(|p| p.spec.model_id == id)
        {
            for q in part.spec.order() {
                if part.spec.stage_enabled(q) {
                    let title = match q {
                        Stage::Feature(i) => part.spec.features[i].name().to_owned(),
                        Stage::Detail(i) => part.spec.details[i].title(),
                    };
                    report
                        .missing_base
                        .insert(format!("B{id} · #{} · {title}", q.id(&part.spec)));
                }
            }
        }
        report.problem = full.probe_removal(key).err().map(|e| e.to_string());
        Ok(report)
    }

    fn reads_body(&self, s: &Profile, ids: &BTreeSet<u64>) -> Result<bool> {
        if ids.is_empty() {
            return Ok(false);
        }
        let available = self
            .parts
            .iter()
            .map(|p| p.spec.model_id == s.model_id || !ids.contains(&p.spec.model_id))
            .collect::<Vec<_>>();
        Ok(ids.iter().any(|&id| id != s.model_id && s.uses_limit(id))
            || s.component
                .mates
                .iter()
                .any(|m| available.get(m.target) == Some(&false))
            || !s.ready(&available)?)
    }

    fn probe_removal(mut self, key: BuildEvent) -> Result<()> {
        let row = |id: u64| {
            self.parts
                .iter()
                .position(|p| p.spec.model_id == id)
                .ok_or("Тело не найдено")
        };
        match key {
            Base(id) => {
                let i = row(id)?;
                if self.drawing.references_output(id) {
                    return Err("Позиция чертежа ссылается на тело".into());
                }
                self.unlink(i)?;
                self.parts.remove(i);
                self.selected = None;
                self.hidden.retain(|&j| j != i);
                for k in &mut self.hidden {
                    if *k > i {
                        *k -= 1;
                    }
                }
            }
            Sketch(id) => {
                if self.used_by_body(id) {
                    return Err("Эскиз используется. Сначала отключите связь".into());
                }
                self.sketches.retain(|s| s.model_id != id);
                self.views.supports.remove(&id);
            }
            Datum(i) => self.views.remove_support(i)?,
            Operation([id, k]) => {
                let i = row(id)?;
                let mut s = self.parts[i].spec.clone();
                let q = s
                    .order()
                    .into_iter()
                    .find(|q| q.id(&s) == k)
                    .ok_or("Нет операции")?;
                match q {
                    Stage::Feature(slot) => s.remove_feature_at(slot)?,
                    Stage::Detail(j) => {
                        s.before_remove(k);
                        s.details.remove(j);
                    }
                }
                self.parts[i] = Rc::new(s.make()?);
            }
            Mate(id, k) => {
                let i = row(id)?;
                let mut s = self.parts[i].spec.clone();
                if k >= s.component.mates.len() {
                    return Err("Нет сопряжения".into());
                }
                s.component.mates.remove(k);
                self.parts[i] = Rc::new(s.make()?);
            }
        }
        self.solve()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probe_finds_dependencies_past_marker_without_changing_geometry() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-cascade-before.sldrcad"))?;
        for at in [0, 1, 3, 5] {
            let d = d.build_at(at)?;
            let bytes = d.bytes()?;
            let first = d.impact(Operation([1, 1]))?;
            assert_eq!(first.outputs.len(), 2);
            assert!(first.links.iter().any(|label| label.contains("#2")));
            assert!(first.problem.is_some());
            let second = d.impact(Operation([1, 2]))?;
            assert_eq!(second.outputs.len(), 1);
            assert!(second.links.is_empty(), "{:?}", second.links);
            assert_eq!(d.impact(Base(1))?.missing_base.len(), 2);
            for (id, number) in [(2, 1), (5, 2)] {
                let sketch = d.impact(Sketch(id))?;
                assert!(sketch.problem.is_some());
                assert_eq!(sketch.direct.len(), 1);
                assert!(
                    sketch
                        .direct
                        .iter()
                        .next()
                        .unwrap()
                        .contains(&format!("#{number} ·"))
                );
            }
            assert_eq!(bytes, d.bytes()?);
        }
        Ok(())
    }
    #[test]
    fn sketch_links_stop_at_the_generating_split_even_after_reordering() -> Result<()> {
        for name in [
            "view3d-cascade-before.sldrcad",
            "view3d-cascade-after.sldrcad",
        ] {
            let mut original = File::load(&home::sample_path(name))?;
            for reorder in [false, true] {
                if reorder {
                    original.reorder_parts(&[3, 2, 1, 0])?;
                }
                let origins = original.split_origins();
                for at in [0, 2, 3, 5] {
                    let d = original.build_at(at)?;
                    let first = d.impact(Sketch(2))?;
                    let second = d.impact(Sketch(5))?;
                    let ids = |r: &Impact| {
                        r.links
                            .iter()
                            .filter_map(|s| {
                                s.strip_prefix('B')?
                                    .split_whitespace()
                                    .next()?
                                    .parse::<u64>()
                                    .ok()
                            })
                            .collect::<BTreeSet<_>>()
                    };
                    assert_eq!(
                        ids(&first),
                        original
                            .parts
                            .iter()
                            .map(|p| p.spec.model_id)
                            .collect::<BTreeSet<_>>()
                    );
                    let expected = origins
                        .iter()
                        .filter(|(_, key)| **key == [1, 2])
                        .map(|(&id, _)| id)
                        .chain([1])
                        .collect::<BTreeSet<_>>();
                    assert_eq!(ids(&second), expected, "{name} @ {at} reorder {reorder}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn support_probe_counts_linked_sketch_and_extrusion_but_not_free_circles() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-datum-marker.sldrcad"))?;
        let original = d.bytes()?;
        let plane = d.impact(Datum(0))?;
        assert!(plane.links.iter().any(|l| l.starts_with("S1 ")));
        assert!(plane.links.iter().any(|l| l.starts_with("B3 ")));
        assert!(!plane.links.iter().any(|l| l.starts_with("S2 ")));
        assert!(plane.problem.is_some());
        assert!(d.impact(Sketch(2))?.problem.is_none());
        assert!(d.impact(Sketch(1))?.problem.is_some());
        assert_eq!(d.bytes()?, original);
        Ok(())
    }
}
