//! A pattern is a group of ordinary output bodies. One active output
//! owns the editable definition. Every output depends on its own seed and
//! stores its cell transform in world coordinates, never a row index.
use super::*;
use crate::editor::assembly::Pose;
pub(in crate::editor) mod path;
use path::Binding;
mod layout;
pub(in crate::editor) use layout::Layout;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Guide {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<Binding>,
    pub title: String,
    pub origin: [f64; 3],
    pub dir: [f64; 3],
    pub line: Vec<[f64; 3]>,
    pub circle: Option<(f64, f64)>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Definition {
    pub kind: String,
    pub seeds: Vec<u64>,
    pub count: [usize; 2],
    // Signed offsets from the original survive quantity, pitch and direction changes.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub excluded: std::collections::BTreeSet<[i32; 2]>,
    pub values: [f64; 4],
    pub axes: [usize; 2],
    pub guides: [Option<Guide>; 2],
    pub both: [bool; 2],
    pub extent: bool,
    pub start: f64,
    pub follow: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<path::Fit>,
    // Derived once on the master, then reused by every seed and cell.
    #[serde(skip)]
    pub path_cache: path::Cache,
}
impl Definition {
    pub fn key(&self) -> Result<&'static str> {
        Ok(match self.kind.as_str() {
            "array" => "array",
            "radial" => "radial",
            "pattern.path" => "pattern.path",
            _ => return Err("Неизвестный тип массива".into()),
        })
    }
    pub fn title(&self) -> &'static str {
        match self.kind.as_str() {
            "array" => "Прямоугольный",
            "radial" => "Круговой",
            _ => "По траектории",
        }
    }
    fn check(&self) -> Result<()> {
        self.key()?;
        if self.axes.iter().any(|&a| a > 2)
            || self.excluded.iter().any(|&[x, y]| {
                (x == 0 && y == 0)
                    || x.unsigned_abs() >= 100
                    || y.unsigned_abs() >= 100
                    || (self.kind != "array" && y != 0)
            })
            || self.seeds.is_empty()
            || self.seeds.len() > 100
            || self.seeds.contains(&0)
            || !(2..=100).contains(&self.count[0])
            || !(1..=100).contains(&self.count[1])
            || (self.kind != "array" && self.count[1] != 1)
            || self.guides.iter().flatten().any(|g| {
                g.line.len() > 100_000
                    || g.title.len() > 4096
                    || g.circle.is_some_and(|(r, a)| r <= 0. || a <= 0.)
            })
        {
            return Err("Некорректные параметры массива".into());
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Link {
    pub owner: u64,
    // If the original carrier was excluded, the operation retains its tree ID
    // and a surviving body owns the definition without changing its own ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<u64>,
    pub cell: [i32; 2],
    pub delta: Pose,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<Definition>,
}
impl Link {
    pub(super) fn master(&self) -> Option<u64> {
        self.definition
            .is_none()
            .then_some(self.carrier.unwrap_or(self.owner))
    }
}
impl Part {
    // The local record lets profile operations rebuild in isolation. Pack
    // once per immutable seed and omit the duplicate records from disk.
    fn local_record(&self) -> Result<Rc<str>> {
        if let Some(record) = self.array_record.get() {
            return Ok(record.clone());
        }
        let data = serde_json::to_vec(&self.local_body.to_record()?.0)?;
        let record: Rc<str> = exchange::pack_solid(data)?.into();
        let _ = self.array_record.set(record.clone());
        Ok(record)
    }
    pub(in crate::editor) fn instance_base(&self, link: Link) -> Result<Op> {
        let mut op = Op::new("pattern_instance", None);
        op.args = json!({});
        op.array = Some(Rc::new(link));
        op.tool = Some(Operand {
            id: self.spec.model_id,
            record: self.local_record()?,
        });
        Ok(op)
    }
}
impl Profile {
    // A linked sketch path uses the older multi-output kernel feature.
    // Present both representations in the same tree, with their own editors.
    pub(in crate::editor) fn pattern_owner(&self) -> Option<u64> {
        let op = self.base.as_ref()?;
        if op.key == "pattern.path" {
            return Some(op.owner().unwrap_or(self.model_id));
        }
        self.array_link().map(|link| link.owner)
    }
    pub(in crate::editor) fn array_link(&self) -> Option<&Link> {
        self.base.as_ref()?.array.as_deref()
    }
    pub(in crate::editor) fn array_seed(&self) -> Option<u64> {
        self.array_link()?;
        Some(self.base.as_ref()?.tool.as_ref()?.id)
    }
    pub(in crate::editor) fn refresh_pattern(&mut self, doc: Option<&Document>) -> Result<()> {
        let Some(op) = self.base.as_mut() else {
            return Ok(());
        };
        if op.key != "pattern_instance" && op.array.is_none() {
            return Ok(());
        }
        let link = op.array.as_mut().ok_or("Нет параметров массива")?;
        let source = op.tool.as_mut().ok_or("Нет исходного тела массива")?;
        let Some(d) = doc else {
            op.array = None;
            op.key = "snapshot".into();
            source.id = 0;
            return Ok(());
        };
        if op.key != "pattern_instance"
            || link.owner == 0
            || link.owner == u64::MAX
            || (link.carrier.unwrap_or(link.owner) == self.model_id) != link.definition.is_some()
        {
            return Err("Повреждена связь экземпляра массива".into());
        }
        let owner = link.owner;
        if let Some(def) = &link.definition {
            def.check()?;
            if let Some(updated) = def.refreshed_guides(d).map_err(|e|binding::pattern(e,owner))? {
                *link = Rc::new(Link {
                    owner,
                    carrier: link.carrier,
                    cell: link.cell,
                    delta: link.delta,
                    definition: Some(updated),
                });
            }
        }
        let definition = if let Some(def) = &link.definition {
            def
        } else {
            d.row_id(link.master().unwrap())
                .and_then(|i| d.parts[i].spec.array_link())
                .filter(|a| a.owner == owner)
                .and_then(|a| a.definition.as_ref())
                .ok_or("Не найдена операция массива")?
        };
        if definition.excluded.contains(&link.cell) {
            return Err("Исключённая позиция содержит тело массива".into());
        }
        if !definition.seeds.contains(&source.id) {
            return Err("Потеряно исходное тело массива".into());
        }
        if definition.has_binding() {
            let pose = if definition.kind == "pattern.path" {
                definition.pose_at(link.cell)?
            } else {
                definition.layout().pose(link.cell)?
            };
            if pose != link.delta {
                Rc::make_mut(link).delta = pose;
            }
        }
        let seed = &d.parts[d
            .row_id(source.id)
            .ok_or("Исходное тело массива недоступно")?];
        source.record = seed.local_record()?;
        self.component.pose = link.delta.compose(seed.spec.component.pose);
        Ok(())
    }
}
impl Document {
    pub(in crate::editor) fn sync_empty_patterns(&mut self) -> Result<()> {
        if self.views.empty_patterns.is_empty() {
            return Ok(());
        }
        let mut empty = self.views.empty_patterns.clone();
        for (&owner, def) in &mut empty {
            def.check()?;
            if owner == 0
                || owner == u64::MAX
                || self.row_id(owner).is_some()
                || !self.pattern_rows(owner).is_empty()
                || def.layout().cells().any(|c| !def.excluded.contains(&c))
            {
                return Err("Повреждены исключения массива".into());
            }
            if self.deferred.is_empty()
                && self.deferred_sketches.is_empty()
                && self.views.active_datums() == self.views.datum_names().count()
            {
                if def.seeds.iter().any(|&id| self.row_id(id).is_none()) {
                    return Err(
                        "Исходное тело используется в массиве с исключёнными копиями".into(),
                    );
                }
                for b in def
                    .guides
                    .iter()
                    .flatten()
                    .filter_map(|g| g.binding.as_ref())
                {
                    if b.axis_id()
                        .is_some_and(|id| self.views.pattern_axis(id).is_none())
                    {
                        return Err("Ось используется в массиве с исключёнными копиями".into());
                    }
                }
                if let Some(updated) = def.refreshed_guides(self).map_err(|e|binding::capture(binding::pattern(e,owner),self))? {
                    *def = updated;
                }
            }
        }
        self.views.empty_patterns = empty;
        Ok(())
    }
    pub(in crate::editor) fn pattern_definition(&self, owner: u64) -> Option<&Definition> {
        self.parts
            .iter()
            .filter_map(|p| p.spec.array_link())
            .find_map(|link| link.definition.as_ref().filter(|_| link.owner == owner))
            .or_else(|| self.views.empty_patterns.get(&owner))
    }
    pub(in crate::editor) fn pattern_rows(&self, owner: u64) -> Vec<usize> {
        self.parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (p.spec.pattern_owner() == Some(owner)).then_some(i))
            .collect()
    }
    pub(in crate::editor) fn make_instance_or_part(&self, mut spec: Profile) -> Result<Part> {
        if let Some(id) = spec.array_seed()
            && spec.details.is_empty()
            && spec.features.is_empty()
            && spec.pull.is_none()
            && let Some(i) = self.row_id(id)
        {
            spec.prepare_stages()?;
            return self.parts[i].with_local_geometry(spec);
        }
        spec.make()
    }
}

// A changed selection can put an instance before its seed in file order.
// Resolve only these local geometry dependencies first. The ordinary solver
// will then evaluate other links and mates against the original row order.
pub(in crate::editor) fn restore_parts(profiles: Vec<Profile>) -> Result<Vec<Rc<Part>>> {
    let count = profiles.len();
    let mut pending: Vec<_> = profiles.into_iter().enumerate().collect();
    let mut ready = std::collections::BTreeMap::new();
    let mut rows = Vec::with_capacity(count);
    while !pending.is_empty() {
        let before = pending.len();
        let mut deferred = Vec::new();
        for (row, mut spec) in pending {
            if let Some(id) = spec.array_seed() {
                let Some(seed): Option<&Rc<Part>> = ready.get(&id) else {
                    deferred.push((row, spec));
                    continue;
                };
                spec.base.as_mut().unwrap().tool.as_mut().unwrap().record = seed.local_record()?;
            }
            let part = Rc::new(spec.make()?);
            ready.insert(part.spec.model_id, part.clone());
            rows.push((row, part));
        }
        if deferred.len() == before {
            return Err(
                "Не найдено исходное тело массива или обнаружена циклическая ссылка".into(),
            );
        }
        pending = deferred;
    }
    rows.sort_unstable_by_key(|(i, _)| *i);
    Ok(rows.into_iter().map(|(_, p)| p).collect())
}

#[cfg(test)]
#[test]
fn pattern_seed_edit_and_undo_across_saved_examples() -> Result<()> {
    for name in ["array-rect", "array-circular", "array-path", "array-arc"] {
        let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
        e.draft = None;
        e.doc = File::load(&home::sample_path(&format!("{name}.sldrcad")))?;
        let (owner, source) = e
            .doc
            .parts
            .iter()
            .find_map(|p| Some((p.spec.array_link()?.owner, p.spec.array_seed()?)))
            .unwrap();
        if matches!(name, "array-rect" | "array-circular") {
            let i = e.doc.row_id(owner).unwrap();
            let mut old: serde_json::Value = serde_json::from_slice(&e.doc.bytes()?)?;
            old["format"] = json!("solidarcad.sketch/47");
            old["profiles"][i]["base"]["array"]["definition"]["guides"][0]
                .as_object_mut()
                .unwrap()
                .remove("binding");
            e.doc = File::restore(serde_json::from_value(old)?)?;
            assert_eq!(e.doc.file_format(), "solidarcad.sketch/50");
        }
        let row = e.doc.row_id(source).unwrap();
        let mut op = e.doc.parts[row].spec.base.clone().unwrap();
        let initial = e.doc.parts[row].volume;
        op.args["height"] = json!(37.);
        Panel::new(op, Target::Edit(row, None), Some(row)).apply(&mut e)?;
        let changed = e.doc.parts[row].volume;
        assert!((changed - initial).abs() > 1.);
        for i in e.doc.pattern_rows(owner) {
            assert!((e.doc.parts[i].volume - changed).abs() < 1e-5);
        }
        let bytes = e.doc.bytes()?;
        let reopened = File::restore(serde_json::from_slice(&bytes)?)?;
        for i in reopened.pattern_rows(owner) {
            assert!((reopened.parts[i].volume - changed).abs() < 1e-5);
        }
        e.travel(false);
        for i in e.doc.pattern_rows(owner) {
            assert!((e.doc.parts[i].volume - initial).abs() < 1e-5);
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn pattern_axis_moves_on_feature_edit_and_undo() -> Result<()> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.draft = None;
    e.doc = File::load(&home::sample_path("array-circular.sldrcad"))?;
    let old = e.doc.parts[3].spec.component.pose;
    let mut op = e.doc.parts[0].spec.base.clone().unwrap();
    op.args["corner"] = json!([10, 0, 0]);
    Panel::new(op, Target::Edit(0, None), Some(0)).apply(&mut e)?;
    for p in &e.doc.parts[2..] {
        let pos = p.spec.component.pose.t;
        assert!(((pos[0] - 10.).hypot(pos[1]) - 44.).abs() < 1e-6, "{pos:?}");
    }
    let new = e.doc.parts[3].spec.component.pose;
    assert!(old != new);
    e.travel(false);
    assert!(old == e.doc.parts[3].spec.component.pose);
    e.travel(true);
    assert!(new == e.doc.parts[3].spec.component.pose);
    Ok(())
}

#[cfg(test)]
#[test]
fn pattern_circular_guide_fixed_pitch_resize_and_undo() -> Result<()> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.draft = None;
    let saved = File::load(&home::sample_path("array-arc.sldrcad"))?;
    // Even when the bundled example is a current project, reproduce the
    // old file format without a source reference and upgrade it on load.
    let mut old: serde_json::Value = serde_json::from_slice(&saved.bytes()?)?;
    old["format"] = json!("solidarcad.sketch/47");
    old["profiles"][2]["base"]["array"]["definition"]
        .as_object_mut()
        .unwrap()
        .remove("fit");
    old["profiles"][2]["base"]["array"]["definition"]["guides"][0]
        .as_object_mut()
        .unwrap()
        .remove("binding");
    e.doc = File::restore(serde_json::from_value(old)?)?;
    assert_eq!(e.doc.file_format(), "solidarcad.sketch/49");
    let mut op = e.doc.parts[0].spec.base.clone().unwrap();
    let x = |e: &Editor| e.doc.parts[2].spec.component.pose.t[0];
    assert!((x(&e) + 7.5).abs() < 1e-5);
    op.args["radius"] = json!(20.);
    Panel::new(op, Target::Edit(0, None), Some(0)).apply(&mut e)?;
    // The same arc length on a rim twice as large gives 60 instead of 120 degrees.
    assert!((x(&e) - 7.5).abs() < 1e-5, "{}", x(&e));
    assert!((e.doc.parts[3].spec.component.pose.t[0] + 7.5).abs() < 1e-5);
    e.travel(false);
    assert!((x(&e) + 7.5).abs() < 1e-5);
    e.travel(true);
    assert!((x(&e) - 7.5).abs() < 1e-5);
    Ok(())
}
