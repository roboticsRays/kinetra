//! Selection and non-destructive previews shared by the solid ribbon.
use super::*;
use assembly::Pose;
use extrusion::Frame;
mod placement;
mod reference;
mod modify_tools;
mod scene;
use reference::Reference;
mod transform;

pub(super) fn placeable(key: &str) -> bool {
    matches!(key, "box" | "cylinder" | "sphere" | "torus" | "coil")
}
fn uses_face(key: &str) -> bool {
    matches!(
        key,
        "thread" | "draft" | "split_face" | "replace_face" | "transform_face" | "dome"
    )
}
#[derive(Clone, Default, PartialEq)]
struct Options {
    copy: bool,
    divide: bool,
    extras: Vec<Operand>,
}
#[derive(Clone, PartialEq)]
struct Revision {
    op: Op,
    target: Target,
    revision: u64,
    options: Options,
    keep: bool,
}
#[derive(Clone, Default)]
pub(super) struct Live {
    pub(super) enabled: bool,
    pub(super) original: Option<usize>,
    pub(super) keep: bool,
    options: Options,
    preview: bool,
    need_body: bool,
    need_face: bool,
    transform: transform::Transform,
    reference: Reference,
    tools: modify_tools::Tools,

    bounds: Option<scene::SceneBounds>,
    cached: Option<Revision>,
    motion: Option<(Revision, Rc<Mesh>)>,
    delay: PreviewDelay,
    trial: Option<Rc<Document>>,
    render: Option<(Camera, [usize; 2], TextureHandle)>,
    pub(super) placement: placement::Placement,
    failure: Option<String>,
}
impl Editor {
    pub(super) fn press_pull(&mut self) {
        if self.current_hit().is_some_and(|h| !h.is_cut()) {
            self.start_direct("offset_face");
        } else {
            self.start_model("press_pull", Target::New);
        }
        self.last_action = Some("press_pull");
    }
}
impl Panel {
    pub(super) fn start_interaction(&mut self, e: &Editor) {
        let k = self.op.key.as_str();
        if self.pipe.is_some() || k == "repair_step" || k == "snapshot" || k == "split_result" {
            return;
        }
        let edit = matches!(self.target, Target::Edit(..));
        self.live = Live {
            enabled: true,
            preview: true,
            original: self.active,
            keep: edit,
            ..Default::default()
        };
        if !edit {
            if placeable(k) {
                self.live.placement.begin(e);
            }
            if k == "move" {
                self.op.args["translate"] = json!([0, 0, 0]);
            }
            if k == "scale" {
                self.op.args["factor"] = json!(1.);
            }
            self.live.need_face = uses_face(k) && e.current_hit().is_none();
            if k == "combine" || k == "split_body" {
                let picks = e.selected_bodies();
                self.live.need_body =
                    e.current_hit().is_none() && picks.len() < 2 && e.doc.parts.len() > 1;

                if k == "combine"
                    && !self.live.need_body
                    && let Some(i) = self.active
                    && picks.contains(&i)
                {
                    let pose = e.doc.parts[i].spec.component.pose;
                    for j in picks.into_iter().filter(|j| *j != i) {
                        if let Ok(operand) = Operand::new(&e.doc.parts[j], pose) {
                            if self.op.tool.is_none() {
                                self.op.tool = Some(operand)
                            } else {
                                self.live.options.extras.push(operand)
                            }
                        }
                    }
                }
            }
        }
        if !edit {
            self.begin_reference(e);
        }
        self.start_modify(e, edit);
        self.initial = (self.op.clone(), self.target);
    }
    fn hint(&self) -> Option<&'static str> {
        let k = self.key();
        if k == "press_pull" {
            return Some("Выберите грань, ребро или замкнутый контур эскиза");
        }
        if let Some(hint)=self.modify_hint(){return Some(hint);}
        if let Some(hint) = self.reference_hint() {
            return Some(hint);
        }
        if self.live.transform.between {
            return Some(if self.live.transform.first.is_some() {
                "Укажите точку назначения на модели"
            } else {
                "Укажите исходную точку на модели"
            });
        }
        if self.live.transform.pivot {
            return Some("Укажите точку отсчёта на поверхности");
        }
        if matches!(k, "move" | "transform_face")
            && !self.live.need_face
            && !self.live.need_body
            && !self.live.options.copy
            && self.op.args.get("matrix").is_none()
            && self.op.args["translate"]
                .as_array()
                .is_some_and(|v| v.iter().all(|n| n.as_f64() == Some(0.)))
            && self
                .op
                .args
                .get("angle")
                .is_none_or(|a| a.as_f64() == Some(0.))
        {
            return Some(if k == "transform_face" {
                "Потяните стрелку или задайте смещение грани"
            } else {
                "Перетащите стрелку или задайте смещение и поворот"
            });
        }
        if k == "scale"
            && (self.op.args["factor"].as_f64() == Some(1.)
                || self.op.args["factors"]
                    .as_array()
                    .is_some_and(|v| v.iter().all(|a| a.as_f64() == Some(1.))))
        {
            return Some("Потяните маркер или укажите масштаб");
        }
        if self.live.need_body {
            return Some("Выберите целевое тело на модели");
        }
        if self.live.need_face {
            return Some(if k == "thread" {
                "Выберите цилиндрическую грань"
            } else {
                "Выберите грань на модели"
            });
        }
        if k == "combine" && self.op.tool.is_none() {
            return Some("Выберите тела-инструменты");
        }
        if let Some(hint) = self.live.placement.prompt(k) {
            return Some(hint);
        }
        if self.op.sections.len() < sections::bounds(k).0 {
            return Some(match k {
                "sweep" if self.op.sections.is_empty() => "Выберите эскиз профиля",
                "sweep" | "pattern.path" => "Выберите эскиз траектории",
                "rib" | "web" => "Выберите линии эскиза",
                "loft" if !self.op.sections.is_empty() => "Выберите следующее сечение",
                _ => "Выберите эскиз на модели",
            });
        }
        None
    }
    pub(super) fn selection_fields(&mut self, ui: &mut Ui, e: &Editor) {
        if !self.live.enabled || self.raw.is_some() {
            return;
        }
        if let Some(h) = self.hint() {
            ui.colored_label(ui.colors().accent, h);
        }
        let edit = matches!(self.target, Target::Edit(..));
        if self.key() == "press_pull" {
            ui.label("Грань — смещение, ребро — скругление, профиль — выдавливание.");
            for (i, p) in e.doc.sketches.iter().enumerate() {
                if ui
                    .button(format!("Эскиз {} · {}", i + 1, e.doc.plane_name(p)))
                    .clicked()
                {
                    self.live.placement.sketch = Some(i);
                }
            }
            return;
        }
        if placeable(self.key()) && !edit {
            self.placement_fields(ui, e);
        }
        if matches!(self.key(), "combine" | "split_body") && !edit {
            let name = self
                .active
                .filter(|_| !self.live.need_body)
                .map(|i| e.doc.name(i))
                .unwrap_or_else(|| "Выбрать".into());
            settings::field(ui, "Целевое тело", |ui| {
                if ui.selectable_label(self.live.need_body, name).clicked() {
                    self.live.need_body = true;
                }
            });
            if self.key() == "combine" {
                let n = usize::from(self.op.tool.is_some()) + self.live.options.extras.len();
                settings::field(ui, "Инструменты", |ui| {
                    if ui
                        .selectable_label(
                            !self.live.need_body,
                            if n == 0 {
                                "Выбрать".into()
                            } else {
                                format!("Выбрано · {n}")
                            },
                        )
                        .clicked()
                        && self.active.is_some()
                    {
                        self.live.need_body = false;
                    }
                    if n > 0
                        && ui
                            .small_button("×")
                            .on_hover_text("Снять выбор инструментов")
                            .clicked()
                    {
                        self.op.tool = None;
                        self.live.options.extras.clear();
                    }
                });
            } else if !self.live.need_body {
                ui.small("Укажите грань, рабочую плоскость или перетащите стрелку сечения.");
            }
        }
        if !edit && self.key() == "move" {
            ui.checkbox(&mut self.live.options.copy, "Создать копию");
        }
        self.modify_fields(ui,e);
        self.reference_fields(ui, e);
        self.transform_fields(ui, e);
        if self.key() == "loft" && self.op.sections.len() >= 2 {
            ui.small("Выберите ещё одно сечение или примените операцию.");
        }
        if ui
            .checkbox(&mut self.live.preview, "Предпросмотр на модели")
            .changed()
        {
            self.live.render = None;
        }
        if let Some(d) = self.live.trial.as_ref()
            && let Some(i) = d.selected
        {
            ui.small(format!("Объём · {:.3} мм³", d.parts[i].volume));
        }
    }
    fn revision(&self, revision: u64) -> Revision {
        Revision {
            op: self.op.clone(),
            target: self.target,
            revision,
            options: self.live.options.clone(),
            keep: self.live.keep,
        }
    }
    pub(super) fn refresh_interaction(&mut self, e: &Editor, ctx: &Context) {
        if !self.live.enabled {
            return;
        }
        if !self.live.preview || self.raw.is_some() || self.hint().is_some() {
            self.missing=None;
            self.live.delay = PreviewDelay::default();
            let moving = self.live.motion.take().is_some();
            if self.live.cached.take().is_some() || moving {
                self.live.render = None;
                self.live.trial = None;
                self.live.failure = None;
                self.error.clear();
            }
            return;
        }
        let key = self.revision(e.doc.revision);
        if self.live.cached.as_ref() == Some(&key) {
            if let Some(s) = &self.live.failure {
                self.error = s.clone();
            }
            return;
        }
        self.missing=None;
        let dragging = self.is_dragging();
        if self.live.delay.defer(ctx, dragging) {
            if self.live.tools.handle.dragging() && self.key() != "move" { return; }
            if placeable(self.key()) {
                if self.live.trial.take().is_some() {
                    self.live.render = None;
                }
                self.live.cached = None;
                self.live.failure = None;
                self.error.clear();
                return;
            }
            if self.live.motion.as_ref().is_some_and(|(k, _)| k == &key) {
                return;
            }
            if let Some(mesh) = self.moving_mesh(e) {
                self.live.motion = Some((key, Rc::new(mesh)));
                self.live.cached = None;
                self.live.render = None;
                self.live.trial = None;
                self.live.failure = None;
                self.error.clear();
                ctx.request_repaint();
                return;
            }
        }
        self.live.motion = None;
        self.live.cached = Some(key);
        self.live.render = None;
        self.live.trial = None;
        self.live.failure = None;
        self.error.clear();
        self.missing=None;
        match self.clone().compute_interaction(e.doc.clone()) {
            Ok(d) => self.live.trial = Some(Rc::new(d)),
            Err(err) => {
                self.error = err.to_string();
                self.missing=binding::failure(&*err);
                self.live.failure = Some(self.error.clone());
            }
        }
        ctx.request_repaint();
    }
    pub(super) fn live_trial(&self, revision: u64) -> Option<Document> {
        if self.raw.is_some() || self.live.cached.as_ref()? != &self.revision(revision) {
            return None;
        }
        self.live.trial.as_deref().cloned()
    }
    pub(super) fn interaction_ready(&self) -> bool {
        !self.live.enabled
            || self.raw.is_some()
            || (self.hint().is_none()
                && (!self.live.preview || self.live.trial.is_some() && self.error.is_empty()))
    }
    pub(super) fn compute_interaction(mut self, mut d: Document) -> Result<Document> {
        if !self.live.enabled || self.raw.is_some() {
            return self.compute(d);
        }
        if let Some(h) = self.hint() {
            return Err(h.into());
        }
        if self.is_silhouette() && self.live.options.divide { self.split_solid()?; }
        if self.key() == "move"
            && self.live.options.copy
            && let Target::Append(i) = self.target
        {
            if d.parts.len() + d.deferred.len() >= 100 {
                return Err("Предел проекта — 100 тел".into());
            }
            let src = &d.parts[i];
            let mut tool = Operand::new(src, src.spec.component.pose)?;
            tool.id = 0;
            let mut op = Op::new("snapshot", None);
            op.tool = Some(tool);
            op.args = json!({});
            let mut s = Profile {
                base: Some(op),
                model_id: d.next_id(),
                ..Default::default()
            };
            s.component.name = format!("{} · копия", d.name(i));
            s.component.pose = src.spec.component.pose;
            self.target = Target::Append(d.parts.len());
            d.parts.push(Rc::new(s.make()?));
        }
        if self.key() == "combine"
            && let Target::Append(i) = self.target
        {
            let operands = self
                .op
                .tool
                .iter()
                .chain(&self.live.options.extras)
                .cloned()
                .collect::<Vec<_>>();
            if operands.is_empty() {
                return Err("Выберите инструмент".into());
            }
            for operand in operands {
                let j = d
                    .parts
                    .iter()
                    .position(|p| p.spec.model_id == operand.id)
                    .ok_or("Тело-инструмент удалено")?;
                if j == i {
                    return Err("Целевое тело не может быть инструментом".into());
                }
                self.op.tool = Some(operand);
                d = self.clone().compute(d)?;
                if !self.live.keep && !d.hidden.contains(&j) {
                    d.hidden.push(j);
                }
            }
            return Ok(d);
        }
        self.compute(d)
    }
    pub(super) fn toggle_tool(&mut self, e: &Editor, j: usize) -> Result<()> {
        let i = self.active.ok_or("Выберите целевое тело")?;
        if j == i {
            return Err("Выберите другое тело".into());
        }
        let p = &e.doc.parts[j];
        let id = p.spec.model_id;
        if self.op.tool.as_ref().is_some_and(|o| o.id == id) {
            self.op.tool = if self.live.options.extras.is_empty() {
                None
            } else {
                Some(self.live.options.extras.remove(0))
            };
        } else if let Some(idx) = self.live.options.extras.iter().position(|o| o.id == id) {
            self.live.options.extras.remove(idx);
        } else {
            let op = Operand::new(p, e.doc.parts[i].spec.component.pose)?;
            if self.op.tool.is_none() || matches!(self.target, Target::Edit(..)) {
                self.op.tool = Some(op)
            } else {
                self.live.options.extras.push(op)
            }
        }
        self.live.need_body = false;
        self.error.clear();
        Ok(())
    }
    pub(super) fn has_tool(&self, id: u64) -> bool {
        self.op
            .tool
            .iter()
            .chain(&self.live.options.extras)
            .any(|o| o.id == id)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn editor() -> Editor {
        Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()))
    }
    fn add_box(e: &mut Editor, x: f64) -> Result<()> {
        let mut op = Op::new("box", None);
        op.args["corner"] = json!([x, 0., 0.]);
        Panel::new(op, Target::New, None).apply(e)
    }

    #[test]
    fn placed_boxes_local_dimensions_survive_reopen_and_reverse() -> Result<()> {
        for plane in 0..3 {
            let mut e = editor();
            let f = Profile {
                plane,
                ..Default::default()
            }
            .sketch_frame();
            let mut op = Op::new("box", None);
            op.args["_placement"] = json!(f);
            op.args["height"] = json!(-10.);
            Panel::new(op, Target::New, None).apply(&mut e)?;
            let d = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
            let part = &d.parts[0];
            assert!((part.volume - 8000.).abs() < 1e-4);
            let (lo, hi) = part.world_box().unwrap();
            let center = Pose::from_frame(f).point([20., 10., -5.]);
            for i in 0..3 {
                assert!(((lo[i] + hi[i]) * 0.5 - center[i]).abs() < 1e-5);
            }
        }
        Ok(())
    }
    #[test]
    fn combine_three_solids_trial_does_not_consume_originals() -> Result<()> {
        let mut e = editor();
        for x in [0., 32., 64.] {
            add_box(&mut e, x)?;
        }
        let mut p = Panel::new(Op::new("combine", None), Target::Append(0), Some(0));
        p.start_interaction(&e);
        p.toggle_tool(&e, 1)?;
        p.toggle_tool(&e, 2)?;
        let prior = e.doc.bytes()?;
        p.refresh_interaction(&e, &Context::default());
        assert!(p.interaction_ready(), "{}", p.error);
        assert!(e.doc.bytes()? == prior);
        let d = p.live_trial(e.doc.revision).unwrap();
        assert_eq!(d.hidden, vec![1, 2]);
        assert!((d.parts[0].volume - 20800.).abs() < 1e-4);
        p.live.keep = true;
        p.toggle_tool(&e, 2)?;
        p.refresh_interaction(&e, &Context::default());
        p.apply(&mut e)?;
        assert!(e.doc.hidden.is_empty());
        assert!((e.doc.parts[0].volume - 14400.).abs() < 1e-4);
        let reopened = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert!((reopened.parts[0].volume - 14400.).abs() < 1e-4);
        e.travel(false);
        assert!(e.doc.bytes()? == prior);
        Ok(())
    }
    #[test]
    fn destination_on_neighbor_does_not_change_source() -> Result<()> {
        let mut e = editor();
        add_box(&mut e, 0.)?;
        add_box(&mut e, 55.)?;
        let mut p = Panel::new(Op::new("align", None), Target::Append(0), Some(0));
        p.start_interaction(&e);
        p.op.args["from"] = json!([40., 0., 0.]);
        p.pick_destination(&e, 1, 0, [55., 0., 0.])?;
        assert_eq!(p.active, Some(0));
        p.apply(&mut e)?;
        let d = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert!((d.parts[0].world_box().unwrap().0[0] - 15.).abs() < 1e-4);
        assert!((d.parts[1].world_box().unwrap().0[0] - 55.).abs() < 1e-4);
        Ok(())
    }
    #[test]
    fn scale_about_selected_corner_and_move_with_rotation() -> Result<()> {
        let mut e = editor();
        add_box(&mut e, 0.)?;
        let mut panel = Panel::new(Op::new("scale", None), Target::Append(0), Some(0));
        panel.start_interaction(&e);
        assert!(panel.hint().is_some());
        panel.pick_pivot(&e, [40., 0., 0.])?;
        panel.op.args.as_object_mut().unwrap().remove("factor");
        panel.op.args["factors"] = json!([2., 1., 0.5]);
        panel.apply(&mut e)?;
        let (lo, hi) = e.doc.parts[0].world_box().unwrap();
        assert!((lo[0] + 40.).abs() < 1e-4 && (hi[0] - 40.).abs() < 1e-4);
        let mut panel = Panel::new(Op::new("move", None), Target::Append(0), Some(0));
        panel.start_interaction(&e);
        panel.pick_pivot(&e, [0., 0., 0.])?;
        panel.op.args["angle"] = json!(90.);
        panel.op.args["axis"] = json!([0., 0., 1.]);
        panel.op.args["translate"] = json!([0., 5., 0.]);
        panel.apply(&mut e)?;
        let (lo, hi) = e.doc.parts[0].world_box().unwrap();
        assert!((lo[1] + 35.).abs() < 1e-4 && (hi[1] - 45.).abs() < 1e-4);
        Ok(())
    }
    #[test]
    fn copy_move_is_one_undo_and_does_not_mutate_source() -> Result<()> {
        let mut e = editor();
        add_box(&mut e, 0.)?;
        let mut p = Panel::new(Op::new("move", None), Target::Append(0), Some(0));
        p.start_interaction(&e);
        p.live.options.copy = true;
        p.op.args["translate"] = json!([0, 5, 12]);
        p.apply(&mut e)?;
        assert_eq!(e.doc.parts.len(), 2);
        for (i, z) in [(0, 0.), (1, 12.)] {
            assert!((e.doc.parts[i].world_box().unwrap().0[2] - z).abs() < 1e-5);
        }
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 1);
        Ok(())
    }
}
