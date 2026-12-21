//! Read the same end handles as the native loft tool from the draft sections.
//! The overlay is transient. Only the leave parameters enter the feature.
use super::*;

#[derive(Clone)]
pub(super) struct Handles {
    revision: u64,
    sections: Vec<Vec<[f32; 3]>>,
    connectors: Vec<Vec<[f32; 3]>>,
    arrows: Vec<([f32; 3], [f32; 3])>,
    report: String,
}
impl Panel {
    fn loft_handles(&self, e: &Editor) -> Result<Handles> {
        let mut op = self.op.clone();
        let pose = match self.target {
            Target::Append(i) | Target::Edit(i, Some(_)) => e.doc.parts[i].spec.component.pose,
            _ => Default::default(),
        };
        op.sync_sections(Some(&e.doc), pose)?;
        let world = match self.target {
            Target::Edit(i, _) | Target::Append(i) => e.doc.parts[i].spec.component.pose,
            _ => Default::default(),
        };
        let mut design = solidcraft_engine::doc::Document::new("Сечения");
        atelier::parameters::install(&e.doc.variables, &mut design)?;
        let mut s = Box::new(Session::new(design));
        let mut params = op.build_sections(&mut s)?;
        params["operation"] = json!("new");
        let answer = s.execute("solid.loft.handles", &json!({"params":params}))?;
        let point = |v: &V| -> Result<[f32; 3]> {
            let at: [f64; 3] = serde_json::from_value(v["at"].clone())?;
            Ok(world.point(at).map(|x| x as f32))
        };
        let lines = |name: &str, col: &str| -> Result<Vec<Vec<[f32; 3]>>> {
            answer[name]
                .as_array()
                .ok_or("Нет данных сечения")?
                .iter()
                .map(|section| {
                    let mut pts = section[col]
                        .as_array()
                        .ok_or("Нет точек сечения")?
                        .iter()
                        .map(point)
                        .collect::<Result<Vec<_>>>()?;
                    if section["closed"] == true && pts.len() > 1 {
                        pts.push(pts[0]);
                    }
                    Ok(pts)
                })
                .collect()
        };
        let sections = lines("sections", "outline")?;
        let connectors = lines("connectors", "points")?;
        let mut report = format!(
            "Сечений {} · соединителей {}",
            sections.len(),
            connectors.len()
        );
        let mut arrows = vec![];
        for (i, end) in answer["ends"]
            .as_array()
            .ok_or("Нет концевых условий")?
            .iter()
            .enumerate()
        {
            let angle = end["angle"].as_f64().ok_or("Нет угла")?;
            let strength = end["strength"].as_f64().ok_or("Нет силы")?;
            report.push_str(&format!(
                "\n{} · угол {angle:.2}° · сила {strength:.3}",
                if i == 0 { "Начало" } else { "Конец" }
            ));
            let foot = point(&end["foot"])?;
            if let Ok(v) = serde_json::from_value::<[f64; 3]>(end["leaving"].clone()) {
                let origin = world.point([0.; 3]);
                let tip = world.point(v);
                arrows.push((
                    foot,
                    std::array::from_fn(|j| foot[j] + (tip[j] - origin[j]) as f32),
                ));
            }
        }
        for issue in answer["problems"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_str)
        {
            report.push('\n');
            report.push_str(issue);
        }
        Ok(Handles {
            revision: e.doc.revision,
            sections,
            connectors,
            arrows,
            report,
        })
    }
    pub(super) fn handles_ui(&mut self, ui: &mut Ui, e: &Editor) {
        if self.op.key != "loft" || self.raw.is_some() {
            self.handles = None;
            return;
        }
        if self
            .handles
            .as_ref()
            .is_some_and(|h| h.revision != e.doc.revision)
        {
            self.handles = None;
        }
        let mut leave = self.op.args.get("leave").is_some();
        if ui
            .checkbox(&mut leave, "Задать углы и силу на концах")
            .changed()
        {
            if leave {
                self.op.args["leave"] = json!([{"angle":0,"strength":1},{"angle":0,"strength":1}]);
            } else if let Some(obj) = self.op.args.as_object_mut() {
                obj.remove("leave");
            }
            self.handles = None;
        }
        if let Some(rows) = self.op.args.get_mut("leave").and_then(V::as_array_mut) {
            for (i, row) in rows.iter_mut().take(2).enumerate() {
                if !row.is_object() {
                    continue;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.strong(if i == 0 { "Начало" } else { "Конец" });
                    for (field_name, label) in [("angle", "Угол, °"), ("strength", "Сила")]
                    {
                        ui.label(label);
                        field(ui, &mut row[field_name], 48.);
                    }
                });
            }
        }
        if ui.button("Показать соединители и стрелки").clicked() {
            self.error.clear();
            match self.loft_handles(e) {
                Ok(h) => self.handles = Some(Rc::new(h)),
                Err(err) => {
                    self.handles = None;
                    self.error = err.to_string();
                }
            }
        }
        if let Some(h) = &self.handles {
            ui.label(&h.report);
        }
    }
    pub(in crate::editor) fn paint_loft(
        &self,
        p: &Painter,
        r: Rect,
        proj: &view::Projection,
        revision: u64,
    ) {
        let Some(h) = self.handles.as_ref().filter(|h| h.revision == revision) else {
            return;
        };
        let xy = |q| {
            let [x, y, _] = proj.point(q);
            r.min + vec2(x, y)
        };
        let p = p.with_clip_rect(p.clip_rect().intersect(r));
        for (set, c) in [
            (&h.sections, Color32::from_rgb(0, 142, 155)),
            (&h.connectors, Color32::from_rgb(190, 44, 124)),
        ] {
            for line in set {
                if line.len() > 1 {
                    p.add(Shape::line(
                        line.iter().copied().map(xy).collect(),
                        Stroke::new(1.7, c),
                    ));
                }
                if std::ptr::eq(set, &h.connectors) {
                    for &q in line {
                        p.circle_filled(xy(q), 3.7, c);
                    }
                }
            }
        }
        for &(foot, tip) in &h.arrows {
            let start = xy(foot);
            let dir = xy(tip) - start;
            let c = Color32::from_rgb(240, 90, 20);
            p.circle_filled(start, 4., c);
            if dir.length() > 1e-4 {
                p.arrow(start, dir.normalized() * 38., Stroke::new(2.5, c));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loft_handles_follow_draft_without_mutation() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-loft-result.sldrcad"))?;
        let op = e.doc.parts[0].spec.base.clone().unwrap();
        let mut form = Panel::new(op, Target::Edit(0, None), Some(0));
        let original = e.doc.bytes()?;
        let h = form.loft_handles(&e)?;
        assert_eq!(h.sections.len(), 2);
        assert_eq!(h.arrows.len(), 2, "{}", h.report);
        form.op.args["leave"] = json!([{"angle":5,"strength":1.1},{"angle":0,"strength":1}]);
        let changed = form.loft_handles(&e)?;
        assert!(changed.report.contains("5.00"), "{}", changed.report);
        assert_eq!(original, e.doc.bytes()?);
        form.apply(&mut e)?;
        assert!((e.doc.parts[0].volume - 586.43).abs() > 0.1);
        Ok(())
    }
}
