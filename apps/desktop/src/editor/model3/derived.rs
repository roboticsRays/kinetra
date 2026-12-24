//! Operations with several source bodies and, optionally, several results.
//! A single editable feature lives in the first output. Siblings reference it
//! by persistent ID and keep a snapshot so loading never depends on row order.
use super::*;

pub(super) const FORMS: &[(&str, &str)] = &[
    ("bounding_solid", "Габаритное тело"),
    ("boundary_fill", "Заполнение объёма"),
    ("pattern.path", "Массив по пути"),
    ("finger_joint", "Ящичное соединение"),
    ("tab_slot", "Шип и паз"),
];
pub(super) fn creates(k: &str) -> bool {
    FORMS.iter().any(|e| e.0 == k)
}
fn joint(k: &str) -> bool {
    matches!(k, "tab_slot" | "finger_joint")
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Sources {
    pub(super) inputs: Vec<Operand>,
    #[serde(default)]
    pub(super) owner: u64,
    #[serde(default)]
    pub(super) piece: usize,
    #[serde(default)]
    pub(super) total: usize,
}

impl Document {
    // A joint replaces each plate with its corresponding result. Visibility
    // remains an independent editor preference. Never count stock twice, or
    // remove a path seed, a reference box or a hidden independent component.
    pub(in crate::editor) fn replaced_stock(&self) -> std::collections::BTreeSet<u64> {
        self.parts
            .iter()
            .filter_map(|p| {
                let op = p.spec.base.as_ref()?;
                if !joint(&op.key) {
                    return None;
                }
                let src = op.derived.as_ref()?;
                let id = src.inputs.get(src.piece)?.id;
                (id != 0).then_some(id)
            })
            .chain(self.joined_stock())
            .collect()
    }
    pub(in crate::editor) fn finished_parts(&self) -> impl Iterator<Item = (usize, &Rc<Part>)> {
        let replaced = self.replaced_stock();
        self.parts
            .iter()
            .enumerate()
            .filter(move |(_, p)| !replaced.contains(&p.spec.model_id))
    }
}
impl Op {
    pub(in crate::editor) fn requires_v25(&self) -> bool {
        self.derived.is_some() || creates(&self.key)
    }
    pub(super) fn owner(&self) -> Option<u64> {
        self.derived.as_ref().map(|s| s.owner).filter(|id| *id != 0)
    }
    pub(super) fn input_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.derived
            .iter()
            .flat_map(|s| s.inputs.iter().map(|i| i.id).chain([s.owner]))
    }
    pub(super) fn sync_inputs(&mut self, doc: Option<&Document>) -> Result<()> {
        if let Some(owner) = self.owner()
            && let Some(d) = doc
        {
            let master = d
                .parts
                .iter()
                .find(|p| p.spec.model_id == owner)
                .and_then(|p| p.spec.base.as_ref())
                .ok_or("Удалён первый результат операции")?;
            if self.key != master.key || master.owner().is_some() || master.derived.is_none() {
                return Err(
                    "Исходная операция заменена. Сначала отсоедините зависимые тела".into(),
                );
            }
            let piece = self.derived.as_ref().unwrap().piece;
            *self = master.clone();
            let s = self.derived.as_mut().unwrap();
            s.piece = piece;
            s.owner = owner;
            return Ok(());
        }
        let Some(s) = &mut self.derived else {
            return Ok(());
        };
        if doc.is_none() {
            s.owner = 0;
        }
        for input in &mut s.inputs {
            if input.id == 0 {
                continue;
            }
            if let Some(d) = doc {
                let p = d
                    .parts
                    .iter()
                    .find(|p| p.spec.model_id == input.id)
                    .ok_or("Потеряно тело построения")?;
                *input = Operand::new(p, Default::default())?;
            } else {
                input.id = 0;
            }
        }
        Ok(())
    }

    pub(super) fn result_count(&self) -> Result<usize> {
        Ok(match self.key.as_str() {
            "tab_slot" | "finger_joint" => 2,
            "pattern.path" => {
                let count = self.args["count"]
                    .as_u64()
                    .filter(|x| (2..=32).contains(x))
                    .ok_or("Число экземпляров с образцом от 2 до 32")?;
                (count - 1) as usize
            }
            "boundary_fill" | "bounding_solid" => 1,
            _ => return Err("Недопустимый вид построения по телам".into()),
        })
    }

    pub(super) fn add_outputs(mut self, mut d: Document) -> Result<Document> {
        let count = self.result_count()?;
        let first = d.parts.len();
        if first + d.deferred.len() + count > 100 {
            return Err("Предел проекта — 100 тел".into());
        }
        let owner = d.next_id();
        for piece in 0..count {
            let id = d.next_id();
            let s = self.derived.as_mut().ok_or("Нет входных тел")?;
            s.total = count;
            s.piece = piece;
            s.owner = if piece == 0 { 0 } else { owner };
            let mut p = Profile {
                model_id: id,
                base: Some(self.clone()),
                ..Default::default()
            };
            p.seed(&d.variables);
            p.component.name = format!("{} · B{}", self.title(), id);
            d.parts.push(Rc::new(p.make()?));
        }
        if joint(&self.key) {
            for (i, p) in d.parts[..first].iter().enumerate() {
                if self.input_ids().any(|k| k == p.spec.model_id) && !d.hidden.contains(&i) {
                    d.hidden.push(i);
                }
            }
        }
        d.selected = Some(first);
        d.solve()?;
        Ok(d)
    }

    pub(super) fn build_derived(&self, p: &Profile) -> Result<(solidarcad_step::Body, f64)> {
        let src = self.derived.as_ref().ok_or("Нет исходных тел")?;
        let k = self.key.as_str();
        let count = self.result_count()?;
        if src.total != count
            || src.piece >= count
            || self.tool.is_some()
            || self.chain.is_some()
            || self.anchor.is_some()
        {
            return Err("Количество или номер связанных частей не соответствует операции".into());
        }
        let n = src.inputs.len();
        let valid = match k {
            "pattern.path" => n == 1,
            "finger_joint" | "tab_slot" => n == 2,
            _ => (1..=64).contains(&n),
        };
        if !valid {
            return Err("Проверьте число исходных тел".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut design = solidcraft_engine::doc::Document::new("Построение");
        atelier::parameters::install(&p.variables, &mut design)?;
        let mut names = vec![];
        let mut before = vec![];
        for (i, input) in src.inputs.iter().enumerate() {
            if input.record.len() > 8_000_000 || (input.id != 0 && !ids.insert(input.id)) {
                return Err("Повторное или слишком большое исходное тело".into());
            }
            let name = format!("Input{}", i + 1);
            let b = kernel::Body::from_record(serde_json::from_str(&input.record)?)?;
            if joint(k) {
                before.push(kernel::measure(&b)?.volume);
            }
            let item = kernel::NativeRecordBody {
                name: name.clone(),
                body: &b,
                issues: Vec::new(),
            };
            let sf = solidcraft_engine::io::native_records_import_feature(&name, &[item], &name)?;
            let id = design.add_feature(sf.kind, Some(&name))?;
            design
                .feature_mut(id)
                .ok_or("Нет входного тела")?
                .body_names = vec![name.clone()];
            names.push(name);
        }
        let mut s = Box::new(Session::new(design));
        let mut args = self.build_sections(&mut s)?;
        match k {
            "tab_slot" => {
                args["tab_plates"] = json!([names[0]]);
                args["slot_plates"] = json!([names[1]]);
            }
            "boundary_fill" => {
                let pts: Vec<[f64; 3]> = serde_json::from_value(args["cells"].clone())
                    .map_err(|_| "Укажите точки внутри ячеек")?;
                if pts.is_empty() || pts.len() > 1000 {
                    return Err("Нужно от 1 до 1000 точек".into());
                }
                args["tools"] = json!(names);
                args["operation"] = json!("new");
                args["remove_tools"] = json!(false);
            }
            _ => args["bodies"] = json!(names),
        }
        if k == "pattern.path" {
            if [
                "components",
                "features",
                "path_edges",
                "path_body",
                "skip",
                "suppress",
                "body_name_template",
                "body_name_start",
            ]
            .iter()
            .any(|key| args.get(*key).is_some())
            {
                return Err("Выберите одно тело и путь на эскизе".into());
            }
            args["join"] = json!(false);
        }
        let message = |text: String| {
            if k == "boundary_fill" && text.contains("is outside every tool") {
                let at = text
                    .split_once('[')
                    .and_then(|(_, rest)| rest.split_once(']'))
                    .map_or(String::new(), |(p, _)| format!(" ({p})"));
                format!("Точка{at} вне всех выбранных тел. Укажите точку внутри замкнутой ячейки.")
            } else {
                text
            }
        };
        s.execute(&format!("solid.{k}"), &args)
            .map_err(|err| message(err.to_string()))?;
        if let Some(error) = s.model.results.iter().find_map(|r| r.error.as_ref()) {
            return Err(message(error.to_string()).into());
        }
        let state = s.model.state();
        let result = if joint(k) {
            for (i, name) in names.iter().enumerate() {
                let b = state.body(name).ok_or("Потеряна пластина")?;
                let after = kernel::measure(&b.body)?.volume;
                if (after - before[i]).abs() < 1e-8 {
                    return Err("Проверьте контакт пластин и размеры соединения".into());
                }
            }
            state
                .body(&names[src.piece])
                .ok_or("Нет результата соединения")?
        } else {
            let out = state
                .bodies
                .iter()
                .filter(|b| !names.iter().any(|x| x == b.name.as_str()))
                .collect::<Vec<_>>();
            if out.len() != count {
                return Err("Ядро вернуло другое количество тел".into());
            }
            out[src.piece]
        };
        let (body, _) = solidarcad_step::Body::from_record(result.body.try_record()?, true)?;
        let volume = body.volume(1e-9)?;
        if !volume.is_finite() || volume <= 0. {
            return Err("Недопустимый объём результата".into());
        }
        Ok((body, volume))
    }
}

impl Panel {
    pub(super) fn inputs_ui(&mut self, e: &Editor, ui: &mut Ui) {
        let Some(s) = &mut self.op.derived else {
            return;
        };
        if self.raw.is_some() {
            return;
        }
        let key = self.op.key.as_str();
        ui.label(match key{
            "bounding_solid"=>"Отметьте тела. Положительный припуск расширяет габарит со всех сторон.",
            "boundary_fill"=>"Отметьте ограничивающие тела. Введите точку внутри каждой нужной ячейки в координатах сборки.",
            "tab_slot"=>"Сначала пластина с шипами, затем пластина с пазами. В комплект войдут обработанные детали. Заготовки останутся в истории.",
            "finger_joint"=>"Две пересекающиеся пластины. В комплект войдут обработанные детали. Заготовки останутся в истории.",
            _=>"Один образец и эскиз пути. Количество включает образец."
        });
        if s.inputs.iter().any(|v| v.id == 0) && ui.small_button("Сбросить снимки").clicked()
        {
            s.inputs.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for (i, p) in e.doc.parts.iter().enumerate() {
                if matches!(self.target,Target::Edit(j,_) if i==j ||
                    p.spec.base.as_ref().and_then(Op::owner) == Some(e.doc.parts[j].spec.model_id))
                {
                    continue;
                }
                let pos = s.inputs.iter().position(|v| v.id == p.spec.model_id);
                let name = e.doc.name(i);
                let label = pos.map_or_else(|| name.to_string(), |j| format!("{} · {name}", j + 1));
                if ui.selectable_label(pos.is_some(), label).clicked() {
                    if let Some(j) = pos {
                        s.inputs.remove(j);
                    } else if joint(key) && s.inputs.len() >= 2 {
                        self.error = "Сначала снимите выбор одной пластины".into();
                    } else {
                        match Operand::new(p, Default::default()) {
                            Ok(t) => {
                                if key == "pattern.path" {
                                    s.inputs.clear();
                                }
                                s.inputs.push(t);
                                self.error.clear();
                            }
                            Err(why) => self.error = why.to_string(),
                        }
                    }
                }
            }
        });
        if key == "boundary_fill"
            && let Some(pts) = self.op.args["cells"].as_array_mut()
        {
            ui.horizontal(|ui| {
                if ui.small_button("Добавить точку").clicked() {
                    pts.push(json!([0, 0, 0]));
                }
                if pts.len() > 1 && ui.small_button("Убрать последнюю").clicked() {
                    pts.pop();
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blocks(rows: &[[f64; 6]]) -> Result<Document> {
        let mut d = Document::default();
        for [x, y, z, l, w, h] in rows {
            let mut op = Op::new("box", None);
            op.args = json!({"corner":[x,y,z],"length":l,"width":w,"height":h});
            d = Panel::new(op, Target::New, None).compute(d)?;
        }
        Ok(d)
    }
    fn with_inputs(d: &Document, k: &str) -> Result<Op> {
        let mut op = Op::new(k, None);
        for p in &d.parts {
            op.derived
                .as_mut()
                .unwrap()
                .inputs
                .push(Operand::new(p, Default::default())?);
        }
        Ok(op)
    }
    fn reopen(d: &Document) -> Result<Document> {
        assert_eq!(d.file_format(), "solidarcad.sketch/25");
        File::restore(serde_json::from_slice(&d.bytes()?)?)
    }
    fn volume(d: &Document, i: usize, expected: f64) {
        assert!(
            (d.parts[i].volume - expected).abs() < 0.0001,
            "{} vs {expected}",
            d.parts[i].volume
        );
    }
    #[test]
    fn envelope_tracks_inputs_after_reorder_and_reopen() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-motion.sldrcad"))?;
        let mut op = with_inputs(&d, "bounding_solid")?;
        op.args["margin"] = json!(1);
        let mut d = Panel::new(op, Target::New, None).compute(d)?;
        volume(&d, 2, 62. * 22. * 12.);
        assert_eq!(d.finished_parts().count(), 3);
        d.parts.swap(0, 1);
        let mut p = d.parts[0].spec.clone();
        p.component.pose.t[0] = 5.;
        d.parts[0] = Rc::new(p.make()?);
        d.solve()?;
        volume(&d, 2, 67. * 22. * 12.);
        let mut d = reopen(&d)?;
        volume(&d, 2, 67. * 22. * 12.);
        d.parts.remove(0);
        assert!(d.solve().is_err());
        Ok(())
    }
    #[test]
    fn boundary_volume_and_missing_cell() -> Result<()> {
        let d = blocks(&[[0., 0., 0., 20., 20., 20.], [10., 0., 0., 20., 20., 20.]])?;
        let mut op = with_inputs(&d, "boundary_fill")?;
        op.args["cells"] = json!([[15, 10, 10]]);
        let out = Panel::new(op.clone(), Target::New, None).compute(d.clone())?;
        volume(&reopen(&out)?, 2, 4000.);
        op.args["cells"] = json!([[80, 80, 80]]);
        let error = Panel::new(op, Target::New, None)
            .compute(d)
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.contains("вне всех выбранных тел") && error.contains("80"),
            "{error}"
        );
        Ok(())
    }
    #[test]
    fn finger_slots_keep_clearance_and_reimport_as_editable_solids() -> Result<()> {
        for clearance in [0., 0.1, 0.3] {
            for inverted in [false,true] {
                let d=blocks(&[
                    [0.,0.,0.,100.,3.,50.],
                    [48.5,-48.5,0.,3.,100.,50.],
                ])?;
                let mut op=with_inputs(&d,"finger_joint")?;
                op.args["clearance"]=json!(clearance);
                op.args["inverted"]=json!(inverted);
                let out=Panel::new(op,Target::New,None).compute(d)?;
                for (i,p) in out.finished_parts() {
                    let step=p.step()?;
                    let check=kernel::step_import(step)?;
                    assert_eq!(check.bodies.len(),1);
                    assert!(check.warnings.is_empty(),"clearance={clearance}, inverted={inverted}, part={i}: {:?}",check.warnings);
                    let volume=check.bodies[0].body.volume_at(1e-8).unwrap().abs();
                    assert!((volume-p.volume).abs()<1e-5);
                    let cut=if (i==2) ^ inverted {3.} else {4.};
                    // Slots reaching the end of the plate lose half the
                    // clearance at each outer end. Both patterns have 6 flanks.
                    let removed=3.*(3.+clearance)*(cut*50./7.+3.*clearance);
                    assert!((volume-(15000.-removed)).abs()<1e-5,"actual {volume}, removed {removed}");
                }
            }
        }
        Ok(())
    }
    #[test]
    fn two_finger_parts_share_edit_and_undo() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = blocks(&[
            [0., 0., 0., 100., 3., 50.],
            [48.5, -48.5, 0., 3., 100., 50.],
        ])?;
        let op = with_inputs(&e.doc, "finger_joint")?;
        Panel::new(op, Target::New, None).apply(&mut e)?;
        assert_eq!(e.doc.hidden, vec![0, 1]);
        let visible_ids = |d: &Document| {
            d.finished_parts()
                .map(|(_, b)| b.spec.model_id)
                .collect::<Vec<_>>()
        };
        let finished = visible_ids(&e.doc);
        assert_eq!(finished.len(), 2);
        let mut changed = e.doc.clone();
        changed.hidden = vec![2]; // Show stock, hide a finished part.
        assert_eq!(visible_ids(&changed), finished);
        changed.parts.swap(0, 3);
        assert_eq!(visible_ids(&changed), [finished[1], finished[0]]);
        let old = e.doc.parts[3].volume;
        assert!(old < 15000. && e.doc.parts[2].volume < 15000.);
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 2);
        assert!(e.doc.hidden.is_empty());
        assert_eq!(e.doc.replaced_stock().len(), 0);
        e.travel(true);
        assert_eq!(visible_ids(&e.doc), finished);
        e.doc = reopen(&e.doc)?;
        e.edit_model(3, None, e.doc.parts[3].spec.base.clone().unwrap());
        let mut panel = e.model_tool.take().unwrap();
        panel.op.args["clearance"] = json!(0.3);
        panel.apply(&mut e)?;
        assert!(e.doc.parts[3].volume < old);
        assert_eq!(
            e.doc.parts[3].spec.base.as_ref().unwrap().args["clearance"],
            0.3
        );
        Ok(())
    }
    #[test]
    fn tab_plate_and_slot_have_opposite_volume_changes() -> Result<()> {
        let d = blocks(&[[5., 20., 3., 30., 3., 20.], [0., 0., 0., 40., 40., 3.]])?;
        let op = with_inputs(&d, "tab_slot")?;
        let out = reopen(&Panel::new(op, Target::New, None).compute(d)?)?;
        assert!(out.parts[2].volume > 1800. && out.parts[3].volume < 4800.);
        Ok(())
    }
    #[test]
    fn path_pattern_linked_to_sketch_and_seed() -> Result<()> {
        let mut d = blocks(&[[0., 0., 0., 2., 2., 2.]])?;
        d.sketches.push(Profile {
            model_id: d.next_id(),
            book: Some(serde_json::from_value(
                json!({"ops":[["line",{"points":[[0,0],[0,20]],"connect":false}]]}),
            )?),
            ..Default::default()
        });
        let mut op = with_inputs(&d, "pattern.path")?;
        op.set_section(&d.sketches[0], Default::default(), 0)?;
        let mut out = reopen(&Panel::new(op, Target::New, None).compute(d)?)?;
        assert_eq!(out.parts.len(), 3);
        let owner = out.parts[1].spec.model_id;
        assert_eq!(out.pattern_rows(owner), vec![1, 2]);
        let mut editor = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
        editor.doc = out.clone();
        editor.draft = None;
        editor.edit_pattern(owner)?;
        assert_eq!(editor.model_tool.as_ref().unwrap().op.key, "pattern.path");
        for i in 0..3 {
            volume(&out, i, 8.);
            let low = out.parts[i]
                .mesh
                .positions
                .iter()
                .map(|p| p.y)
                .fold(f64::INFINITY, f64::min);
            assert!((low - 5. * i as f64).abs() < 0.0001, "{low}");
        }
        let mut seed = out.parts[0].spec.base.clone().unwrap();
        seed.args["height"] = json!(3);
        out = Panel::new(seed, Target::Edit(0, None), Some(0)).compute(out)?;
        volume(&out, 2, 12.);
        out.sketches.clear();
        assert!(out.solve().is_err());
        Ok(())
    }
}
