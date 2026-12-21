//! A live sketch cutter. Rebuild the original sketch in its own frame, including
//! projections and constraints. Move the target into that frame for the cut.
use super::*;
use assembly::Pose;
use solidarcad_step::Body;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Chain {
    pub(super) id: u64,
    pub(super) book: atelier::Book,
    pub(super) variables: Vec<atelier::Variable>,
    pub(super) local: Pose,
    pub(super) curves: Vec<String>,
}
impl Chain {
    pub(super) fn book_needs_update(&self, src: &Profile, parent: Pose) -> bool {
        src.book.as_ref() != Some(&self.book)
            || self.variables != src.variables
            || self.local != Pose::from_frame(src.sketch_frame()).relative(parent)
    }
    pub(super) fn new(src: &Profile, parent: Pose) -> Result<Self> {
        let book = src.book.as_ref().ok_or("Нет журнала эскиза")?;
        let (session, id, _) = book.cutting_session(&src.variables)?;
        let state = session.model.state();
        let geometry = state.sketch(id).ok_or("Нет геометрии")?;
        let curves: Vec<_> = geometry
            .sketch
            .curves
            .iter()
            .filter(|c| !c.construction)
            .map(|c| c.id.clone())
            .collect();
        if curves.is_empty() || src.model_id == 0 {
            return Err("Нужен завершённый эскиз с основными линиями".into());
        }
        Ok(Self {
            id: src.model_id,
            book: book.clone(),
            variables: src.variables.clone(),
            local: Pose::from_frame(src.sketch_frame()).relative(parent),
            curves,
        })
    }
}
impl Op {
    pub(in crate::editor) fn chain_source(&self) -> Option<u64> {
        self.chain.as_ref().map(|c| c.id).filter(|&id| id != 0)
    }
    pub(super) fn sync_chain(&mut self, doc: Option<&Document>, pose: Pose) -> Result<()> {
        let Some(chain) = &mut self.chain else {
            return Ok(());
        };
        if self.key != "split_body" || self.args["plane"] != "chain" || self.tool.is_some() {
            return Err("Лишняя секущая цепочка".into());
        }
        if chain.id == 0 {
            return Ok(());
        }
        if let Some(d) = doc {
            let src = d
                .sketches
                .iter()
                .find(|s| s.model_id == chain.id)
                .ok_or("Эскиз разделения удалён")?;
            if chain.book_needs_update(src, pose) {
                *chain = Rc::new(Chain::new(src, pose)?);
            }
        } else {
            Rc::make_mut(chain).id = 0;
        }
        Ok(())
    }
    pub(super) fn set_chain(&mut self, src: &Profile, parent: Pose) -> Result<()> {
        let chain = Chain::new(src, parent)?;
        self.args =
            json!({"plane":"chain","curves": chain.curves, "extend":true, "whole_curves":true});
        self.chain = Some(Rc::new(chain));
        self.tool = None;
        Ok(())
    }
    pub(super) fn chain_menu(&mut self, ui: &mut Ui, e: &Editor, i: usize) -> Result<()> {
        if e.doc.sketches.is_empty() {
            return Ok(());
        }
        let mut chosen = None;
        ui.menu_button("Цепочка эскиза", |ui| {
            ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                for (idx, sk) in e.doc.sketches.iter().enumerate() {
                    if ui
                        .button(format!("Эскиз {} · #{}", idx + 1, sk.model_id))
                        .clicked()
                    {
                        chosen = Some(sk);
                        ui.close_menu();
                    }
                }
            });
        });
        if let Some(sk) = chosen {
            self.set_chain(sk, e.doc.parts[i].spec.component.pose)?;
        }
        Ok(())
    }
    pub(super) fn chain_controls(&mut self, ui: &mut Ui) -> Result<()> {
        let chain = self.chain.as_ref().ok_or("Выберите эскиз")?;
        ui.label(if chain.id == 0 {
            "Снимок эскиза".into()
        } else {
            format!("Секущий эскиз #{}", chain.id)
        });
        let mut selected: Vec<String> = serde_json::from_value(self.args["curves"].clone())?;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Все кривые").clicked() {
                selected.clone_from(&chain.curves);
            }
            if ui.button("Очистить").clicked() {
                selected.clear();
            }
        });
        ScrollArea::vertical()
            .id_salt("chain")
            .max_height(115.)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for c in &chain.curves {
                        if ui.selectable_label(selected.contains(c), c).clicked() {
                            if selected.contains(c) {
                                selected.retain(|v| v != c);
                            } else {
                                selected.push(c.clone());
                            }
                        }
                    }
                });
            });
        self.args["curves"] = json!(selected);
        for (k, name) in [
            ("extend", "Продлить концы по касательной"),
            ("whole_curves", "Единая грань для сплайна и эллипса"),
        ] {
            let mut value = self.args[k].as_bool().unwrap_or(true);
            if ui.checkbox(&mut value, name).changed() {
                self.args[k] = json!(value);
            }
        }
        ui.small("Укажите непрерывную цепочку. Сечение идёт по нормали к эскизу. Каждый отдельный объём станет деталью.");
        Ok(())
    }
    pub(super) fn chain_pieces(&self, body: &Body) -> Result<Vec<Body>> {
        let chain = self.chain.as_ref().ok_or("Выберите эскиз разделения")?;
        let ids: Vec<String> = serde_json::from_value(self.args["curves"].clone())?;
        if ids.is_empty() || ids.len() > 2000 || self.tool.is_some() {
            return Err("Укажите от 1 до 2000 кривых одной цепочки".into());
        }
        let (mut original, id, frame) = chain.book.cutting_session(&chain.variables)?;
        {
            let state = original.model.state();
            let sketch = state.sketch(id).ok_or("Эскиз потерян")?;
            let available = sketch
                .sketch
                .curves
                .iter()
                .filter(|c| !c.construction)
                .map(|c| c.id.as_str())
                .collect::<std::collections::BTreeSet<_>>();
            if ids.iter().any(|c| !available.contains(c.as_str())) {
                return Err("Секущая кривая потеряна или стала вспомогательной".into());
            }
        }
        original.execute("sketch.finish", &json!({}))?;
        let mut design = (*original.doc).clone();
        drop(original);
        let transform = frame.compose(Pose::default().relative(chain.local));
        let (local, _) = Body::from_record(&body.to_record()?.0, true)?;
        transform.apply(&local)?;
        let target = kernel::Body::from_record(local.to_record()?.0)?;
        let item = kernel::NativeRecordBody {
            name: "Target".into(),
            body: &target,
            issues: Vec::new(),
        };
        let sf = solidcraft_engine::io::native_records_import_feature("Target", &[item], "Target")?;
        let f = design.add_feature(sf.kind, Some("Target"))?;
        design
            .feature_mut(f)
            .ok_or("Нет тела для разделения")?
            .body_names = vec!["Target".into()];
        let mut session = Box::new(Session::new(design));
        session.execute(
            "solid.split_body",
            &json!({"body":"Target","sketch":id,"curves":ids,
          "extend":self.args["extend"],"whole_curves":self.args["whole_curves"]}),
        )?;
        if let Some(err) = session.model.results.iter().find_map(|r| r.error.as_ref()) {
            return Err(err.to_string().into());
        }
        let state = session.model.state();
        let mut pieces = Vec::new();
        // Keep the original in slot zero, even when the sketch has a support.
        let mut target_found = false;
        for part in state.bodies.iter().filter(|b| b.name != "Base") {
            if pieces.len() >= 100 {
                return Err("Предел проекта — 100 тел".into());
            }
            let (out, _) = Body::from_record(part.body.try_record()?, true)?;
            Pose::default().relative(transform).apply(&out)?;
            if part.name == "Target" {
                target_found = true;
                pieces.insert(0, out);
            } else {
                pieces.push(out);
            }
        }
        if !target_found {
            return Err("Нет исходной части разделения".into());
        }
        Ok(pieces)
    }
}
