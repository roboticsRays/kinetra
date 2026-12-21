//! Sketch-driven operations compiled into a single SolidCraft feature session.
//! The document still owns the original sketches and evaluates them first.
use super::chain::Chain;
use super::*;
use assembly::Pose;

pub(super) const FORMS: &[(&str, &str)] = &[
    ("pipe", "Труба"),
    ("sweep", "По траектории"),
    ("loft", "По сечениям"),
];
pub(super) const WALLS: &[(&str, &str)] = &[
    ("rib", "Ребро жёсткости"),
    ("web", "Сеть рёбер"),
    ("emboss", "Тиснение"),
    ("cell_grid", "Ячеистая решётка"),
];

fn bounds(key: &str) -> (usize, usize) {
    match key {
        "loft" => (2, 50),
        "sweep" => (2, 2),
        "pattern.path" | "pipe" | "rib" | "web" | "cell_grid" | "emboss" => (1, 1),
        _ => (0, 0),
    }
}
pub(super) fn creates(k: &str) -> bool {
    FORMS.iter().any(|e| e.0 == k)
}
pub(super) fn uses_sketch(k: &str) -> bool {
    bounds(k).1 > 0
}

impl Op {
    pub(in crate::editor) fn section_sources(&self) -> impl Iterator<Item = u64> + '_ {
        self.sections.iter().map(|c| c.id).filter(|&id| id != 0)
    }
    pub(in crate::editor) fn requires_v23(&self) -> bool {
        uses_sketch(&self.key) || !self.sections.is_empty()
    }
    pub(super) fn sync_sections(&mut self, doc: Option<&Document>, pose: Pose) -> Result<()> {
        let (min, max) = bounds(&self.key);
        if !(min..=max).contains(&self.sections.len()) {
            return Err("Проверьте число эскизов операции".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        for section in &mut self.sections {
            if section.id == 0 {
                continue;
            }
            if !ids.insert(section.id) {
                return Err("Указан один и тот же эскиз несколько раз".into());
            }
            if let Some(d) = doc {
                let src = d
                    .sketches
                    .iter()
                    .find(|p| p.model_id == section.id)
                    .ok_or("Удалён эскиз сечения или траектории")?;
                if section.book_needs_update(src, pose) {
                    *section = Rc::new(Chain::new(src, pose)?);
                }
            } else {
                Rc::make_mut(section).id = 0;
            }
        }
        Ok(())
    }
    fn path_index(&self) -> Option<usize> {
        match self.key.as_str() {
            "sweep" => Some(1),
            "pattern.path" | "pipe" | "rib" | "web" => Some(0),
            _ => None,
        }
    }
    fn curves_key(&self) -> &'static str {
        match self.key.as_str() {
            "web" | "rib" => "curves",
            _ => "path",
        }
    }
    pub(super) fn set_section(&mut self, src: &Profile, pose: Pose, i: usize) -> Result<()> {
        if i >= bounds(&self.key).1 || i > self.sections.len() {
            return Err("Неверное место эскиза".into());
        }
        let section = Rc::new(Chain::new(src, pose)?);
        if self.path_index() == Some(i) {
            self.args["curves"] = json!(section.curves);
        }
        if i == self.sections.len() {
            self.sections.push(section)
        } else {
            self.sections[i] = section
        }
        Ok(())
    }
    pub(super) fn build_sections(&self, s: &mut Session) -> Result<V> {
        let (min, max) = bounds(&self.key);
        if !(min..=max).contains(&self.sections.len()) {
            return Err("Сначала выберите эскизы операции".into());
        }
        if max == 0 {
            return Ok(self.args.clone());
        }
        if self.tool.is_some() || self.chain.is_some() {
            return Err("Лишний инструмент".into());
        }
        let mut args = self.args.clone();
        let mut loft = vec![];
        for (i, c) in self.sections.iter().enumerate() {
            let name = format!("Section{}", i + 1);
            let curves = c.book.append_section(s, &name, c.local.frame())?;
            if self.path_index() == Some(i) {
                let ids: Vec<String> = serde_json::from_value(args["curves"].clone())?;
                let mut unique = std::collections::BTreeSet::new();
                if ids.is_empty()
                    || ids.len() > 2000
                    || ids
                        .iter()
                        .any(|id| !curves.contains(id) || !unique.insert(id))
                {
                    return Err("Выберите неповторяющиеся основные кривые в порядке обхода".into());
                }
                // Only pass validated sketch curve IDs as a path. Never accept a file path.
                if self.curves_key() == "path" {
                    args.as_object_mut().unwrap().remove("curves");
                    args["path"] = json!(ids);
                }
                args[if matches!(self.key.as_str(), "pattern.path" | "pipe" | "sweep") {
                    "path_sketch"
                } else {
                    "sketch"
                }] = json!(name);
            } else if self.key == "loft" {
                loft.push(json!({"sketch":name}))
            } else {
                args["sketch"] = json!(name)
            }
        }
        if !loft.is_empty() {
            args["sections"] = json!(loft);
        }
        Ok(args)
    }
}
pub(super) fn option(ui: &mut Ui, op: &str, key: &str, value: &mut V) -> bool {
    let (label, options): (&str, &[(&str, &str)]) = match (op, key) {
        ("pattern.path", "orientation") => (
            "Ориентация",
            &[("identical", "Как у образца"), ("path", "Вдоль пути")],
        ),
        ("sweep", "orientation") => (
            "Ориентация",
            &[
                ("perpendicular", "По нормали к пути"),
                ("parallel", "Параллельно сечению"),
            ],
        ),
        ("rib" | "web", "direction") => (
            "Направление",
            &[("normal", "По нормали"), ("in_plane", "В плоскости")],
        ),
        ("emboss", "mode") => (
            "Режим",
            &[("emboss", "Выпуклое"), ("deboss", "Углублённое")],
        ),
        ("cell_grid", "shape") => (
            "Ячейка",
            &[
                ("hexagon", "Шестиугольник"),
                ("square", "Квадрат"),
                ("triangle", "Треугольник"),
                ("circle", "Круг"),
            ],
        ),
        ("cell_grid", "clip") => (
            "Граница",
            &[
                ("whole", "Целые ячейки"),
                ("snap", "С привязкой"),
                ("free", "Свободная обрезка"),
            ],
        ),
        ("cell_grid", "direction") => (
            "Направление",
            &[
                ("positive", "Прямое"),
                ("negative", "Обратное"),
                ("symmetric", "Симметрично"),
            ],
        ),
        _ => return false,
    };
    let Some((_, current)) = options.iter().find(|o| value.as_str() == Some(o.0)) else {
        return false;
    };
    settings::field(ui, label, |ui| {
        ComboBox::from_id_salt((op, key))
            .width(ui.available_width())
            .truncate()
            .selected_text(*current)
            .show_ui(ui, |ui| {
                for &(id, name) in options {
                    ui.selectable_value(value, json!(id), name);
                }
            });
    });
    true
}
impl Panel {
    pub(super) fn section_ui(&mut self, e: &Editor, ui: &mut Ui) {
        let op = &mut self.op;
        let (_, max) = bounds(&op.key);
        if max == 0 || self.raw.is_some() {
            return;
        }
        let parent = match self.target {
            Target::Append(i) | Target::Edit(i, Some(_)) => e
                .doc
                .parts
                .get(i)
                .map(|p| p.spec.component.pose)
                .unwrap_or_default(),
            _ => Pose::default(),
        };
        if e.doc.sketches.is_empty() {
            ui.small("Создайте и завершите эскиз в этом документе.");
        }
        let count = op.sections.len();
        let mut edit = None;
        let mut remove = None;
        let mut up = None;
        for i in 0..(count + 1).min(max) {
            ui.horizontal_wrapped(|ui| {
                ui.label(if op.path_index() == Some(i) {
                    if op.curves_key() == "path" {
                        "Траектория".to_owned()
                    } else {
                        "Линии".to_owned()
                    }
                } else {
                    format!("Сечение {}", i + 1)
                });
                let id = op.sections.get(i).map(|c| c.id);
                let label = |j: usize| {
                    format!("Эскиз {} · {}", j + 1, e.doc.plane_name(&e.doc.sketches[j]))
                };
                let current = match id {
                    Some(0) => "Снимок эскиза".into(),
                    Some(id) => e
                        .doc
                        .sketches
                        .iter()
                        .position(|p| p.model_id == id)
                        .map(label)
                        .unwrap_or_else(|| "Эскиз потерян".into()),
                    None => "Выбрать эскиз".into(),
                };
                ComboBox::from_id_salt(("section", i))
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for (j, p) in e.doc.sketches.iter().enumerate() {
                            let used = op
                                .sections
                                .iter()
                                .enumerate()
                                .any(|(k, c)| k != i && p.model_id == c.id);
                            if !used
                                && ui
                                    .selectable_label(id == Some(p.model_id), label(j))
                                    .clicked()
                            {
                                edit = Some((i, j))
                            }
                        }
                    });
                if op.key == "loft" && i < count {
                    if i > 0 && ui.small_button("Выше").clicked() {
                        up = Some(i)
                    }
                    if ui.small_button("×").clicked() {
                        remove = Some(i)
                    }
                }
            });
        }
        if let Some((i, j)) = edit {
            if let Err(err) = op.set_section(&e.doc.sketches[j], parent, i) {
                self.error = err.to_string()
            }
        } else if let Some(i) = remove {
            op.sections.remove(i);
        } else if let Some(i) = up {
            op.sections.swap(i, i - 1)
        }
        if let Some(i) = op.path_index()
            && let Some(src) = op.sections.get(i)
        {
            let key = "curves";
            let mut selected =
                serde_json::from_value::<Vec<String>>(op.args[key].clone()).unwrap_or_default();
            ui.collapsing(
                format!("Кривые по порядку · {}", selected.len()),
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Все").clicked() {
                            selected = src.curves.clone()
                        }
                        if ui.small_button("Очистить").clicked() {
                            selected.clear()
                        }
                        if ui.small_button("Обратный порядок").clicked() {
                            selected.reverse()
                        }
                    });
                    ui.label(selected.join(" → "));
                    ui.horizontal_wrapped(|ui| {
                        for id in &src.curves {
                            let on = selected.contains(id);
                            if ui.selectable_label(on, id).clicked() {
                                if on {
                                    selected.retain(|v| v != id)
                                } else {
                                    selected.push(id.clone())
                                }
                            }
                        }
                    });
                },
            );
            op.args[key] = json!(selected);
        }
        if op.key == "cell_grid" {
            if op.args["through_all"] == false {
                if op.args.get("depth").is_none() {
                    op.args["depth"] = json!(5);
                }
            } else if op.args["through_all"] == true
                && let Some(obj) = op.args.as_object_mut()
            {
                obj.remove("depth");
            }
        }
        if op.key == "pipe" {
            let mut hollow = op.args.get("wall").is_some();
            if ui.checkbox(&mut hollow, "Полая труба").changed() {
                if hollow {
                    op.args["wall"] = json!(1)
                } else if let Some(obj) = op.args.as_object_mut() {
                    obj.remove("wall");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sketch(id: u64, plane: usize, z: f64, cmd: &str, args: V) -> Profile {
        let mut p = Profile {
            plane,
            model_id: id,
            book: Some(serde_json::from_value(json!({"ops":[[cmd,args]]})).unwrap()),
            ..Profile::default()
        };
        if z != 0. {
            let mut f = p.sketch_frame();
            f[3][2] = z;
            p.mount = Some(f);
        }
        p
    }
    fn circle(id: u64, r: f64, z: f64) -> Profile {
        sketch(
            id,
            0,
            z,
            "circle.center",
            json!({"center":[0,0],"radius":r,"connect":false}),
        )
    }
    fn path(id: u64, h: f64) -> Profile {
        sketch(
            id,
            1,
            0.,
            "line",
            json!({"points":[[0,0],[0,h]],"connect":false}),
        )
    }
    fn run(d: Document, k: &str, t: Target) -> Result<Document> {
        let mut op = Op::new(k, None);
        for (i, p) in d.sketches.iter().enumerate() {
            op.set_section(p, Pose::default(), i)?;
        }
        Panel::new(op, t, d.selected).compute(d)
    }
    fn close(d: &Document, v: f64) {
        assert!(
            (d.parts[0].volume - v).abs() < 0.01,
            "{} expected {v}",
            d.parts[0].volume
        )
    }
    #[test]
    fn pipe_sketch_renews_and_rejects_lost_path() -> Result<()> {
        let mut d = Document::default();
        d.sketches.push(path(1, 20.));
        let mut d = run(d, "pipe", Target::New)?;
        close(&d, 180. * std::f64::consts::PI);
        d.sketches[0] = path(1, 35.);
        d.solve()?;
        close(&d, 315. * std::f64::consts::PI);
        assert_eq!(d.file_format(), "solidarcad.sketch/23");
        let mut copy = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
        close(&copy, 315. * std::f64::consts::PI);
        copy.sketches.clear();
        assert!(copy.solve().is_err());
        Ok(())
    }
    #[test]
    fn sweep_and_loft_follow_multiple_sketches() -> Result<()> {
        for k in ["sweep", "loft"] {
            let other = |h| {
                if k == "sweep" {
                    path(2, h)
                } else {
                    circle(2, 4., h)
                }
            };
            let mut d = Document::default();
            d.sketches = vec![circle(1, 4., 0.), other(20.)];
            let mut d = run(d, k, Target::New)?;
            close(&d, 320. * std::f64::consts::PI);
            d.sketches[1] = other(30.);
            d.solve()?;
            close(&d, 480. * std::f64::consts::PI);
            let mut copy = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
            close(&copy, 480. * std::f64::consts::PI);
            copy.sketches[0] = circle(1, 2., 0.);
            copy.solve()?;
            assert!(copy.parts[0].volume < d.parts[0].volume);
            copy.sketches.remove(0);
            assert!(copy.solve().is_err());
        }
        Ok(())
    }
    #[test]
    fn rejects_invalid_paths_and_unexpected_file_inputs() -> Result<()> {
        let mut d = Document::default();
        d.sketches = vec![path(1, 20.)];
        let mut op = Op::new("pipe", None);
        op.set_section(&d.sketches[0], Pose::default(), 0)?;
        assert!(!op.recordable());
        assert_eq!(Panel::new(op.clone(), Target::New, None).folded, [false; 3]);
        for bad in [
            json!({"path":"x"}),
            json!({"curves":[]}),
            json!({"curves":["l1","l1"]}),
            json!({"curves":["l23"]}),
            json!({"extra":{"file":"x"}}),
        ] {
            let mut other = op.clone();
            other
                .args
                .as_object_mut()
                .unwrap()
                .extend(bad.as_object().unwrap().clone());
            assert!(
                Panel::new(other, Target::New, None)
                    .compute(d.clone())
                    .is_err()
            );
        }
        op.args["wall"] = json!(1.);
        let hollow = Panel::new(op.clone(), Target::New, None).compute(d.clone())?;
        close(&hollow, 100. * std::f64::consts::PI);
        op.args["wall"] = json!(3.);
        assert!(Panel::new(op, Target::New, None).compute(d).is_err());
        Ok(())
    }
    #[test]
    fn section_document_and_parametric_diameter() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-sections.sldrcad"))?;
        let mut op = Op::new("pipe", None);
        op.set_section(&d.sketches[2], Pose::default(), 0)?;
        op.args["diameter"] = json!("Height3");
        let d = Panel::new(op, Target::New, None).compute(d)?;
        close(&d, 500. * std::f64::consts::PI);
        let mut vars = d.variables.clone();
        vars[0].name = "PipeDiameter".into();
        let mut changed = serde_json::to_value(&vars[0])?;
        changed["expression"] = json!("8");
        vars[0] = serde_json::from_value(changed)?;
        let d = d.reparameterize(vars)?;
        close(&d, 320. * std::f64::consts::PI);
        let saved = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
        close(&saved, 320. * std::f64::consts::PI);
        Ok(())
    }
    #[test]
    fn webs_ribs_emboss_and_cell_grid_change_box() -> Result<()> {
        for k in ["rib", "web", "emboss", "cell_grid"] {
            let d =
                Panel::new(Op::new("box", None), Target::New, None).compute(Document::default())?;
            let mut d = d;
            let source = |x: f64| {
                if matches!(k, "web" | "rib") {
                    sketch(
                        2,
                        0,
                        10.,
                        "line",
                        json!({"points":[[4,10],[x,10]],"connect":false}),
                    )
                } else {
                    sketch(
                        2,
                        0,
                        10.,
                        "rectangle.two_point",
                        json!({"p0":[2,1],"p1":[x,19],"connect":false}),
                    )
                }
            };
            d.sketches.push(source(38.));
            let mut d = run(d, k, Target::Append(0)).map_err(|e| format!("{k}: {e}"))?;
            let v = d.parts[0].volume;
            if k == "cell_grid" {
                assert!(v < 8000.)
            } else {
                assert!(v > 8000., "{k} {v}")
            }
            d.sketches[0] = source(24.);
            d.solve()?;
            assert!((d.parts[0].volume - v).abs() > 1., "{k}");
            let copy = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
            close(&copy, d.parts[0].volume);
        }
        Ok(())
    }
}
