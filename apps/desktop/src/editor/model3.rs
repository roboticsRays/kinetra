//! Parametric 3D features. Each operation is evaluated on the *local* B-rep
//! before the assembly pose. Only a successful, closed result can enter history.
mod advanced;
pub(super) mod arrays;
mod chain;
mod derived;
mod handles;
mod interaction;
pub(super) mod keyboard;
mod linked;
mod pipe;
mod repair;
mod resize;
mod sections;
use super::*;
use serde_json::{Value as V, json};
use solidcraft_engine::{Session, cmd, kernel};
const PRIMITIVES: &[(&str, &str)] = &[
    ("box", "Параллелепипед"),
    ("cylinder", "Цилиндр"),
    ("cone", "Конус"),
    ("sphere", "Сфера"),
    ("torus", "Тор"),
    ("wedge", "Клин"),
    ("coil", "Спираль"),
    ("cam", "Кулачок"),
];
const MODIFY: &[(&str, &str)] = &[
    ("split_body", "Разделить тело"),
    ("split_face", "Разделить грань"),
    ("replace_face", "Заменить грань"),
    ("align", "Выровнять"),
    ("dogbone", "Разгрузка углов"),
    ("combine", "Объединить / вычесть"),
    ("shell", "Оболочка"),
    ("press_pull", "Вытянуть или вдавить"),
    ("offset_face", "Смещение граней"),
    ("transform_face", "Переместить грань"),
    ("dome", "Купол"),
    ("draft", "Уклон"),
    ("move", "Переместить или копировать"),
    ("scale", "Масштабирование"),
    ("mirror", "Зеркальное отражение"),
    ("thread", "Резьба"),
    ("vertex_chamfer", "Фаска вершины"),
];
fn primitive(k: &str) -> bool {
    PRIMITIVES.iter().any(|e| e.0 == k)
}
// Existing documents and recorded sequences can contain solid.hole.
// This compatibility path is deliberately separate from the command menus.
fn stored_modifier(key: &str) -> bool {
    key == "hole" || MODIFY.iter().any(|(k, _)| *k == key)
}
fn label(k: &str) -> &'static str {
    if k == "hole" {
        return "Отверстие";
    }
    if k == "revolve" {
        return "Вращение";
    }
    PRIMITIVES
        .iter()
        .chain(MODIFY)
        .chain(sections::FORMS)
        .chain(sections::WALLS)
        .chain(derived::FORMS)
        .find(|e| e.0 == k)
        .map_or("Операция", |e| e.1)
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Op {
    pub(super) key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) anchor: Option<linked::Anchor>,
    pub(super) args: V,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tool: Option<Operand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    array: Option<Rc<arrays::Link>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chain: Option<Rc<chain::Chain>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sections: Vec<Rc<chain::Chain>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    derived: Option<Box<derived::Sources>>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Operand {
    pub(super) id: u64,
    // Snapshot in the target body's frame, so the file can reconstruct
    // both parts before running the assembly dependency solver.
    record: Rc<str>,
}
impl Operand {
    pub(super) fn body(&self) -> Result<solidarcad_step::Body> {
        if self.record.len() > 8_000_000 {
            return Err("Слишком большой инструмент".into());
        }
        Ok(solidarcad_step::Body::from_record(&serde_json::from_str(&self.record)?, false)?.0)
    }
    pub(super) fn new(part: &Part, pose: assembly::Pose) -> Result<Self> {
        let id = part.spec.model_id;
        if id == 0 {
            return Err(
                "Сохраните и откройте исходную деталь для присвоения идентификатора".into(),
            );
        }
        let (body, _) = solidarcad_step::Body::from_record(&part.body()?.to_record()?.0, true)?;
        if pose != assembly::Pose::default() {
            assembly::Pose::default().relative(pose).apply(&body)?;
        }
        let record = serde_json::to_string(&body.to_record()?.0)?;
        if record.len() > 8_000_000 {
            return Err("Слишком большой объём геометрии инструмента".into());
        }
        Ok(Self {
            id,
            record: record.into(),
        })
    }
}

impl Profile {
    pub(super) fn combine_tools(&self) -> impl Iterator<Item = u64> {
        self.operations3().flat_map(Op::source_bodies)
    }
    pub(super) fn sync_sketch_inputs(&mut self, doc: Option<&Document>) -> Result<()> {
        if let Some(base) = &mut self.base {
            base.sync_sections(doc, assembly::Pose::default())?;
        }
        let n = if doc.is_some() {
            self.active_counts()?.1
        } else {
            self.details.len()
        };
        for detail in &mut self.details[..n] {
            if let Kind::Model(op) = &mut detail.kind {
                op.sync_chain(doc, self.component.pose)?;
                op.sync_sections(doc, self.component.pose)?;
            }
        }
        Ok(())
    }
    pub(super) fn sync_combine(&mut self, doc: Option<&Document>) -> Result<()> {
        self.refresh_pattern(doc)?;
        self.refresh_output(doc)?;
        if let Some(op) = &mut self.base {
            op.sync_inputs(doc)?;
        }
        self.sync_sketch_inputs(doc)?;
        let n = if doc.is_some() {
            self.active_counts()?.1
        } else {
            self.details.len()
        };
        for detail in &mut self.details[..n] {
            if let Kind::Model(op) = &mut detail.kind
                && let Some(tool) = &mut op.tool
                && tool.id != 0
            {
                if let Some(d) = doc {
                    let src = d
                        .parts
                        .iter()
                        .find(|p| p.spec.model_id == tool.id)
                        .ok_or("Удалён инструмент булевой операции")?;
                    if matches!(op.key.as_str(), "split_body" | "replace_face" | "split_face") && op.args["plane"] == "face" {
                        op.sync_cutter(src, self.component.pose)?;
                    } else {
                        *tool = Operand::new(src, self.component.pose)?;
                    }
                } else {
                    tool.id = 0
                }
            }
        }
        Ok(())
    }
    pub(super) fn operations3(&self) -> impl Iterator<Item = &Op> {
        self.base.iter().chain(self.details.iter().filter_map(|d| {
            if let Kind::Model(o) = &d.kind {
                Some(o)
            } else {
                None
            }
        }))
    }
    pub(super) fn has_model(&self) -> bool {
        self.operations3().next().is_some()
    }
}
impl Op {
    pub(in crate::editor) fn source_bodies(&self) -> impl Iterator<Item = u64> + '_ {
        self.tool
            .iter()
            .map(|t| t.id)
            .chain(self.input_ids())
            .chain(self.array.as_ref().and_then(|a| a.master()))
            .chain(self.pattern_bindings().filter_map(|b| b.body()))
            .filter(|&id| id != 0)
    }
    pub(super) fn title(&self) -> String {
        match self.key.as_str() {
            "split_result" => "Зависимая часть".into(),
            "snapshot" if self.args["repaired"] == true => "Восстановлено из STEP".into(),
            "pattern_instance" => "Экземпляр массива".into(),
            "snapshot" => "Независимое тело".into(),
            "repair_step" => "Восстановить STEP".into(),
            _ => label(&self.key).into(),
        }
    }
    pub(super) fn new(k: &str, face: Option<&Support>) -> Self {
        let o = face.map_or([0.; 3], |f| f.frame[3]);
        let point = face
            .and_then(|f| {
                let [x, y] = f.witness()?;
                let [u, v, _, p] = f.frame;
                Some(std::array::from_fn(|i| p[i] + u[i] * x + v[i] * y))
            })
            .unwrap_or(o);
        let args = match k {
            "repair_step" => json!({"gap":0.2,"patch_holes":false}),
            "bounding_solid" => json!({"margin":0}),
            "boundary_fill" => json!({"cells":[[1,1,1]]}),
            "finger_joint" => json!({"count":3,"clearance":0.1,"edge_offset":0,"inverted":false}),
            "tab_slot" => json!({"count":2,"clearance":0.1,"tab_width":6}),
            "pattern.path" => json!({"count":3,"spacing":5,"orientation":"identical","flip":false}),
            "box" => json!({"length":40,"width":20,"height":10,"corner":[0,0,0]}),
            "wedge" => {
                json!({"length":40,"width":20,"height":10,"top_x_min":0,"top_x_max":25,"top_z_min":0,"top_z_max":5,"corner":[0,0,0]})
            }
            "cone" => json!({"radius":12,"top_radius":5,"height":20,"base":[0,0,0]}),
            "cylinder" => json!({"radius":10,"height":20,"base":[0,0,0]}),
            "sphere" => json!({"radius":15,"center":[0,0,0]}),
            "torus" => json!({"major":15,"minor":4,"center":[0,0,0]}),
            "coil" => json!({"diameter":20,"turns":4,"height":30,"section_size":2}),
            "cam" => {
                json!({"base_radius":15,"roller_radius":0,"thickness":5,"stages":[{"law":"harmonic","sweep_deg":180,"end_lift":5},{"law":"harmonic","sweep_deg":180,"end_lift":0}]})
            }
            "split_face" => json!({"faces":[point],"plane":{"origin":[10,0,0],"normal":[1,0,0]}}),
            "replace_face" => {
                json!({"faces":[point],"target":{"origin":[0,0,15],"normal":[0,0,1]}})
            }
            "dogbone" => json!({"faces":[point],"diameter":3}),
            "align" => json!({"bodies":["Base"],"from":[0,0,0],"to":[10,0,0]}),
            "split_body" => json!({"plane":"XY","offset":5.}),
            "combine" => json!({"operation":"join"}),
            "shell" => json!({"faces":if face.is_some(){vec![point]}else{vec![]},"thickness":1}),
            "press_pull" => json!({"face":point,"distance":2}),
            "dome" => json!({"face":point,"height":3}),
            "offset_face" => json!({"faces":[point],"distance":2}),
            "draft" => json!({"faces":[point],"neutral":"XY","angle":3}),
            "transform_face" => json!({"face":point,"translate":[0,0,2]}),
            "move" => json!({"bodies":["Base"],"translate":[10,0,0]}),
            "mirror" => json!({"bodies":["Base"],"plane":"YZ","combine":true}),
            "thread" => json!({"face":point,"modeled":true}),
            "vertex_chamfer" => json!({"vertices":[[0,0,0]],"distance":1}),
            "scale" => json!({"bodies":["Base"],"factor":1.5}),
            "pipe" => json!({"diameter":6}),
            "loft" => json!({}),
            "sweep" => json!({"twist":0,"scale":1,"orientation":"perpendicular"}),
            "rib" | "web" => json!({"thickness":2,"depth":5,"direction":"normal","flip":true}),
            "emboss" => json!({"depth":2,"mode":"emboss"}),
            "cell_grid" => {
                json!({"size":5,"web":2,"direction":"negative","shape":"hexagon","clip":"whole","through_all":true})
            }
            "revolve" => json!({"axis":"x","angle":360}),
            _ => V::Null,
        };
        Self {
            key: k.into(),
            args,
            tool: None,
            chain: None,
            sections: vec![],
            derived: derived::creates(k).then(Box::default),
            array: None,
            anchor: None,
        }
    }
    pub(super) fn build(
        &self,
        p: &Profile,
        body: Option<&solidarcad_step::Body>,
    ) -> Result<(solidarcad_step::Body, f64)> {
        let k = self.key.as_str();
        if !(primitive(k)
            || derived::creates(k)
            || sections::uses_sketch(k)
            || stored_modifier(k)
            || matches!(k, "revolve" | "snapshot" | "split_result" | "pattern_instance"))
            || !self.args.is_object()
            || atelier::unsafe_input(&self.args)
            || self.args.to_string().len() > 65536
        {
            return Err("Недопустимая операция 3D или параметры".into());
        }
        if derived::creates(k) || self.derived.is_some() {
            if body.is_some() {
                return Err("Построение по телам должно быть основой".into());
            }
            return self.build_derived(p);
        }
        if interaction::placeable(k) && self.args.get("_placement").is_some() {
            return self.build_placed(p,body);
        }
        if k == "pipe" && self.args.get("section").is_some() {
            return self.build_pipe(p, body);
        }
        if (k == "draft" && (self.args.get("_absolute").is_some() || self.args["_sides"].as_u64().unwrap_or(0) != 0
            || self.args["_level"].as_f64().unwrap_or(0.) != 0.))
            || (matches!(k, "split_face" | "replace_face") && self.tool.is_some())
            || (k == "replace_face" && (self.args["_trim"] == true || (self.args["_fit_plane"]==true && self.args["faces"].as_array().is_some_and(|v|v.len()==1))))
        {
            return self.advanced(body.ok_or("Выберите тело")?);
        }
        if k == "split_body" {
            return self.partition(body.ok_or("Выберите тело")?, false);
        }
        if matches!(k, "snapshot" | "split_result" | "pattern_instance") {
            if body.is_some() {
                return Err("Операция доступна только в основе".into());
            }
            let raw = self.snapshot()?;
            return if k == "snapshot" || k == "pattern_instance"
                || self.args["plane"] == "face"
                || self.args["plane"] == "chain"
            {
                Ok(raw)
            } else {
                self.partition(&raw.0, true)
            };
        }
        if k == "combine" {
            use solidarcad_step::{Body, BooleanOp, boolean};
            let other = self
                .tool
                .as_ref()
                .ok_or("Выберите инструмент в списке тел")?;
            let mode = match self.args["operation"].as_str() {
                Some("join") => BooleanOp::Union,
                Some("cut") => BooleanOp::Subtract,
                Some("intersect") => BooleanOp::Intersect,
                _ => return Err("Проверьте режим".into()),
            };
            let (a, _) = Body::from_record(&body.ok_or("Нет целевого тела")?.to_record()?.0, true)?;
            let b = other.body()?;
            let result = boolean(a, b, mode)?.ok_or("Пустой результат операции")?;
            let volume = result.volume(1e-9)?;
            if !volume.is_finite() || volume <= 0. {
                return Err("Пустое тело".into());
            }
            return Ok((result, volume));
        }
        if k == "thread" && self.args.get("modeled") != Some(&V::Bool(true)) {
            return Err("Выберите моделируемую резьбу".into());
        }
        if self.tool.is_some() {
            return Err("Неожиданный инструмент".into());
        }
        let id = format!("solid.{k}");
        cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
        let mut session = if k == "revolve" {
            if body.is_some() {
                return Err("Вращение должно начинать тело".into());
            }
            p.book
                .as_ref()
                .ok_or("Сначала завершите эскиз")?
                .model_session(p.mount.is_none().then(|| p.sketch_frame()))?
        } else {
            let mut design = solidcraft_engine::doc::Document::new("Модель");
            atelier::parameters::install(&p.variables, &mut design)?;
            if let Some(b) = body {
                let base = kernel::Body::from_record(b.to_record()?.0)?;
                let item = kernel::NativeRecordBody {
                    name: "Base".into(),
                    body: &base,
                    issues: Vec::new(),
                };
                let sf =
                    solidcraft_engine::io::native_records_import_feature("Base", &[item], "Base")?;
                let f = design.add_feature(sf.kind, Some("Base"))?;
                design
                    .feature_mut(f)
                    .ok_or("Нет исходного тела")?
                    .body_names = vec!["Base".into()];
            } else if !primitive(k) && !sections::creates(k) {
                return Err("Выберите тело".into());
            }
            Box::new(Session::new(design))
        };
        let mut args = self.build_sections(&mut session)?;
        if k=="shell" && let Some(round)=args.as_object_mut().and_then(|v|v.remove("rim_round")){
            let n:[f64;3]=serde_json::from_value(round["normal"].clone())?;
            let radius=round["radius"].as_f64().filter(|v|*v>0.).ok_or("Проверьте радиус")?;
            let b=kernel::Body::from_record(body.ok_or("Выберите тело")?.to_record()?.0)?;
            let point:[f64;3]=serde_json::from_value(args["faces"][0].clone())?;
            let face=(0..b.try_record()?.faces.len()).find(|&i|{
                b.face_normal_at(i,point.into()).ok().flatten().is_some_and(|q|(q.x*n[0]+q.y*n[1]+q.z*n[2]).abs()>0.99999)
            }).ok_or("Не найдена плоская грань для скругления")? as u32;
            let lines=b.edge_faces_and_points();
            let rim=lines.iter().filter(|(faces,_)|faces.contains(&face)).flat_map(|(_,pts)|pts.iter().copied()).collect::<Vec<_>>();
            let mut edges=Vec::new();
            for (_,v) in lines{
                if v.len()!=2{continue;}
                let (a,z)=(v[0],v[1]);
                if !rim.iter().any(|q|*q==a || *q==z){continue;}
                let d=z-a;
                let norm=d.x.hypot(d.y).hypot(d.z);
                if norm>1e-8 && (d.x*n[0]+d.y*n[1]+d.z*n[2]).abs()>0.999999*norm{
                    let mid=a+d*0.5;
                    edges.push([mid.x,mid.y,mid.z]);
                }
            }
            if edges.is_empty(){return Err("Нет прямых рёбер вдоль нормали для скругления".into());}
            session.execute("solid.fillet",&json!({"body":"Base","edges":edges,"radius":radius}))?;
            if let Some(err)=session.model.results.iter().find_map(|r|r.error.as_ref()){return Err(err.to_string().into());}
        }
        session.execute(&id, &args).map_err(|err| {
            let text = err.to_string();
            if k == "pipe" && text.contains("the wall must be thinner than the radius") {
                "Толщина стенки трубы должна быть меньше радиуса".to_owned()
            } else {
                text
            }
        })?;
        if let Some(e) = session.model.results.iter().find_map(|r| r.error.as_ref()) {
            return Err(e.to_string().into());
        }
        let state = session.model.state();
        let [result] = state.bodies.as_slice() else {
            return Err(
                "Операция должна давать одно твёрдое тело. Проверьте пересечение и выбранный режим"
                    .into(),
            );
        };
        let (b, _) = solidarcad_step::Body::from_record(result.body.try_record()?, true)?;
        let volume = b.volume(1e-9)?;
        if !volume.is_finite() || volume <= 0. {
            return Err("У результата отсутствует положительный объём".into());
        }
        Ok((b, volume))
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Target {
    New,
    Sketch(usize),
    Append(usize),
    Edit(usize, Option<usize>),
}
#[derive(Clone)]
pub(super) struct Panel {
    pub(super) missing: Option<binding::Failure>,
    live: interaction::Live,
    pipe: Option<Box<pipe::State>>,
    input: keyboard::Input,
    initial: (Op, Target),
    folded: [bool; 3],
    repair_file: String,
    handles: Option<Rc<handles::Handles>>,
    preview: Option<(TextureHandle, String, u64)>,
    op: Op,
    target: Target,
    raw: Option<String>,
    error: String,
    active: Option<usize>,
}
impl Panel {
    pub(in crate::editor) fn key(&self)->&str{&self.op.key}
    fn new(op: Op, target: Target, active: Option<usize>) -> Self {
        Self {
            missing: None,
            live: Default::default(),
            pipe: (op.key == "pipe").then(|| Box::new(pipe::State::new(&op))),
            initial: (op.clone(), target),
            op,
            input: Default::default(),
            folded: [false; 3],
            repair_file: String::new(),
            handles: None,
            preview: None,
            target,
            raw: None,
            error: String::new(),
            active,
        }
    }
    fn apply(self, e: &mut Editor) -> Result<()> {
        let text = match self.target {
            Target::New | Target::Sketch(_) => "Тело создано",
            Target::Append(_) if self.op.key == "split_body" => {
                "Разделение выполнено. Измените сечения на исходном теле"
            }
            _ => "Операция выполнена",
        };
        if let Target::Edit(i, j) = self.target
            && self.raw.is_none()
            && let Some(part) = e.doc.parts.get(i)
        {
            let previous = match j {
                Some(slot) => part.spec.details.get(slot).and_then(|d| {
                    if let Kind::Model(op) = &d.kind {
                        Some(op)
                    } else {
                        None
                    }
                }),
                None => part.spec.base.as_ref(),
            };
            if previous == Some(&self.op) {
                e.message = "Параметры не изменились".into();
                return Ok(());
            }
        }
        let d = match self.live_trial(e.doc.revision).or_else(||self.pipe_trial(e.doc.revision)) {
            Some(trial) => trial,
            None => self.compute_interaction(e.doc.clone())?,
        };
        let revision = e.doc.revision;
        e.change(d);
        if e.doc.revision == revision {
            return Err(e.message.clone().into());
        }
        e.message = text.into();
        Ok(())
    }
    fn preview_body(&mut self, e: &Editor, ctx: &Context) -> Result<()> {
        let trial = self.clone().compute_interaction(e.doc.clone())?;
        let i = trial.selected.ok_or("Нет результата")?;
        let p = &trial.parts[i];
        let mut stages = Vec::<Part>::new();
        let mut show = vec![(&p.mesh, true)];
        let mut summary = format!("{} · {:.3} мм³", trial.name(i), p.volume);
        if self.op.derived.is_some() {
            let mut total = p.volume;
            for q in &trial.parts {
                if q.spec.base.as_ref().and_then(Op::owner) == Some(p.spec.model_id) {
                    show.push((&q.mesh, false));
                    total += q.volume;
                }
            }
            if show.len() > 1 {
                summary = format!("Тел в результате {} · объём {:.3} мм³", show.len(), total);
            }
        }
        if self.op.key == "split_body" {
            let (j, step) = match self.target {
                Target::Append(j) => (j, trial.parts[j].spec.next_stage),
                Target::Edit(_, Some(slot)) => (i, trial.parts[i].spec.details[slot].id),
                _ => return Err("Нет шага разделения".into()),
            };
            let parent = &trial.parts[j].spec;
            stages.push(parent.split_stage(Some(step))?);
            for part in &trial.parts {
                if part.spec.base.as_ref().and_then(|op| op.split_origin())
                    == Some([parent.model_id, step])
                {
                    stages.push(part.spec.split_stage(None)?);
                }
            }
            show = stages
                .iter()
                .enumerate()
                .map(|(index, part)| (&part.mesh, index == 0))
                .collect();
            let original = &stages[0];
            let total = stages.iter().map(|p| p.volume).sum::<f64>();
            summary = format!(
                "Частей {} · всего {:.3} мм³. Имя «{}» остаётся у выделенной части объёмом {:.3} мм³",
                show.len(),
                total,
                trial.name(j),
                original.volume
            );
        }
        let mut cam = e.camera;
        cam.fit();
        cam.section = None;
        let img = view::scene(&show, cam, [580, 320], None).0;
        self.preview = Some((
            ctx.load_texture("model-result", img, TextureOptions::LINEAR),
            summary,
            e.doc.revision,
        ));
        Ok(())
    }
    fn compute(mut self, mut d: Document) -> Result<Document> {
        if self.op.key == "repair_step" {
            self.op = self.repaired_snapshot()?;
        }
        if let Some(raw) = self.raw.take() {
            self.op.args = serde_json::from_str(&raw)?;
        }
        if let Target::Append(i) = self.target
            && self.op.key == "split_body"
        {
            return Editor::partition_doc(d, i, self.op);
        }
        if let Some(value) = self.op.args.get("count").and_then(V::as_f64) {
            if !(1.0..=u32::MAX as f64).contains(&value) || value.fract() != 0. {
                return Err("Количество должно быть положительным целым числом".into());
            }
            self.op.args["count"] = json!(value as u32);
        }
        let pose = match self.target {
            Target::Append(i) | Target::Edit(i, Some(_)) => {
                let part = d.parts.get(i).ok_or("Тело удалено")?;
                if matches!(self.op.key.as_str(), "move" | "align") && d.grounded(i) {
                    return Err("Компонент закреплён. Сначала открепите его в дереве построений.".into());
                }
                part.spec.component.pose
            }
            _ => assembly::Pose::default(),
        };
        self.op.sync_chain(Some(&d), pose)?;
        self.op.sync_sections(Some(&d), pose)?;
        self.op.sync_inputs(Some(&d))?;
        let floor = d.next_id();
        if self.op.key != "split_body" || !self.op.shaped_cut() {
            self.resize_outputs(&mut d, None, floor)?;
        }
        if derived::creates(&self.op.key) && matches!(self.target, Target::New) {
            return self.op.add_outputs(d);
        }
        match self.target {
            Target::New | Target::Sketch(_) => {
                if d.parts.len() >= 100 {
                    return Err("Предел проекта — 100 тел".into());
                }
                let mut p = Profile::default();
                if let Target::Sketch(i) = self.target {
                    let src = d.sketches.get(i).ok_or("Эскиз удалён")?;
                    p.book = src.book.clone();
                    p.shared = Some(src.model_id);
                    p.mount = src.mount;
                    p.plane = src.plane;
                }
                p.model_id = d.next_id();
                p.base = Some(self.op);
                p.seed(&d.variables);
                let part = Rc::new(p.make()?);
                d.selected = Some(d.parts.len());
                d.parts.push(part);
                d.solve()?;
                Ok(d)
            }
            Target::Append(i) | Target::Edit(i, _) => {
                let mut p = d.parts.get(i).ok_or("Тело удалено")?.spec.clone();
                match self.target {
                    Target::Edit(_, None) => p.base = Some(self.op),
                    Target::Edit(_, Some(j)) => {
                        p.details.get_mut(j).ok_or("Операция удалена")?.kind = Kind::Model(self.op)
                    }
                    _ => p.insert_detail(Detail {
                        id: 0,
                        disabled: false,
                        after: p.features.len(),
                        expressions: Default::default(),
                        kind: Kind::Model(self.op),
                    }),
                }
                let row = if matches!(self.target, Target::Edit(..)) {
                    d.resize_splits(i, &mut p, floor)?.0
                } else {
                    i
                };
                d.selected = Some(row);
                if matches!(self.target,Target::Edit(..)) {
                    d.edit_profile(row,p)?;
                }else{
                    d.parts[row]=Rc::new(p.make()?);
                    d.solve_edited_inputs()?;
                }
                Ok(d)
            }
        }
    }
}
impl Editor {
    pub(super) fn focus_operation(&mut self, i: usize) {
        if self.doc.selected != Some(i) || self.nav.picks.is_some() {
            self.doc.selected = Some(i);
            self.plane = self.doc.parts[i].spec.plane;
            self.face = None;
            self.nav.reset_selection();
            self.texture = None;
        }
    }
    pub(super) fn edit_model(&mut self, i: usize, slot: Option<usize>, op: Op) {
        if !self.begin_edit() { return; }
        if let Some(link) = &op.array {
            if let Err(err) = self.edit_pattern(link.owner) {
                self.message = err.to_string();
            }
            return;
        }
        if let Some(owner) = op.owner() {
            if let Some((j, master)) = self
                .doc
                .parts
                .iter()
                .enumerate()
                .find(|(_, p)| p.spec.model_id == owner)
                && let Some(src) = master.spec.base.clone()
                && src.owner().is_none()
            {
                self.edit_model(j, None, src);
            } else {
                self.message = "Основа связанной операции потеряна".into();
            }
            return;
        }
        if op.key == "split_result" {
            if let Some((j, k, source)) = op.split_source(&self.doc) {
                self.edit_model(j, Some(k), source);
            } else {
                self.message = "У этой части нет доступного исходного разделения".into();
            }
            return;
        }
        self.cancel_model_tool();
        self.controls = Controls::default();
        self.focus_operation(i);
        self.message.clear();
        self.shell.hide_right = false;
        let mut panel = Panel::new(op, Target::Edit(i, slot), Some(i));
        panel.start_interaction(self);
        self.model_tool = Some(panel);
    }
    fn start_model(&mut self, k: &'static str, t: Target) {
        if !self.begin_edit() { return; }
        if k == "revolve" && let Target::Sketch(i) = t {
            self.begin_revolve(i);
            return;
        }
        self.last_action = Some(k);
        self.texture = None;
        self.cancel_model_tool();
        self.controls = Controls::default();
        let mut op = Op::new(k, self.face.as_ref());
        if k == "pipe" {
            op.args = json!({"section":"circle","diameter":30,"wall":7.5});
        }
        if let Some(s) = &mut op.derived
            && let Some(i) = self.doc.selected
            && let Some(p) = self.doc.parts.get(i)
            && let Ok(t) = Operand::new(p, Default::default())
        {
            s.inputs.push(t);
        }
        if let Target::Append(i) = t {
            op.attach(self, i);
            if k == "split_body" {
                let m = self.doc.parts[i].local();
                let (lo, hi) = m
                    .positions
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                        (a.min(p.z), b.max(p.z))
                    });
                op.args["offset"] = json!(linked::clean_default((lo + hi) * 0.5));
            }
        }
        self.shell.hide_right = false;
        let active = if let Target::Append(i) = t { Some(i) } else { self.doc.selected };
        let mut panel = Panel::new(op, t, active);
        panel.start_interaction(self);
        self.model_tool = Some(panel);
    }
    pub(super) fn repeat_model(&mut self) {
        let Some(k) = self.last_action else { return };
        if self.draft.is_some() {
            return;
        }
        match k {
            "press_pull" => self.press_pull(),
            "silhouette" => self.begin_silhouette(),
            "create_sketch" => self.choose_plane(),
            "extrude" => self.begin_pull(None),
            "revolve" => {
                let Some(i) = self
                    .last_sketch
                    .and_then(|id| self.doc.sketches.iter().position(|s| s.model_id == id))
                    .or_else(|| self.doc.sketches.len().checked_sub(1))
                else {
                    self.message = "Сначала завершите эскиз".into();
                    return;
                };
                self.start_model(k, Target::Sketch(i))
            }
            _ if k == "repair_step"
                || primitive(k)
                || derived::creates(k)
                || sections::creates(k) =>
            {
                self.start_model(k, Target::New)
            }
            _ => {
                let Some(i) = self.doc.selected.or_else(|| {
                    if matches!(k, "fillet" | "chamfer") {return None}
                    (0..self.doc.parts.len()).find(|&i| self.in_scene(i))
                }) else {
                    self.message = "Выберите видимое тело для операции".into();
                    return;
                };
                if matches!(k, "fillet" | "chamfer") {
                    self.controls = Controls::default();
                    self.begin_finish(k == "fillet");
                } else {
                    self.start_model(k, Target::Append(i))
                }
            }
        }
    }
    pub(super) fn revolve_sketch(&mut self) {
        if let Some(i) = self
            .last_sketch
            .and_then(|id| self.doc.sketches.iter().position(|s| s.model_id == id))
            .or_else(|| self.doc.sketches.len().checked_sub(1))
        {
            self.start_model("revolve", Target::Sketch(i));
        }
    }
    pub(super) fn model_menu(&mut self, ui: &mut Ui) {
        let items = |ui: &mut Ui| {
            ui.set_min_width(188.);
            ui.set_max_width(260.);
            let mut action = None;
            ui.menu_button("Вращение", |ui| {
                if self.doc.sketches.is_empty() {
                    ui.label("Сначала завершите эскиз");
                }
                for i in 0..self.doc.sketches.len() {
                    if ui.button(format!("Эскиз {}", i + 1)).clicked() {
                        action = Some(("revolve", Target::Sketch(i)));
                    }
                }
            });
            ui.separator();
            ui.menu_button("По телам", |ui| {
                if ui.button("Восстановить STEP").clicked() {
                    action = Some(("repair_step", Target::New));
                }
                for &(k, name) in derived::FORMS {
                    if ui.button(name).clicked() {
                        action = Some((k, Target::New));
                    }
                }
            });
            ui.menu_button("По эскизам", |ui| {
                for &(k, name) in sections::FORMS {
                    if ui.button(name).clicked() {
                        action = Some((k, Target::New));
                    }
                }
                if let Some(i) = self.doc.selected {
                    ui.separator();
                    for &(k, name) in sections::WALLS {
                        if ui.button(name).clicked() {
                            action = Some((k, Target::Append(i)));
                        }
                    }
                }
            });
            for &(k, name) in PRIMITIVES {
                if ui.button(name).clicked() {
                    action = Some((k, Target::New));
                }
            }
            ui.separator();
            if let Some(i) = self.doc.selected {
                ui.strong(self.doc.name(i));
                ui.menu_button("Связи и копирование", |ui| {
                    for (copy, title) in
                        [(true, "Независимая копия"), (false, "Снять историю тела")]
                    {
                        if ui.button(title).clicked() {
                            if let Err(e) = self.detach_body(i, copy) {
                                self.message = e.to_string();
                            }
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Изменить грань", |ui| {
                    for &(k, name) in MODIFY.iter().filter(|(k, _)| {
                        matches!(
                            *k,
                            "replace_face"
                                | "split_face"
                                | "dogbone"
                                | "transform_face"
                                | "dome"
                                | "draft"
                                | "offset_face"
                        )
                    }) {
                        if ui.button(name).clicked() {
                            action = Some((k, Target::Append(i)))
                        }
                    }
                });
                for &(k, name) in MODIFY {
                    if matches!(
                        k,
                        "replace_face"
                            | "split_face"
                            | "dogbone"
                            | "transform_face"
                            | "dome"
                            | "draft"
                            | "offset_face"
                    ) {
                        continue;
                    }
                    if ui.button(name).clicked() {
                        action = Some((k, Target::Append(i)))
                    }
                }
            } else {
                ui.small("Выберите тело для изменения");
            }
            if let Some((k, t)) = action {
                self.start_model(k, t);
                ui.close_menu();
            }
        };
        if ui.layout().main_dir().is_horizontal() {
            menu::menu_custom_button(
                ui,
                Button::new(RichText::new("Тела").strong().color(ui.colors().accent))
                    .min_size(vec2(66., 46.))
                    .fill(ui.colors().active),
                items,
            );
        } else {
            ui.menu_button("Тела", items);
        }
    }

    pub(super) fn model_panel(&mut self, ui: &mut Ui) {
        let Some(mut panel) = self.model_tool.take() else {
            return;
        };
        let title=if panel.key()=="snapshot" {"Исходное тело".to_owned()}else{panel.modify_title().to_string()};
        let mut form=settings::Form::begin(ui,panel.icon(),&title,!panel.error.is_empty());
        if form.reset {
            let silhouette = panel.is_silhouette();
            panel = Panel::new(panel.initial.0.clone(), panel.initial.1, panel.live.original.or(panel.active));
            panel.start_interaction(self);
            if silhouette { panel.start_silhouette(self); }
        }
        let commit = panel.take_accept(ui.ctx());
        let key = panel.op.key.clone();
        form.body(ui, ("model", &key), |ui| {
            if key=="press_pull" {panel.selection_fields(ui,self);}else{panel.settings(ui, self);}
        });
        panel.sync_placement(self);
        panel.refresh_interaction(self,ui.ctx());
        let enabled = panel.pipe_ready() && panel.interaction_ready();
        form.finish_or_repair(ui, enabled, &panel.error, !enabled && panel.missing.is_some());
        if form.apply && !enabled && let Some(issue)=panel.missing.clone() {
            self.show_binding(issue);
            self.model_tool=Some(panel);
            return;
        }
        if form.cancel {
            return;
        }
        if enabled && (commit || form.apply) {
            match panel.clone().apply(self) {
                Ok(()) => return,
                Err(e) => {
                    self.offer_binding(&*e);
                    panel.error = e.to_string();
                    ui.ctx().request_repaint();
                }
            }
        }
        self.model_tool = Some(panel);
    }
}
fn position_field(key: &str, v: &V) -> bool {
    v.is_array()
        && matches!(
            key,
            "corner"
                | "base"
                | "center"
                | "position"
                | "from"
                | "to"
                | "face"
                | "faces"
                | "vertices"
        )
}

impl Panel {
    fn icon(&self) -> &'static str {
        match self.op.key.as_str() {
            "dogbone" => "Drill",
            "revolve" | "coil" | "thread" => "Revol",
            "combine" | "bounding_solid" | "boundary_fill" => "Boxes",
            "split_body" | "split_face" => "Slice",
            "mirror" => "Mir",
            "move" | "transform_face" | "align" => "Move",
            "scale" => "Scale",
            "vertex_chamfer" => "Bev",
            "loft" | "sweep" | "pipe" => "Spline",
            "repair_step" => "File",
            "press_pull" | "offset_face" => "Ext",
            "rib" | "web" => "Rib",
            _ => "Box",
        }
    }

    fn result_ui(&mut self, ui: &mut Ui, e: &Editor) {
        let combine = self.op.key == "combine";
        let create =
            (primitive(&self.op.key) || sections::creates(&self.op.key)) && self.op.key != "cam";
        let editable = self.raw.is_none() && !matches!(self.target, Target::Edit(..));
        if combine || create && editable {
            let mut mode = self
                .op
                .args
                .get("operation")
                .and_then(V::as_str)
                .unwrap_or(if combine { "join" } else { "new" })
                .to_owned();
            let available = self.active.is_some_and(|i| i < e.doc.parts.len());
            settings::field(ui, "Операция", |ui| {
                let mut value = mode.as_str();
                let options = [
                    ("new", "Новое тело", true),
                    ("join", "Присоединить", available),
                    (
                        "cut",
                        if combine {
                            "Вычесть"
                        } else {
                            "Вырезать"
                        },
                        available,
                    ),
                    ("intersect", "Пересечь", available),
                ];
                settings::combo(
                    ui,
                    "operation",
                    &mut value,
                    &options[usize::from(combine)..],
                );
                if value != mode {
                    mode = value.to_owned();
                }
            });
            if combine || available {
                if !combine && let Some(i) = self.active {
                    self.target = if mode == "new" {
                        Target::New
                    } else {
                        Target::Append(i)
                    };
                }
                self.op.args["operation"] = json!(mode);
            }
        }
        if !matches!(self.target, Target::New | Target::Sketch(_))
            && let Some(i) = self.active
            && i < e.doc.parts.len()
        {
            settings::field(ui, "Тело", |ui| {
                ui.add(Label::new(e.doc.name(i)).truncate());
            });
        }
    }

    fn settings(&mut self, ui: &mut Ui, e: &Editor) {
        if self.key()=="snapshot" {
            ui.label("Положение исходной геометрии");
            for (key,label,unit) in [("_offset","Смещение"," мм"),("_rotation","Поворот","°")] {
                ui.separator();
                ui.label(label);
                let mut v:[f64;3]=serde_json::from_value(self.op.args[key].clone()).unwrap_or_default();
                for (x,a) in v.iter_mut().zip(["X","Y","Z"]) {
                    ui.horizontal(|ui|{
                        ui.label(a);
                        if ui.add(DragValue::new(x).speed(0.1).suffix(unit)).changed(){self.error.clear();}
                    });
                }
                if v!=[0.;3] || self.op.args.get(key).is_some(){self.op.args[key]=json!(v);}
            }
            return;
        }
        if self.pipe.is_some() {
            self.pipe_settings(ui, e);
            return;
        }
        let before = (self.op.clone(), self.raw.clone(), self.target);
        let guided = self.guided()
            || self.key() == "transform_face" && !matches!(self.target, Target::Edit(..));
        let has_position = self
            .op
            .args
            .as_object()
            .is_some_and(|a| a.iter().any(|(k, v)| position_field(k, v)));
        if self.raw.is_none()
            && !guided
            && (has_position
                || self.op.derived.is_some()
                || sections::uses_sketch(&self.op.key)
                || self.op.anchor.is_some())
            && settings::section(
                ui,
                if has_position {
                    "Положение"
                } else {
                    "Геометрия"
                },
                &mut self.folded[0],
            )
        {
            if self.active == e.doc.selected
                && let Some(i) = self.active
                && (e.current_hit().is_some() || e.face.is_some())
                && ["faces", "face", "position"]
                    .iter()
                    .any(|k| self.op.args.get(k).is_some())
                && ui.button("Взять выбранную грань").clicked()
            {
                self.op.attach(e, i);
                if let Target::Edit(_, Some(j)) = self.target
                    && let Some(anchor) = &mut self.op.anchor
                {
                    let mut before = e.doc.parts[i].spec.clone();
                    before.resume_at = Some(before.details[j].id);
                    anchor.predecessor = before.last_active();
                }
            }
            if self.op.anchor.is_some() && ui.small_button("Снять привязку к грани").clicked()
            {
                self.op.anchor = None;
            }

            self.inputs_ui(e, ui);
            self.section_ui(e, ui);
            if let Some(args) = self.op.args.as_object_mut() {
                for (k, v) in args {
                    if position_field(k, v) {
                        ui.push_id(k, |ui| input(ui, k, v));
                    }
                }
            }
        }
        self.selection_fields(ui,e);
        if settings::section(ui, "Параметры", &mut self.folded[1]) {
            self.parameters(ui, e);
            self.handles_ui(ui, e);
        }
        let result = settings::section(ui, "Результат", &mut self.folded[2]);
        if result {
            self.result_ui(ui, e);
        }
        if before != (self.op.clone(), self.raw.clone(), self.target)
            || self
                .preview
                .as_ref()
                .is_some_and(|(_, _, rev)| *rev != e.doc.revision)
        {
            self.preview = None;
            self.handles = None;
            self.error.clear();
        }
        if result {
            if !self.live.enabled && ui
                .add_sized(
                    [ui.available_width(), ui.spacing().interact_size.y],
                    Button::new("Предпросмотр"),
                )
                .clicked()
            {
                self.error.clear();
                self.preview = None;
                if let Err(err) = self.preview_body(e, ui.ctx()) {
                    self.error = err.to_string();
                }
            }
            if let Some((img, text, _)) = &self.preview {
                ui.label(text);
                let w = ui.available_width().min(315.);
                ui.image((img.id(), vec2(w, w * 320. / 580.)));
            }
            if self.raw.is_none()
                && !matches!(
                    self.op.key.as_str(),
                    "split_body" | "combine" | "repair_step"
                )
                && ui
                    .add(Button::new("▸ Дополнительные параметры…").frame(false))
                    .clicked()
            {
                self.raw = serde_json::to_string_pretty(&self.op.args).ok();
                self.folded[1] = false;
                self.preview = None;
                self.handles = None;
            }
        }
    }
    fn parameters(&mut self, ui: &mut Ui, e: &Editor) {
        if self.op.key == "repair_step" {
            ui.label("Путь к файлу STEP или STP с одним телом");
            if ui
                .add(TextEdit::singleline(&mut self.repair_file).desired_width(f32::INFINITY))
                .changed()
            {
                self.preview = None;
                self.error.clear();
            }
            ui.label("Восстановленная деталь добавится как независимое тело. Исходный файл сохранится без изменений.");
        }

        if self.op.key == "split_body" {
            if let Some(i) = self.active {
                self.op
                    .split_controls(ui, e, i, matches!(self.target, Target::Edit(..)));
                self.op.keep_controls(ui, e, i);
            }
        } else if self.op.key == "combine" {
            ui.checkbox(&mut self.live.keep, "Оставить инструменты видимыми")
                .on_hover_text("Для пересчёта операции исходные тела остаются в дереве.");
            for (i, p) in e.doc.parts.iter().enumerate() {
                if Some(i) == self.active {
                    continue;
                }
                let chosen = self.has_tool(p.spec.model_id);
                if ui.selectable_label(chosen, e.doc.name(i)).clicked()
                    && let Err(err) = self.toggle_tool(e,i)
                {
                    self.error=err.to_string();
                }
            }
        } else if let Some(raw) = &mut self.raw {
            ui.add(
                TextEdit::multiline(raw)
                    .desired_width(f32::INFINITY)
                    .code_editor()
                    .desired_rows(9),
            );
            cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
            if let Some(spec) = cmd::find_command(&format!("solid.{}", self.op.key)) {
                ui.small(spec.params);
            }
            if ui.button("К полям").clicked() {
                match serde_json::from_str::<V>(raw) {
                    Ok(v) if v.is_object() => {
                        self.op.args = v;
                        self.raw = None;
                        self.error.clear()
                    }
                    _ => self.error = "Нужен JSON-объект".into(),
                }
            }
        } else if self.modify_parameters(ui) {
            // Dedicated dimensions and selectors are kept in sync with the viewport.
        } else {
            if self.op.key == "thread" {
                ui.small("Задайте точку цилиндрической грани. Стандарт и обозначение — в дополнительных параметрах.");
            }
            if let V::Object(args) = &mut self.op.args {
                for (k, v) in args.iter_mut() {
                    if !position_field(k, v)
                        && k != "_placement"
                        && k != "bodies"
                        && k != "operation"
                        && k != "modeled"
                        && k != "path"
                        && k != "curves"
                        && k != "leave"
                        && !sections::option(ui, &self.op.key, k, v)
                    {
                        ui.push_id(k, |ui| input(ui, k, v));
                    }
                }
            }
        }
    }
}
fn input(ui: &mut Ui, k: &str, v: &mut V) {
    let name = match k {
        "top_x_min" => "Верх X мин.",
        "top_x_max" => "Верх X макс.",
        "top_z_min" => "Верх Z мин.",
        "top_z_max" => "Верх Z макс.",
        "gap" => "Зазор, мм",
        "patch_holes" => "Закрыть открытые контуры",
        "margin" => "Припуск, мм",
        "margins" => "По сторонам, мм",
        "cells" => "Точка внутри, мм",
        "count" => "Количество",
        "clearance" => "Зазор, мм",
        "edge_offset" => "От края, мм",
        "inverted" => "Обратить",
        "spacing" => "Шаг, мм",
        "tab_width" => "Ширина шипа, мм",
        "from" => "От точки",
        "to" => "До точки",
        "from_plane" => "Исходная плоскость",
        "to_plane" | "target" => "Целевая плоскость",
        "origin" => "Начало",
        "base_radius" => "Базовый радиус",
        "twist" => "Закручивание",
        "scale" => "Конечный масштаб",
        "wall" => "Толщина стенки",
        "size" => "Размер ячейки",
        "web" => "Перемычка",
        "through_all" => "Насквозь",
        "flip" => "Обратить",
        "orientation" => "Ориентация",
        "direction" => "Направление",
        "shape" => "Форма",
        "clip" => "Граница",
        "mode" => "Режим",
        "roller_radius" => "Радиус ролика",
        "stages" => "Участки",
        "law" => "Закон движения",
        "sweep_deg" => "Угол участка",
        "end_lift" => "Подъём",
        "radius" => "Радиус",
        "top_radius" => "Радиус сверху",
        "major" => "Большой радиус",
        "minor" => "Малый радиус",
        "center" => "Центр",
        "base" => "Основание",
        "corner" => "Угол",
        "length" => "Длина",
        "height" => "Высота",
        "width" => "Ширина",
        "angle" => "Угол",
        "axis" => "Ось",
        "diameter" => "Диаметр",
        "depth" => "Глубина",
        "position" => "Положение",
        "thickness" => "Толщина",
        "face" | "faces" => "Точка грани",
        "translate" => "Смещение",
        "distance" => "Расстояние",
        "neutral" => "Плоскость",
        "keep_name_at" => "Точка",
        "normal" => "Нормаль",
        "offset" => "Смещение",
        "factor" => "Коэффициент",
        "factors" => "Коэффициенты по осям",
        "pitch" => "Шаг",
        "turns" => "Витки",
        "section_size" => "Сечение",
        "plane" => "Плоскость",
        "combine" => "Объединить",
        "vertices" => "Вершина",
        _ => k,
    };
    if let V::Object(obj) = v {
        ui.small(name);
        for (k, v) in obj {
            input(ui, k, v);
        }
    } else if let V::Array(a) = v {
        if a.is_empty() {
            ui.small("Замкнутая полость без удаления грани");
        } else if a[0].is_array() || a[0].is_object() {
            for p in a {
                input(ui, k, p);
            }
        } else {
            ui.label(name);
            for (row, entries) in a.chunks_mut(3).enumerate() {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() / entries.len() as f32 - 27.).clamp(28., 95.);
                    for (i, p) in entries.iter_mut().enumerate() {
                        ui.small(["X", "Y", "Z"].get(3 * row + i).copied().unwrap_or(""));
                        field(ui, p, width);
                    }
                });
            }
        }
    } else if let V::Bool(b) = v {
        ui.checkbox(b, name);
    } else if k == "axis" || k == "neutral" || k == "plane" {
        settings::field(ui, name, |ui| {
            let choices: &[&str] = if k == "axis" {
                &["x", "y", "X", "Y", "Z"]
            } else {
                &["XY", "XZ", "YZ"]
            };
            ComboBox::from_id_salt(k)
                .width(ui.available_width())
                .selected_text(v.as_str().unwrap_or("Выбрать"))
                .show_ui(ui, |ui| {
                    for &option in choices {
                        ui.selectable_value(v, json!(option), option);
                    }
                });
        });
    } else {
        settings::field(ui, name.trim_end_matches(", мм"), |ui| {
            if let Some(mut n) = v.as_f64() {
                let (unit, step) = match k {
                    "angle" | "twist" | "sweep_deg" => ("°", 0.5),
                    "turns" | "count" => ("", 1.),
                    "scale" | "factor" | "strength" => ("", 0.1),
                    _ => ("мм", 1.),
                };
                let original = n;
                settings::measure(
                    ui,
                    ui.max_rect(),
                    &mut n,
                    false,
                    unit,
                    step,
                    f64::MIN..=f64::MAX,
                );
                if n != original {
                    *v = if n.fract() == 0. && n.abs() < i64::MAX as f64 {
                        json!(n as i64)
                    } else {
                        json!(n)
                    };
                }
            } else {
                field(ui, v, ui.available_width() - 12.);
            }
        });
    }
}
fn field(ui: &mut Ui, v: &mut V, w: f32) {
    let mut t = v
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| v.to_string());
    let r = ui.add(
        TextEdit::singleline(&mut t)
            .desired_width(w)
            .min_size(vec2(0., ui.spacing().interact_size.y))
            .vertical_align(Align::Center),
    );
    if r.changed() || r.lost_focus() {
        *v = if r.lost_focus()
            && let Ok(n) = t.trim().replace(',', ".").parse::<f64>()
            && n.is_finite()
        {
            if v.as_f64() == Some(n) {
                return;
            }
            json!(n)
        } else {
            json!(t)
        };
    }
}
pub(in crate::editor) use linked::{Anchor as Link, SavedSurface};
impl Op {
    pub(in crate::editor) fn recordable(&self) -> bool {
        self.tool.is_none()
            && (primitive(&self.key) || stored_modifier(&self.key))
            && !matches!(self.key.as_str(), "split_body" | "combine")
    }
    pub(in crate::editor) fn recorded(
        command: &str,
        args: V,
        anchor: Option<Link>,
        delta: [f64; 3],
    ) -> Result<Self> {
        let key = command
            .strip_prefix("solid.")
            .ok_or("Ожидалась операция solid")?
            .to_owned();
        let mut op = Self {
            key,
            args,
            anchor,
            array: None,
            tool: None,
            chain: None,
            sections: vec![],
            derived: None,
        };
        if !op.recordable()
            || !op.args.is_object()
            || atelier::unsafe_input(&op.args)
            || op.args.to_string().len() > 65536
        {
            return Err(
                "Операция не поддерживает перенос или содержит недопустимые параметры".into(),
            );
        }
        if delta != [0.; 3] {
            let translate = |q: &mut V| -> Result<()> {
                let p: [f64; 3] = serde_json::from_value(q.clone())
                    .map_err(|_| "Для смещения нужны числовые координаты")?;
                let moved: [f64; 3] = std::array::from_fn(|i| p[i] + delta[i]);
                *q = json!(moved);
                Ok(())
            };
            let mut done = false;
            for k in ["face", "position", "corner", "base", "center", "from", "to"] {
                if let Some(v) = op.args.get_mut(k) {
                    translate(v)?;
                    done = true;
                }
            }
            for k in ["faces", "vertices"] {
                if let Some(items) = op.args.get_mut(k).and_then(|v| v.as_array_mut()) {
                    for v in items {
                        translate(v)?;
                        done = true;
                    }
                }
            }
            if !done {
                return Err("У операции нет опорной точки. Укажите нулевое смещение".into());
            }
        }
        Ok(op)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base(k: &str) -> Profile {
        Profile {
            base: Some(Op::new(k, None)),
            ..Default::default()
        }
    }
    fn detail(k: &str, args: V) -> Detail {
        Detail {
            id: 0,
            disabled: false,
            expressions: Default::default(),
            after: 0,
            kind: Kind::Model(Op {
                key: k.into(),
                args,
                tool: None,
                chain: None,
                sections: vec![],
                derived: None,
                array: None,
                anchor: None,
            }),
        }
    }
    #[test]
    fn solids() {
        for &(k, _) in PRIMITIVES {
            let p = base(k).make().unwrap_or_else(|e| panic!("{k}: {e}"));
            assert!(p.volume > 0.);
            if k == "box" {
                assert!((p.volume - 8000.).abs() < 1e-5)
            }
        }
    }
    #[test]
    fn drill_shell() {
        for (k, v, expect) in [
            (
                "hole",
                json!({"position":[20,10,10],"diameter":6}),
                8000. - 90. * std::f64::consts::PI,
            ),
            (
                "shell",
                json!({"faces":[[20,10,10]],"thickness":2}),
                8000. - 36. * 16. * 8.,
            ),
            ("scale", json!({"bodies":["Base"],"factor":2}), 64000.),
            (
                "cylinder",
                json!({"radius":3,"base":[20,10,-1],"height":12,"operation":"cut"}),
                8000. - 90. * std::f64::consts::PI,
            ),
        ] {
            let mut p = base("box");
            p.details.push(detail(k, v));
            let out = p.make().unwrap_or_else(|e| panic!("{k}: {e}"));
            assert!(
                (out.volume - expect).abs() < 0.0001,
                "{k}: {} vs {expect}",
                out.volume
            );
        }
    }
    fn editor() -> Editor {
        Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()))
    }
    #[test]
    fn model_unchanged_edit_preserves_history_and_localized_pipe_error() -> Result<()> {
        let mut e = editor();
        e.doc = File::load(&home::sample_path("view3d-pipe-result.sldrcad"))?;
        let initial = e.doc.bytes()?;
        let revision = e.doc.revision;
        let mut op = e.doc.parts[0].spec.base.clone().unwrap();
        Panel::new(op.clone(), Target::Edit(0, None), Some(0)).apply(&mut e)?;
        assert_eq!(e.doc.revision, revision);
        op.args["wall"] = json!(3.);
        let err = Panel::new(op, Target::Edit(0, None), Some(0))
            .apply(&mut e)
            .unwrap_err();
        assert!(err.to_string().contains("меньше радиуса"), "{err}");
        assert_eq!(initial, e.doc.bytes()?);
        Ok(())
    }
    #[test]
    fn linked_boolean_history() {
        let mut e = editor();
        for x in [0, 20] {
            let mut op = Op::new("box", None);
            op.args["corner"] = json!([x, 0, 0]);
            Panel::new(op, Target::New, None).apply(&mut e).unwrap();
        }
        let mut combine = Op::new("combine", None);
        combine.tool = Some(Operand::new(&e.doc.parts[1], Default::default()).unwrap());
        combine.args["operation"] = json!("cut");
        Panel::new(combine, Target::Append(0), Some(0))
            .apply(&mut e)
            .unwrap();
        assert!((e.doc.parts[0].volume - 4000.).abs() < 1e-5);
        let mut op = Op::new("box", None);
        op.args["corner"] = json!([10, 0, 0]);
        Panel::new(op, Target::Edit(1, None), Some(1))
            .apply(&mut e)
            .unwrap();
        assert!((e.doc.parts[0].volume - 2000.).abs() < 1e-5);
        let mut cyclic = Op::new("combine", None);
        cyclic.tool = Some(Operand::new(&e.doc.parts[0], Default::default()).unwrap());
        assert!(
            Panel::new(cyclic, Target::Append(1), Some(1))
                .apply(&mut e)
                .is_err()
        );
        assert!((e.doc.parts[0].volume - 2000.).abs() < 1e-5);
        e.travel(false);
        assert!((e.doc.parts[0].volume - 4000.).abs() < 1e-5);
        e.travel(true);
        let doc = File::restore(serde_json::from_slice(&e.doc.bytes().unwrap()).unwrap()).unwrap();
        assert!((doc.parts[0].volume - 2000.).abs() < 1e-5);
    }
    #[test]
    fn parameter_grid_keeps_readable_names_and_controls_at_all_scales() {
        use eframe::egui;
        for scale in [1., 1.5, 2.] {
            let ctx = Context::default();
            let mut e = editor();
            let sample: V =
                serde_json::from_str(include_str!("../../../../examples/view3d-multi.sldrcad"))
                    .unwrap();
            e.parameter_panel = Some(serde_json::from_value(sample["variables"].clone()).unwrap());
            for frame in 0..4 {
                let mut input = egui::RawInput::default();
                input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 750.)));
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                input.time = Some(frame as f64 / 4.);
                let out = ctx.run(input, |ctx| e.parameter_window(ctx));
                if frame == 3 {
                    for label in ["Выше", "Ниже", "Height3", "Height3 / 2"] {
                        assert!(
                            out.shapes.iter().any(|clip| {
                                let egui::Shape::Text(t) = &clip.shape else {
                                    return false;
                                };
                                t.galley.text() == label
                                    && clip
                                        .clip_rect
                                        .expand(1.)
                                        .contains_rect(Rect::from_min_size(t.pos, t.galley.size()))
                            }),
                            "{scale}: {label}"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn named_plane_piece_rejects_ambiguous_points_and_retains_identity() {
        let mut e = with_box();
        let initial = e.doc.bytes().unwrap();
        let mut op = Op::new("split_body", None);
        op.args = json!({"plane":"XY","offset":2,"cuts":3,"pitch":2});
        for p in [
            json!([3, 5, 4]),
            json!([6, 40, 5]),
            json!([1, 2]),
            json!(null),
        ] {
            op.args["keep_name_at"] = p;
            assert!(e.split_selected(0, op.clone()).is_err());
            assert_eq!(initial, e.doc.bytes().unwrap());
        }
        let id = e.doc.parts[0].spec.model_id;
        op.args["keep_name_at"] = json!([3, 5, 10]);
        e.split_selected(0, op.clone()).unwrap();
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/19");
        reopen(&mut e);
        let levels = |e: &Editor| {
            e.doc
                .parts
                .iter()
                .map(|p| p.local_box.unwrap().0[2].round() as i32)
                .collect::<Vec<_>>()
        };
        assert_eq!(levels(&e), [6, 0, 2, 4]);
        assert_eq!(id, e.doc.parts[0].spec.model_id);
        op.args["keep_name_at"] = json!([0, 5, 3]);
        Panel::new(op, Target::Edit(0, Some(0)), Some(0))
            .apply(&mut e)
            .unwrap();
        assert_eq!(levels(&e), [2, 0, 4, 6]);
        e.travel(false);
        assert_eq!(levels(&e), [6, 0, 2, 4]);
        e.travel(true);
        assert_eq!(levels(&e), [2, 0, 4, 6]);
    }
    #[test]
    fn named_chain_three_regions_follow_sketch() {
        let mut e = with_box();
        let book = |x: i32| {
            serde_json::from_value(
                json!({"ops":[["line",{"points":[[5,-3],[5,26],[x,26],[x,-3]]}]]}),
            )
            .unwrap()
        };
        e.doc.sketches.push(Profile {
            book: Some(book(17)),
            model_id: 2,
            ..Default::default()
        });
        let mut op = Op::new("split_body", None);
        op.set_chain(&e.doc.sketches[0], Default::default())
            .unwrap();
        let original = e.doc.bytes().unwrap();
        for p in [[5, 10, 5], [42, 10, 3]] {
            op.args["keep_name_at"] = json!(p);
            assert!(e.split_selected(0, op.clone()).is_err());
            assert_eq!(e.doc.bytes().unwrap(), original);
        }
        op.args["keep_name_at"] = json!([39, 10, 10]);
        e.split_selected(0, op).unwrap();
        let check = |doc: &Document, x: i32| {
            assert_eq!(doc.parts.len(), 3);
            let mut volumes = doc
                .parts
                .iter()
                .map(|p| p.volume.round() as i32)
                .collect::<Vec<_>>();
            assert_eq!(volumes[0], (40 - x) * 200);
            volumes.sort();
            assert_eq!(volumes, [1000, (x - 5) * 200, (40 - x) * 200]);
        };
        check(&e.doc, 17);
        reopen(&mut e);
        check(&e.doc, 17);
        let mut corrupt = serde_json::from_slice::<V>(&e.doc.bytes().unwrap()).unwrap();
        corrupt["profiles"][2]["base"]["args"]["piece"] = json!(1);
        assert!(File::restore(serde_json::from_value(corrupt).unwrap()).is_err());
        e.doc.sketches[0].book = Some(book(21));
        e.doc.solve().unwrap();
        check(&e.doc, 21);
        e.roll_body(0, 0).unwrap();
        assert_eq!(e.doc.deferred.len(), 2);
        e.rebuild_scene(Some(true)).unwrap();
        check(&e.doc, 21);
        let mut trial = e.doc.clone();
        trial.sketches[0].book = Some(book(44));
        assert!(trial.solve().is_err());
    }
    #[test]
    fn named_cutter_outside_and_on_seam() {
        let mut e = with_box();
        let mut cyl = Op::new("cylinder", None);
        cyl.args = json!({"radius":4,"height":20,"base":[20,10,-5]});
        Panel::new(cyl, Target::New, None).apply(&mut e).unwrap();
        let src = &e.doc.parts[1];
        let face = src
            .pick_geometry()
            .unwrap()
            .face_at_point([24., 10., 5.].into())
            .unwrap()
            .unwrap();
        let mut op = Op::new("split_body", None);
        op.set_cutter(src, Default::default(), face).unwrap();
        op.args["keep_name_at"] = json!([24, 10, 5]);
        assert!(e.split_selected(0, op.clone()).is_err());
        op.args["keep_name_at"] = json!([1, 10, 5]);
        e.split_selected(0, op).unwrap();
        reopen(&mut e);
        assert!(e.doc.parts[0].volume > 7400.);
        assert!((e.doc.parts[2].volume - 160. * std::f64::consts::PI).abs() < 1e-4);
    }
    #[test]
    fn sketch_chain_split_and_rebuild() {
        let line = |x| {
            serde_json::from_value(
                json!({"ops":[["line",{"points":[[x,4],[x,16]],"connect":false}]]}),
            )
            .unwrap()
        };
        for plane in 0..=2 {
            let mut e = editor();
            Panel::new(Op::new("box", None), Target::New, None)
                .apply(&mut e)
                .unwrap();
            e.doc.sketches.push(Profile {
                book: Some(line(5)),
                model_id: 2,
                plane,
                ..Default::default()
            });
            let mut op = Op::new("split_body", None);
            op.set_chain(&e.doc.sketches[0], Default::default())
                .unwrap();
            let original = e.doc.bytes().unwrap();
            let mut short = op.clone();
            short.args["extend"] = json!(false);
            assert!(e.split_selected(0, short).is_err());
            assert_eq!(original, e.doc.bytes().unwrap());
            e.split_selected(0, op).unwrap();
            assert!(e.doc.parts[0].spec.uses_sketch(2));
            assert_eq!(e.doc.file_format(), "solidarcad.sketch/17");
            let check = |doc: &Document, x: f64| {
                assert_eq!(doc.parts.len(), 2);
                let mut v = doc.parts.iter().map(|p| p.volume).collect::<Vec<_>>();
                v.sort_by(f64::total_cmp);
                let want = x * if plane == 2 { 400. } else { 200. };
                assert!(
                    (v[0] - want).abs() < 1e-4 && (v[1] - 8000. + want).abs() < 1e-4,
                    "{v:?}"
                );
            };
            check(&e.doc, 5.);
            e.doc.sketches[0].book = Some(line(8));
            e.doc.solve().unwrap();
            check(&e.doc, 8.);
            let mut doc =
                File::restore(serde_json::from_slice(&e.doc.bytes().unwrap()).unwrap()).unwrap();
            check(&doc, 8.);
            doc.sketches.clear();
            assert!(doc.solve().is_err());
            e.travel(false);
            assert_eq!(e.doc.parts.len(), 1);
            e.travel(true);
            check(&e.doc, 8.);
        }
    }
    #[test]
    fn sketch_chain_segments_and_circle() {
        for (ops, expect) in [
            (
                json!([["line",{"points":[[5,-2],[5,10],[15,20],[15,25]]}]]),
                1500.,
            ),
            (
                json!([["circle.center",{"center":[20,10],"radius":4}]]),
                160. * std::f64::consts::PI,
            ),
        ] {
            let mut e = editor();
            Panel::new(Op::new("box", None), Target::New, None)
                .apply(&mut e)
                .unwrap();
            e.doc.sketches.push(Profile {
                book: Some(serde_json::from_value(json!({"ops":ops})).unwrap()),
                model_id: 2,
                ..Default::default()
            });
            let mut op = Op::new("split_body", None);
            op.set_chain(&e.doc.sketches[0], Default::default())
                .unwrap();
            let mut invalid = op.clone();
            invalid.args["curves"] = json!(["missing"]);
            assert!(e.split_selected(0, invalid).is_err());
            e.split_selected(0, op).unwrap();
            let a = e.doc.parts[0].volume;
            let b = e.doc.parts[1].volume;
            assert!((a.min(b) - expect).abs() < 1e-4, "{a}, {b}");
        }
    }
    #[test]
    fn revolve_follows_source() {
        let book = |r| {
            serde_json::from_value(
                json!({"ops":[["rectangle.two_point",{"p0":[0,5],"p1":[20,r],"connect":false}]]}),
            )
            .unwrap()
        };
        for plane in 0..3 {
            let mut e = editor();
            e.doc.sketches.push(Profile {
                book: Some(book(10)),
                model_id: 1,
                plane,
                ..Default::default()
            });
            Panel::new(Op::new("revolve", None), Target::Sketch(0), None)
                .apply(&mut e)
                .unwrap();
            assert!((e.doc.parts[0].volume - 1500. * std::f64::consts::PI).abs() < 1e-4);
            e.doc.sketches[0].book = Some(book(15));
            e.doc.solve().unwrap();
            let doc =
                File::restore(serde_json::from_slice(&e.doc.bytes().unwrap()).unwrap()).unwrap();
            assert!((doc.parts[0].volume - 4000. * std::f64::consts::PI).abs() < 1e-4);
        }
    }
    #[test]
    fn face_features() {
        for (k, v) in [
            ("press_pull", json!({"face":[20,10,10],"distance":2})),
            ("offset_face", json!({"faces":[[20,10,10]],"distance":2})),
            ("move", json!({"bodies":["Base"],"translate":[10,0,0]})),
            (
                "draft",
                json!({"faces":[[40,10,5]],"neutral":"XY","angle":3}),
            ),
            ("vertex_chamfer", json!({"vertices":[[0,0,0]],"distance":1})),
            (
                "transform_face",
                json!({"face":[20,10,10],"translate":[0,0,2]}),
            ),
            (
                "mirror",
                json!({"bodies":["Base"],"plane":"YZ","combine":true}),
            ),
            ("dome", json!({"face":[0,0,20],"height":4})),
        ] {
            let mut p = base(if k == "dome" { "cylinder" } else { "box" });
            p.details.push(detail(k, v));
            let out = p.make().unwrap_or_else(|e| panic!("{k}: {e}"));
            if k == "move" {
                assert!(out.mesh.positions.iter().all(|q| q.x > 9.99));
            } else if k == "dome" {
                assert!(out.volume > 2000. * std::f64::consts::PI);
            } else {
                assert!((out.volume - 8000.).abs() > 0.0001, "{k}");
            }
        }
    }
    #[test]
    fn repeat_restarts_defaults_and_switches_panels() {
        let mut e = editor();
        e.start_model("box", Target::New);
        let mut panel = e.model_tool.take().unwrap();
        panel.op.args["width"] = json!(30);
        panel.live.placement.use_coordinates();
        panel.sync_placement(&e);
        panel.apply(&mut e).unwrap();
        e.repeat_model();
        assert_eq!(e.model_tool.as_ref().unwrap().op.args["width"], 20);
        e.edit_model(0, None, Op::new("box", None));
        e.begin_finish(false);
        assert!(e.model_tool.is_none() && e.controls.picking());
        e.controls.picked = vec![2];
        e.repeat_model();
        assert!(e.controls.picking() && e.controls.picked.is_empty());
        e.start_model("split_body", Target::Append(0));
        assert!(!e.controls.picking());
        e.choose_plane();
        e.begin_finish(true);
        assert!(e.model_tool.is_none() && !e.picking_plane && e.controls.picking());
        assert_eq!(e.doc.parts.len(), 1);
    }
    #[test]
    fn variable_rebuild() {
        let mut e = editor();
        let variable = |name: &str, value: &str| {
            serde_json::from_value(json!({"name":name,"id":1,"unit":"mm","expression":value}))
                .unwrap()
        };
        e.doc.variables = vec![variable("Width3", "20")];
        let mut op = Op::new("box", None);
        op.args["width"] = json!("Width3");
        Panel::new(op, Target::New, None).apply(&mut e).unwrap();
        assert!((e.doc.parts[0].volume - 8000.).abs() < 1e-5);
        let sweep = e
            .doc
            .parameter_report(
                "inspect.parameter_sweep",
                &json!({"parameter":"Width3","values":[5,0,"25 mm"]}),
            )
            .unwrap();
        assert_eq!(sweep["summary"]["failed"], 1);
        assert_eq!(
            sweep["results"][0]["result"]["volume_mm3"]
                .as_f64()
                .unwrap()
                .round(),
            2000.
        );
        let variants = e
            .doc
            .parameter_report(
                "inspect.parameter_variants",
                &json!({"variants":[{"name":"test","set":{"Width3":25}}]}),
            )
            .unwrap();
        assert_eq!(
            variants["results"][0]["result"]["volume_mm3"]
                .as_f64()
                .unwrap()
                .round(),
            10000.
        );
        assert!((e.doc.parts[0].volume - 8000.).abs() < 1e-5);
        assert!(
            e.doc
                .parameter_report(
                    "inspect.parameter_sweep",
                    &json!({"parameter":"Width3","from":1,"to":20,"steps":200})
                )
                .is_err()
        );
        let d = e.doc.reparameterize(vec![variable("Size3", "25")]).unwrap();
        assert!((d.parts[0].volume - 10000.).abs() < 1e-5);
        assert!(d.reparameterize(vec![variable("Size3", "0")]).is_err());
    }
    #[test]
    fn reject() {
        let mut p = base("box");
        p.base.as_mut().unwrap().args = json!({"file":"x"});
        assert!(p.make().is_err());
        p.base.as_mut().unwrap().key = "io.open".into();
        p.base.as_mut().unwrap().args = json!({});
        assert!(p.make().is_err());
    }

    fn reopen(e: &mut Editor) {
        e.doc = File::restore(serde_json::from_slice(&e.doc.bytes().unwrap()).unwrap()).unwrap();
    }
    #[test]
    fn new_body_joins_only_the_deepest_folder_spanning_its_insertion_slot() -> Result<()> {
        for (pos, parent) in [None, None, Some("1"), Some("1"), Some("2"), None]
            .into_iter()
            .enumerate()
        {
            let mut e = editor();
            e.doc = File::load(&home::sample_path("view3d-folders.sldrcad"))?.build_at(pos)?;
            let baseline = e.doc.bytes()?;
            let id = e.doc.next_id();
            Panel::new(Op::new("box", None), Target::New, None).apply(&mut e)?;
            assert_eq!(
                e.doc.build_range(),
                (Some(pos + 1), 6),
                "{pos} {}",
                e.message
            );
            assert_eq!(e.undo.len(), 1);
            let bytes = e.doc.bytes()?;
            let data: serde_json::Value = serde_json::from_slice(&bytes)?;
            let groups = data["views"]["build"]["folders"].as_object().unwrap();
            let entry = serde_json::json!({"Base":id});
            for (key, f) in groups {
                assert_eq!(
                    f["entries"].as_array().unwrap().contains(&entry),
                    Some(key.as_str()) == parent,
                    "{pos} {key}"
                );
            }
            if let Some(dir) = std::env::var_os("INSERT_EXAMPLE") {
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("view3d-insert-{pos}.sldrcad")),
                    &bytes,
                )?;
            }
            let opened = File::restore(serde_json::from_slice(&bytes)?)?;
            assert_eq!(opened.build_range(), (Some(pos + 1), 6));
            let complete = opened.build_at(6)?;
            assert_eq!(complete.parts.len(), 5);
            assert!(complete.build_at(0)?.parts.is_empty());
            e.travel(false);
            assert_eq!(e.doc.bytes()?, baseline);
            e.travel(true);
            assert_eq!(e.doc.bytes()?, bytes);
        }
        Ok(())
    }
    fn with_box() -> Editor {
        let mut e = editor();
        Panel::new(Op::new("box", None), Target::New, None)
            .apply(&mut e)
            .unwrap();
        e
    }
    #[test]
    fn sequence_interleaves_assembly_undo_insert_and_reopen() {
        let mut e = with_box();
        Panel::new(Op::new("box", None), Target::New, None)
            .apply(&mut e)
            .unwrap();
        let a = e.doc.parts[0].spec.model_id;
        let b = e.doc.parts[1].spec.model_id;
        let scale = |e: &mut Editor, i: usize| {
            Panel::new(Op::new("scale", None), Target::Append(i), Some(i))
                .apply(e)
                .unwrap();
        };
        let base = e.doc.parts[0].volume;
        for i in [1, 0, 1, 0] {
            scale(&mut e, i);
        }
        assert_eq!(e.doc.views.sequence, [[b, 1], [a, 1], [b, 2], [a, 2]]);
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/16");
        let volumes = |e: &Editor| [e.doc.parts[0].volume, e.doc.parts[1].volume];
        let full = volumes(&e);
        let mut d = e.doc.clone();
        d.reorder_parts(&[1, 0]).unwrap();
        e.change(d);
        e.roll_sequence(1).unwrap();
        let single = e.doc.parts[0].volume;
        assert_ne!(base, single);
        assert_eq!(volumes(&e), [single, base]);
        reopen(&mut e);
        assert_eq!(volumes(&e), [single, base]);
        e.roll_sequence(3).unwrap();
        assert_eq!(volumes(&e), [full[1], single]);
        e.travel(false);
        assert_eq!(volumes(&e), [single, base]);
        e.travel(true);
        assert_eq!(volumes(&e), [full[1], single]);
        e.roll_sequence(1).unwrap();
        scale(&mut e, 0);
        assert_eq!(
            e.doc.views.sequence,
            [[b, 1], [b, 3], [a, 1], [b, 2], [a, 2]]
        );
        assert_eq!(volumes(&e), [full[1], base]);
        reopen(&mut e);
        assert!(e.roll_sequence(6).is_err());
        assert_eq!(volumes(&e), [full[1], base]);
        e.roll_sequence(0).unwrap();
        assert_eq!(volumes(&e), [base, base]);
        e.roll_sequence(5).unwrap();
        assert_eq!(e.doc.parts[1].volume, full[0]);
        let mut file: File = serde_json::from_slice(&e.doc.bytes().unwrap()).unwrap();
        file.views.sequence[1] = file.views.sequence[0];
        assert!(File::restore(file).is_err());
    }
    #[test]
    fn feature_cursor_reopen_insert_delete_and_undo() {
        let mut e = with_box();
        for _ in 0..2 {
            Panel::new(Op::new("scale", None), Target::Append(0), Some(0))
                .apply(&mut e)
                .unwrap();
        }
        let full = e.doc.parts[0].volume;
        let id = e.doc.parts[0].spec.details[1].id;
        e.roll_body(0, 1).unwrap();
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/13");
        reopen(&mut e);
        assert_eq!(e.doc.parts[0].spec.resume_at, Some(id));
        assert!((e.doc.parts[0].volume - 27000.).abs() < 1e-4);
        Panel::new(Op::new("move", None), Target::Append(0), Some(0))
            .apply(&mut e)
            .unwrap();
        let p = &e.doc.parts[0].spec;
        assert_eq!(p.details[2].id, id);
        assert_eq!(p.active_counts().unwrap(), (0, 2));
        e.roll_body(0, 3).unwrap();
        assert!((e.doc.parts[0].volume - full).abs() < 1e-4);
        e.travel(false);
        assert_eq!(e.doc.parts[0].spec.resume_at, Some(id));
        e.detail_action(0, 2, true).unwrap();
        assert!(e.doc.parts[0].spec.resume_at.is_none());
        assert!(e.roll_body(0, 9).is_err());
        let mut p = e.doc.parts[0].spec.clone();
        p.resume_at = Some(99999);
        assert!(p.make().is_err());
    }
    #[test]
    fn anchored_hole_changes_height_and_refuses_missing_support() {
        let mut e = with_box();
        e.camera = e.camera.turned(0., 0.);
        let r = Rect::from_min_size(Pos2::ZERO, vec2(620., 410.));
        let h = e.hits_at(r, r.center()).unwrap()[0];
        e.select_hit(h);
        let mut op = Op::recorded(
            "solid.hole", json!({"position":[0,0,0],"diameter":6}), None, [0.;3]
        ).unwrap();
        op.attach(&e, 0);
        assert!(op.anchor.is_some());
        assert!(op.requires_v22());
        let mut bad = serde_json::to_value(&op).unwrap();
        bad["anchor"]["witness"][0] = json!(9000.);
        let bad: Op = serde_json::from_value(bad).unwrap();
        assert!(
            Panel::new(bad, Target::Append(0), Some(0))
                .apply(&mut e)
                .is_err()
        );
        assert!(e.doc.parts[0].spec.details.is_empty());
        Panel::new(op, Target::Append(0), Some(0))
            .apply(&mut e)
            .unwrap();
        let mut p = e.doc.parts[0].spec.clone();
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/22");
        p.base.as_mut().unwrap().args["height"] = json!(21);
        e.replace_part(0, p.clone()).unwrap();
        reopen(&mut e);
        let expected = (800. - 9. * std::f64::consts::PI) * 21.;
        assert!((e.doc.parts[0].volume - expected).abs() < 1e-5);
        p.base.as_mut().unwrap().args["length"] = json!(5);
        assert!(e.replace_part(0, p).is_err());
        assert!((e.doc.parts[0].volume - expected).abs() < 1e-5);
        assert!(e.hits_at(r, r.center()).unwrap().is_empty());
    }

    #[test]
    fn paused_middle_component_keeps_mates_and_later_insertions() {
        let mut e = with_box();
        e.split_selected(0, Op::new("split_body", None)).unwrap();
        for _ in 0..3 {
            Panel::new(Op::new("box", None), Target::New, None)
                .apply(&mut e)
                .unwrap();
        }
        let mate = |e: &mut Editor, owner: usize, target: usize| {
            let mut s = e.doc.parts[owner].spec.clone();
            s.component.mates.push(
                serde_json::from_value(
                    json!({"target":target,"a":0,"b":0,"value":0.0,"kind":"Rigid","flip":false}),
                )
                .unwrap(),
            );
            e.replace_part(owner, s).unwrap();
        };
        mate(&mut e, 3, 2);
        mate(&mut e, 4, 1);
        e.doc.hidden.push(2);
        let ids = |e: &Editor| {
            e.doc
                .parts
                .iter()
                .map(|p| p.spec.model_id)
                .collect::<Vec<_>>()
        };
        let mut initial = ids(&e);
        e.roll_body(0, 0).unwrap();
        assert_eq!(ids(&e), vec![initial[0], initial[2], initial[3]]);
        assert_eq!(e.doc.deferred.len(), 2);
        assert_eq!(e.doc.parts[2].spec.component.mates[0].target, 1);
        assert_eq!(e.doc.hidden, vec![1]);
        // These bases were created after the split. Preserving that order
        // requires v27. The same document without that chronology is v15.
        let saved_order = e.doc.build_range();
        let mut legacy = e.doc.clone();
        legacy.views.build = Default::default();
        assert_eq!(legacy.file_format(), "solidarcad.sketch/15");
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/27");
        reopen(&mut e);
        assert_eq!(e.doc.build_range(), saved_order);
        assert_eq!(e.doc.build_at(2).unwrap().parts.len(), 2);
        let id = e.doc.next_id();
        Panel::new(Op::new("box", None), Target::New, None)
            .apply(&mut e)
            .unwrap();
        initial.push(id);
        reopen(&mut e);
        e.rebuild_scene(Some(true)).unwrap();
        assert_eq!(ids(&e), initial);
        assert_eq!(e.doc.hidden, vec![2]);
        assert_eq!(e.doc.parts[3].spec.component.mates[0].target, 2);
        assert_eq!(e.doc.parts[4].spec.component.mates[0].target, 1);
        assert!(e.doc.views.paused_order.is_empty());
        e.travel(false);
        assert_eq!(e.doc.deferred.len(), 2);
        e.travel(true);
        assert_eq!(ids(&e), initial);
    }
    #[test]
    fn split_default_removes_only_roundoff() {
        assert_eq!(linked::clean_default(14.000000000000002), 14.);
        assert_eq!(linked::clean_default(-0.10000000000000002), -0.1);
        assert_eq!(linked::clean_default(14.000000000123), 14.000000000123);
    }

    #[test]
    fn split_by_other_cylinder_follows_changes_and_reopens() {
        let mut e = with_box();
        let mut cyl = Op::new("cylinder", None);
        cyl.args = json!({"radius":4,"height":20,"base":[20,10,-5]});
        Panel::new(cyl.clone(), Target::New, None)
            .apply(&mut e)
            .unwrap();
        let source = &e.doc.parts[1];
        let id = source
            .pick_geometry()
            .unwrap()
            .face_at_point([24., 10., 5.].into())
            .unwrap()
            .unwrap();
        let mut cut = Op::new("split_body", None);
        cut.set_cutter(source, Default::default(), id).unwrap();
        assert!(
            cut.set_cutter(source, Default::default(), usize::MAX)
                .is_err()
        );
        e.split_selected(0, cut).unwrap();
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/15");
        let volumes = |e: &Editor, r: f64| {
            assert_eq!(e.doc.parts.len(), 3);
            let (a, b) = e.doc.parts[0].local_box.unwrap();
            for k in 0..2 {
                assert!((b[k] - a[k] - 2. * r).abs() < 1e-6, "{a:?} {b:?}");
            }
            let mut v = [e.doc.parts[0].volume, e.doc.parts[2].volume];
            v.sort_by(f64::total_cmp);
            assert!(
                (v[0] - std::f64::consts::PI * r * r * 10.).abs() < 1e-4,
                "{v:?}"
            );
            assert!((v[0] + v[1] - 8000.).abs() < 1e-4);
        };
        volumes(&e, 4.);
        reopen(&mut e);
        volumes(&e, 4.);
        cyl.args["radius"] = json!(5.);
        Panel::new(cyl.clone(), Target::Edit(1, None), Some(1))
            .apply(&mut e)
            .unwrap();
        volumes(&e, 5.);
        e.travel(false);
        volumes(&e, 4.);
        e.travel(true);
        volumes(&e, 5.);
        e.roll_body(0, 0).unwrap();
        assert_eq!(e.doc.parts.len(), 2);
        reopen(&mut e);
        e.roll_body(0, 1).unwrap();
        volumes(&e, 5.);
        cyl.args["base"] = json!([50, 10, -5]);
        assert!(
            Panel::new(cyl, Target::Edit(1, None), Some(1))
                .apply(&mut e)
                .is_err()
        );
        volumes(&e, 5.);
    }
    #[test]
    fn bounded_split_requires_connected_through_patch() {
        let mut e = with_box();
        let mut b = Op::new("box", None);
        b.args = json!({"corner":[10,10,-5],"length":40,"width":20,"height":20});
        Panel::new(b, Target::New, None).apply(&mut e).unwrap();
        let src = e.doc.parts[1].clone();
        let face = |p: [f64; 3]| {
            src.pick_geometry()
                .unwrap()
                .face_at_point(p.into())
                .unwrap()
                .unwrap()
        };
        let a = face([10., 15., 5.]);
        let b = face([20., 10., 5.]);
        let other = face([50., 15., 5.]);
        let mut cut = Op::new("split_body", None);
        cut.set_cutter(&src, Default::default(), a).unwrap();
        cut.args["bounded"] = json!(true);
        assert!(cut.toggle_patch(&src, a).is_err());
        let error = e.split_selected(0, cut.clone()).unwrap_err().to_string();
        assert!(error.contains("насквозь"), "{error}");
        cut.toggle_patch(&src, other).unwrap();
        assert!(e.split_selected(0, cut.clone()).is_err());
        assert_eq!(e.doc.parts.len(), 2);
        cut.toggle_patch(&src, other).unwrap();
        cut.toggle_patch(&src, b).unwrap();
        e.split_selected(0, cut).unwrap();
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/16");
        reopen(&mut e);
        let smaller = |e: &Editor| e.doc.parts[0].volume.min(e.doc.parts[2].volume);
        assert!((smaller(&e) - 3000.).abs() < 1e-4);
        let mut spec = src.spec.clone();
        spec.component.pose.t[0] = 5.;
        e.replace_part(1, spec).unwrap();
        assert!((smaller(&e) - 2500.).abs() < 1e-4);
        e.travel(false);
        assert!((smaller(&e) - 3000.).abs() < 1e-4);
    }
    #[test]
    fn coplanar_cutter_uses_local_witness_and_rejects_lost_patch() -> Result<()> {
        let mut e = with_box();
        let mut b = Op::new("box", None);
        b.args = json!({"corner":[10,-5,-5],"length":10,"width":30,"height":20});
        Panel::new(b, Target::New, None).apply(&mut e)?;
        let mut divide = Op::new("split_face", None);
        divide.args = json!({"faces":[[10,2,2]],"plane":{"origin":[0,8,0],"normal":[0,1,0]}});
        Panel::new(divide, Target::Append(1), Some(1)).apply(&mut e)?;
        let src = e.doc.parts[1].clone();
        let face = |src: &Part, y: f64| -> Result<usize> {
            Ok(src
                .pick_geometry()?
                .face_at_point(src.spec.component.pose.point([10., y, 5.]).into())?
                .ok_or("Нет грани")?)
        };
        let (a, b) = (face(&src, 2.)?, face(&src, 15.)?);
        assert_ne!(a, b);
        let mut cut = Op::new("split_body", None);
        cut.set_cutter(&src, Default::default(), a)?;
        let saved = cut.args["surface_key"].clone();
        let mut legacy = cut.clone();
        legacy.args["surface_key"]["Plane"]
            .as_object_mut()
            .unwrap()
            .remove("witness");
        assert!(legacy.sync_cutter(&src, Default::default()).is_err());
        let mut bad = cut.clone();
        bad.args["surface_key"]["Plane"]["witness"] = json!([10., 80., 0.]);
        assert!(bad.sync_cutter(&src, Default::default()).is_err());
        cut.args["bounded"] = json!(true);
        cut.toggle_patch(&src, b)?;
        cut.args["tool_face"] = json!(999);
        cut.args["patches"][0][0] = json!(998);
        let mut moved = src.spec.clone();
        moved.component.pose.t = [1., 3., 5.];
        let tool = moved.make()?;
        cut.sync_cutter(&tool, Default::default())?;
        assert_eq!(cut.args["surface_key"], saved);
        assert_eq!(cut.args["tool_face"], face(&tool, 2.)?);
        assert_eq!(cut.args["patches"][0][0], face(&tool, 15.)?);
        cut.sync_cutter(&src, Default::default())?;
        cut.toggle_patch(&src, b)?;
        cut.args["bounded"] = json!(false);
        e.split_selected(0, cut)?;
        reopen(&mut e);
        let smaller = |e: &Editor| e.doc.parts[0].volume.min(e.doc.parts[2].volume);
        assert!((smaller(&e) - 2000.).abs() < 1e-4);
        e.replace_part(1, moved)?;
        assert!((smaller(&e) - 2200.).abs() < 1e-4);
        e.travel(false);
        assert!((smaller(&e) - 2000.).abs() < 1e-4);
        Ok(())
    }
    #[test]
    fn split_by_moving_plane_in_assembly_coordinates() {
        let mut e = with_box();
        let mut b = Op::new("box", None);
        b.args["corner"] = json!([10, 0, 0]);
        Panel::new(b, Target::New, None).apply(&mut e).unwrap();
        let source = &e.doc.parts[1];
        let id = source
            .pick_geometry()
            .unwrap()
            .face_at_point([10., 10., 5.].into())
            .unwrap()
            .unwrap();
        let mut cut = Op::new("split_body", None);
        cut.set_cutter(source, Default::default(), id).unwrap();
        e.split_selected(0, cut).unwrap();
        reopen(&mut e);
        assert!((e.doc.parts[0].volume.min(e.doc.parts[2].volume) - 2000.).abs() < 1e-4);
        let mut spec = e.doc.parts[1].spec.clone();
        spec.component.pose.t[0] = 5.;
        e.replace_part(1, spec.clone()).unwrap();
        assert!((e.doc.parts[0].volume.min(e.doc.parts[2].volume) - 3000.).abs() < 1e-4);
        spec.component.pose.t[0] = 40.;
        assert!(e.replace_part(1, spec).is_err());
        assert!((e.doc.parts[0].volume.min(e.doc.parts[2].volume) - 3000.).abs() < 1e-4);
    }
    #[test]
    fn edit_split_via_sibling_resolves_exact_step_and_clears_old_selection() -> Result<()> {
        let mut e = with_box();
        let mut op = Op::new("split_body", None);
        op.args = json!({"plane":"XY","offset":7});
        e.split_selected(0, op.clone())?;
        op.args["offset"] = json!(2);
        e.split_selected(0, op)?;
        e.doc.reorder_parts(&[1, 2, 0])?;
        reopen(&mut e);
        let ctx = Context::default();
        for (i, k) in [(0, 0), (1, 1)] {
            e.doc.selected = Some(i);
            e.nav.picks = Some(vec![0, 1]);
            e.texture = Some((
                e.camera,
                [2, 2],
                gpu::SceneTexture::Cpu(ctx.load_texture(
                    "old selection",
                    ColorImage::new([2, 2], Color32::BLUE),
                    TextureOptions::NEAREST,
                )),
            ));
            e.edit(Some(i), Tool::Poly);
            assert!(
                e.model_tool
                    .as_ref()
                    .is_some_and(|p| p.target == Target::Edit(2, Some(k)))
            );
            assert_eq!(e.doc.selected, Some(2));
            assert!(e.texture.is_none() && e.nav.picks.is_none());
            e.cancel_model_tool();
        }
        let mut detached = e.doc.parts[1].spec.base.clone().unwrap();
        detached.tool.as_mut().unwrap().id = 0;
        e.edit_model(1, None, detached);
        assert!(e.model_tool.is_none());
        e.doc.selected = Some(0);
        e.texture = Some((
            e.camera,
            [2, 2],
            gpu::SceneTexture::Cpu(ctx.load_texture(
                "old part",
                ColorImage::new([2, 2], Color32::BLUE),
                TextureOptions::NEAREST,
            )),
        ));
        e.detail_action(2, 0, false)?;
        assert!(e.texture.is_none());
        assert_eq!(e.doc.selected, Some(2));
        Ok(())
    }
    #[test]
    fn edit_selected_chain_resizes_parts_and_retains_source_after_reopen() -> Result<()> {
        let mut e = editor();
        e.doc = File::load(&home::sample_path("view3d-multi-result.sldrcad"))?;
        let ids = |d: &Document| d.parts.iter().map(|p| p.spec.model_id).collect::<Vec<_>>();
        let original = ids(&e.doc);
        let edit = |e: &mut Editor, curves: V| -> Result<()> {
            e.edit(Some(1), Tool::Poly);
            let mut panel = e.model_tool.take().unwrap();
            assert!(panel.target == Target::Edit(0, Some(0)));
            panel.op.args["curves"] = curves;
            panel.apply(e)
        };
        e.doc.views.items.insert(original[1], (14, true));
        e.focus_operation(0);
        let before = e.doc.bytes()?;
        assert!(edit(&mut e, json!(["l1"])).is_err());
        assert!(before == e.doc.bytes()?);
        e.doc.views.items.remove(&original[1]);
        e.doc.views.items.insert(original[2], (17, true));
        edit(&mut e, json!(["l1"]))?;
        assert_eq!(ids(&e.doc), [original[0], original[2]]);
        assert!((e.doc.parts[0].volume - 7000.).abs() < 1e-4);
        assert!((e.doc.parts[1].volume - 1000.).abs() < 1e-4);
        reopen(&mut e);
        let bytes = e.doc.bytes()?;
        assert!(edit(&mut e, json!([])).is_err());
        assert_eq!(bytes, e.doc.bytes()?);
        edit(&mut e, json!(["l1", "l2", "l3"]))?;
        assert_eq!(e.doc.parts.len(), 3);
        assert_eq!(ids(&e.doc)[..2], [original[0], original[2]]);
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 2);
        e.travel(true);
        reopen(&mut e);
        assert_eq!(e.doc.views.items.get(&original[2]), Some(&(17, true)));
        assert_eq!(e.doc.parts[1].spec.model_id, original[2]);
        assert!((e.doc.parts[1].volume - 1000.).abs() < 1e-4);
        assert!((e.doc.parts[2].volume - 2400.).abs() < 1e-4);
        assert!((e.doc.parts[0].volume - 4600.).abs() < 1e-4);
        assert!((e.doc.parts.iter().map(|p| p.volume).sum::<f64>() - 8000.).abs() < 1e-4);
        Ok(())
    }
    fn cascading_model() -> Result<Editor> {
        let mut e = editor();
        e.doc = File::load(&home::sample_path("view3d-multi-result.sldrcad"))?;
        let id = e.doc.next_id();
        let mut d = e.doc.clone();
        d.sketches.push(Profile {
            book: Some(serde_json::from_value(
                json!({"ops":[["line",{"points":[[10,-3],[10,26],[30,26],[30,-3]]}]]}),
            )?),
            model_id: id,
            ..Default::default()
        });
        e.change(d);
        let mut split = Op::new("split_body", None);
        split.set_chain(&e.doc.sketches[1], Default::default())?;
        split.args["keep_name_at"] = json!([39, 10, 5]);
        e.split_selected(0, split)?;
        reopen(&mut e);
        Ok(e)
    }

    fn cascade_edit(e: &mut Editor, x: i32) -> Result<()> {
        e.edit_saved_sketch(0);
        e.draft.as_mut().unwrap().spec.book = Some(serde_json::from_value(
            json!({"ops":[["line",{"points":[[5,-3],[5,26],[x,26],[x,-3]]}]]}),
        )?);
        e.store_sketch();
        Ok(())
    }

    fn cascade_volumes(d: &Document) -> Vec<i32> {
        let mut volumes = d
            .parts
            .iter()
            .map(|p| p.volume.round() as i32)
            .collect::<Vec<_>>();
        volumes.sort();
        volumes
    }

    #[test]
    fn cascading_splits_refresh_later_cut_with_its_own_sketch() -> Result<()> {
        let mut e = cascading_model()?;
        assert_eq!(cascade_volumes(&e.doc), [1000, 2000, 2400, 2600]);
        let save = |d: &Document, name: &str| -> Result<()> {
            if let Some(dir) = std::env::var_os("SOLIDARCAD_CASCADE_FIXTURES") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("view3d-cascade-{name}.sldrcad")),
                    d.bytes()?,
                )?;
            }
            Ok(())
        };
        let unique = |d: &Document| {
            (0..d.parts.len())
                .map(|i| d.name(i))
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        };
        assert_eq!(unique(&e.doc), 4);
        save(&e.doc, "before")?;
        let small = e.doc.parts[2].spec.model_id;
        let selected = e.doc.parts[3].spec.model_id;
        let history = e.undo.len();
        cascade_edit(&mut e, 44)?;
        assert!(e.draft.is_none(), "{}", e.message);
        assert_eq!(e.undo.len(), history + 1);
        assert_eq!(e.doc.parts[e.doc.selected.unwrap()].spec.model_id, selected);
        assert_eq!(cascade_volumes(&e.doc), [1000, 1000, 2000, 4000]);
        assert!(
            e.doc
                .parts
                .iter()
                .any(|p| p.spec.model_id == small && (p.volume - 1000.).abs() < 1e-4)
        );
        assert_eq!(unique(&e.doc), 4);
        save(&e.doc, "after")?;
        assert_eq!(e.doc.build_range(), (Some(5), 5));
        assert_eq!(cascade_volumes(&e.doc.build_at(3)?), [1000, 7000]);
        e.travel(false);
        assert_eq!(cascade_volumes(&e.doc), [1000, 2000, 2400, 2600]);
        e.travel(true);
        reopen(&mut e);
        assert_eq!(cascade_volumes(&e.doc), [1000, 1000, 2000, 4000]);
        cascade_edit(&mut e, 17)?;
        assert!(e.draft.is_none(), "{}", e.message);
        reopen(&mut e);
        assert_eq!(cascade_volumes(&e.doc), [1000, 2000, 2400, 2600]);
        Ok(())
    }
    #[test]
    fn cascading_locks_later_output_and_preserves_every_earlier_change_on_failure() -> Result<()> {
        let mut e = cascading_model()?;
        e.doc.reorder_parts(&[2, 1, 3, 0])?;
        cascade_edit(&mut e, 44)?;
        assert!(e.draft.is_none(), "{}", e.message);
        assert_eq!(cascade_volumes(&e.doc), [1000, 1000, 2000, 4000]);
        let locked = e.doc.parts.last().unwrap().spec.model_id;
        e.doc.views.items.insert(locked, (29, true));
        let before = e.doc.bytes()?;
        let n = e.undo.len();
        cascade_edit(&mut e, 17)?;
        assert!(
            e.draft.is_some() && e.message.contains(&format!("B{locked}")),
            "{}",
            e.message
        );
        assert_eq!(e.undo.len(), n);
        assert_eq!(e.doc.bytes()?, before);
        e.doc.views.items.remove(&locked);
        e.store_sketch();
        assert!(e.draft.is_none(), "{}", e.message);
        assert_eq!(cascade_volumes(&e.doc), [1000, 2000, 2400, 2600]);
        reopen(&mut e);
        Ok(())
    }

    #[test]
    fn cascading_preview_reports_volume_for_selected_stage_only() -> Result<()> {
        let mut e = cascading_model()?;
        e.doc.reorder_parts(&[1, 2, 3, 0])?;
        let original = e.doc.bytes()?;
        for (slot, single, width, total, retained) in [
            (0, false, 3, 8000, 4600),
            (0, true, 2, 8000, 7000),
            (1, false, 2, 4600, 2000),
        ] {
            let Kind::Model(mut op) = e.doc.parts[3].spec.details[slot].kind.clone() else {
                panic!()
            };
            if single {
                op.args["curves"] = json!(["l1"]);
            }
            let mut panel = Panel::new(op, Target::Edit(3, Some(slot)), Some(3));
            panel.preview_body(&e, &Context::default())?;
            let title = panel.preview.as_ref().unwrap().1.as_str();
            assert!(
                title.starts_with(&format!("Частей {width} · всего {total}.000 мм³")),
                "{title}"
            );
            assert!(title.ends_with(&format!("{retained}.000 мм³")), "{title}");
            assert_eq!(e.doc.bytes()?, original);
        }
        Ok(())
    }
    #[test]
    fn cascading_edit_from_operation_panel_recomputes_following_cut() -> Result<()> {
        let mut e = cascading_model()?;
        let mut edit = |ids: V| -> Result<Vec<i32>> {
            let Kind::Model(mut op) = e.doc.parts[0].spec.details[0].kind.clone() else {
                panic!()
            };
            op.args["curves"] = ids;
            Panel::new(op, Target::Edit(0, Some(0)), Some(0)).apply(&mut e)?;
            reopen(&mut e);
            Ok(cascade_volumes(&e.doc))
        };
        assert_eq!(edit(json!(["l1"]))?, [1000, 1000, 2000, 4000]);
        assert_eq!(edit(json!(["l1", "l2", "l3"]))?, [1000, 2000, 2400, 2600]);
        Ok(())
    }
    #[test]
    fn edited_sketch_changes_split_outputs_in_one_undo() -> Result<()> {
        let mut e = editor();
        e.doc = File::load(&home::sample_path("view3d-multi-result.sldrcad"))?;
        let original = e.doc.sketches[0].book.clone();
        let small = e.doc.parts[2].spec.model_id;
        let outside = Some(serde_json::from_value(
            json!({"ops":[["line",{"points":[[5,-3],[5,26],[44,26],[44,-3]]}]]}),
        )?);
        e.doc.views.items.insert(small, (17, true));
        e.edit_saved_sketch(0);
        e.draft.as_mut().unwrap().spec.book = outside;
        e.store_sketch();
        assert!(e.draft.is_none(), "{}", e.message);
        assert_eq!(e.doc.parts.len(), 2);
        assert_eq!(e.doc.build_range(), (Some(3), 3));
        assert_eq!(e.doc.build_at(1)?.parts.len(), 1);
        assert_eq!(e.doc.build_at(3)?.parts.len(), e.doc.parts.len());
        assert_eq!(e.doc.parts[1].spec.model_id, small);
        assert_eq!(e.doc.selected, Some(1));
        assert!((e.doc.parts[1].volume - 1000.).abs() < 1e-4);
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 3);
        assert!(e.doc.sketches[0].book == original);
        e.travel(true);
        reopen(&mut e);
        e.edit_saved_sketch(0);
        e.draft.as_mut().unwrap().spec.book = original;
        e.store_sketch();
        assert!(e.draft.is_none(), "{}", e.message);
        reopen(&mut e);
        assert_eq!(e.doc.parts.len(), 3);
        assert_eq!(e.doc.build_range(), (Some(3), 3));
        assert_eq!(e.doc.build_at(1)?.parts.len(), 1);
        assert_eq!(e.doc.build_at(3)?.parts.len(), e.doc.parts.len());
        assert_eq!(e.doc.parts[1].spec.model_id, small);
        assert!((e.doc.parts[2].volume - 2400.).abs() < 1e-4);
        Ok(())
    }
    #[test]
    fn resize_path_preserves_existing_ids_and_guards_custom_outputs() -> Result<()> {
        let mut e = editor();
        e.doc = File::load(&home::sample_path("view3d-beads-result.sldrcad"))?;
        let source = e.doc.parts[1].spec.base.clone().unwrap();
        let change = |i, n: f64| {
            let mut op = source.clone();
            op.args["count"] = json!(n);
            Panel::new(op, Target::Edit(i, None), Some(i))
        };
        let ids = |d: &Document| d.parts.iter().map(|p| p.spec.model_id).collect::<Vec<_>>();
        let original = ids(&e.doc);
        for n in [0., 1., 2.5, 33.] {
            assert!(change(1, n).apply(&mut e).is_err());
            assert_eq!(ids(&e.doc), original);
        }
        change(1, 4.).apply(&mut e)?;
        let grown = ids(&e.doc);
        assert_eq!(grown.len(), 4);
        assert_eq!(grown[..3], original);
        reopen(&mut e);
        let id = grown[3];
        e.doc.views.items.insert(id, (17, true));
        assert!(change(1, 2.).apply(&mut e).is_err());
        assert_eq!(ids(&e.doc), grown);
        e.doc.views.items.remove(&id);
        e.doc.reorder_parts(&[3, 2, 1, 0])?;
        change(2, 2.).apply(&mut e)?;
        reopen(&mut e);
        assert_eq!(ids(&e.doc), [original[1], original[0]]);
        assert!((e.doc.parts[0].volume - 8.).abs() < 1e-5);
        change(0, 3.).apply(&mut e)?;
        assert_eq!(e.doc.parts.len(), 3);
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 2);
        e.travel(true);
        assert_eq!(e.doc.parts.len(), 3);
        Ok(())
    }
    #[test]
    fn resize_planar_sections_rebuilds_every_piece_atomically() -> Result<()> {
        let mut e = with_box();
        let mut op = Op::new("split_body", None);
        op.args = json!({"plane":"XY","offset":2,"cuts":1,"pitch":2});
        e.split_selected(0, op.clone())?;
        let first = e.doc.parts[1].spec.model_id;
        let change = |i, n| {
            let mut edit = op.clone();
            edit.args["cuts"] = json!(n);
            Panel::new(edit, Target::Edit(i, Some(0)), Some(i))
        };
        let mut panel = change(0, 3);
        panel.preview_body(&e, &Context::default())?;
        assert!(
            panel
                .preview
                .as_ref()
                .unwrap()
                .1
                .contains("Частей 4 · всего 8000.000")
        );
        assert_eq!(e.doc.parts.len(), 2);
        panel.apply(&mut e)?;
        reopen(&mut e);
        assert_eq!(e.doc.parts.len(), 4);
        for (i, p) in e.doc.parts.iter().enumerate() {
            assert!((p.volume - [1600., 1600., 1600., 3200.][i]).abs() < 1e-5);
        }
        let bytes = e.doc.bytes()?;
        assert!(change(0, 5).apply(&mut e).is_err());
        assert_eq!(e.doc.bytes()?, bytes);
        e.doc.reorder_parts(&[3, 2, 1, 0])?;
        change(3, 1).apply(&mut e)?;
        assert_eq!(e.doc.parts.len(), 2);
        assert_eq!(e.doc.parts[0].spec.model_id, first);
        assert!((e.doc.parts[0].volume - 6400.).abs() < 1e-5);
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 4);
        e.travel(true);
        assert_eq!(e.doc.parts.len(), 2);
        reopen(&mut e);
        assert_eq!(e.doc.parts[0].spec.model_id, first);
        Ok(())
    }
    #[test]
    fn oblique_and_repeated_planes_keep_order_and_volume() {
        let mut e = with_box();
        let mut split = Op::new("split_body", None);
        split.args = json!({"plane":"custom","normal":[1.,0.,1.],"offset":25./2f64.sqrt()});
        e.split_selected(0, split.clone()).unwrap();
        assert_eq!(e.doc.parts.len(), 2);
        for b in &e.doc.parts {
            assert!((b.volume - 4000.).abs() < 1e-4, "{}", b.volume);
        }
        e.travel(false);
        split.args["normal"] = json!([0, 0, 0]);
        assert!(e.split_selected(0, split.clone()).is_err());
        split.args = json!({"plane":"custom","normal":[0,0,3],"offset":2.,"cuts":3,"pitch":2.});
        e.split_selected(0, split.clone()).unwrap();
        let ids: Vec<_> = e.doc.parts.iter().map(|b| b.spec.model_id).collect();
        assert_eq!(ids.len(), 4);
        for (i, p) in e.doc.parts.iter().enumerate() {
            assert!((p.volume - [1600., 1600., 1600., 3200.][i]).abs() < 1e-5);
        }
        reopen(&mut e);
        split.args["pitch"] = json!(3.);
        Panel::new(split.clone(), Target::Edit(0, Some(0)), Some(0))
            .apply(&mut e)
            .unwrap();
        reopen(&mut e);
        for (i, p) in e.doc.parts.iter().enumerate() {
            assert_eq!(p.spec.model_id, ids[i]);
            assert!((p.volume - [1600., 2400., 2400., 1600.][i]).abs() < 1e-5);
        }
        e.doc.hidden.push(2);
        let old_rev = e.doc.revision;
        e.rebuild_scene(None).unwrap();
        assert_eq!(e.doc.revision, old_rev);
        e.rebuild_scene(Some(false)).unwrap();
        assert_eq!(e.doc.parts.len(), 1);
        assert_eq!(e.doc.deferred.len(), 3);
        assert!(e.doc.hidden.is_empty());
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 4);
        e.travel(true);
        reopen(&mut e);
        assert_eq!(e.doc.deferred.len(), 3);
        e.rebuild_scene(Some(true)).unwrap();
        assert_eq!(e.doc.hidden, vec![2]);
        assert_eq!(
            e.doc
                .parts
                .iter()
                .map(|p| p.spec.model_id)
                .collect::<Vec<_>>(),
            ids
        );
        split.args["pitch"] = json!(4.);
        assert!(
            Panel::new(split, Target::Edit(0, Some(0)), Some(0))
                .apply(&mut e)
                .is_err()
        );
        assert_eq!(e.doc.parts.len(), 4);
        assert!((e.doc.parts[3].volume - 1600.).abs() < 1e-5);
    }
    #[test]
    fn linked_partition_keeps_sides_and_ids() {
        let mut e = with_box();
        let mut split = Op::new("split_body", None);
        split.args["offset"] = json!(3.);
        e.split_selected(0, split.clone()).unwrap();
        let ids = |e: &Editor| {
            e.doc
                .parts
                .iter()
                .map(|p| p.spec.model_id)
                .collect::<Vec<_>>()
        };
        let initial = ids(&e);
        assert_ne!(initial[0], initial[1]);
        assert!((e.doc.parts[0].volume - 2400.).abs() < 1e-5);
        assert!((e.doc.parts[1].volume - 5600.).abs() < 1e-5);
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 1);
        e.travel(true);
        assert_eq!(initial, ids(&e));
        let mut b = Op::new("box", None);
        b.args["length"] = json!(50.);
        Panel::new(b, Target::Edit(0, None), Some(0))
            .apply(&mut e)
            .unwrap();
        assert!((e.doc.parts[1].volume - 7000.).abs() < 1e-5);
        split.args["offset"] = json!(8.);
        Panel::new(split.clone(), Target::Edit(0, Some(0)), Some(0))
            .apply(&mut e)
            .unwrap();
        reopen(&mut e);
        assert_eq!(initial, ids(&e));
        assert!((e.doc.parts[1].volume - 2000.).abs() < 1e-5);
        let saved = e.doc.bytes().unwrap();
        e.detail_action(0, 0, true).unwrap();
        assert!(e.project.delete_preview.is_some(), "{:?}", e.project.impact);
        assert_eq!(e.doc.bytes().unwrap(), saved);
        e.roll_body(0, 0).unwrap();
        assert_eq!(e.doc.parts.len(), 1);
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/15");
        reopen(&mut e);
        assert_eq!(e.doc.parts.len(), 1);
        assert_eq!(e.doc.deferred.len(), 1);
        assert!(e.doc.next_id() > initial[1]);
        assert!((e.doc.parts[0].volume - 10000.).abs() < 1e-5);
        let saved = e.doc.bytes().unwrap();
        e.detail_action(0, 0, true).unwrap();
        assert!(e.project.delete_preview.is_none());
        assert!(e.project.impact.as_ref().unwrap().contains("указатели тел"));
        assert_eq!(e.doc.bytes().unwrap(), saved);
        e.roll_body(0, 1).unwrap();
        assert_eq!(ids(&e), initial);
        assert!(e.doc.deferred.is_empty());
        assert!((e.doc.parts[1].volume - 2000.).abs() < 1e-5);
        split.args["offset"] = json!(18.);
        assert!(e.split_selected(0, split).is_err());
        assert_eq!(ids(&e), initial);
        e.detach_body(1, true).unwrap();
        e.detach_body(1, false).unwrap();
        e.detail_action(0, 0, true).unwrap();
        reopen(&mut e);
        assert_eq!(e.doc.parts.len(), 3);
        assert!((e.doc.parts[0].volume - 10000.).abs() < 1e-5);
        assert!((e.doc.parts[2].volume - 2000.).abs() < 1e-5);
    }
    #[test]
    fn cylinder_anchor_tracks_radius_and_rejects_moved_axis() {
        let mut e = editor();
        Panel::new(Op::new("cylinder", None), Target::New, None)
            .apply(&mut e)
            .unwrap();
        let r = Rect::from_min_size(Pos2::ZERO, vec2(600., 450.));
        e.camera = e.camera.turned(0., std::f32::consts::FRAC_PI_2);
        let hit = e.hits_at(r, r.center()).unwrap()[0];
        let cached = e.doc.parts[0].pick_geometry().unwrap() as *const _;
        e.select_hit(hit);
        let mut op = Op::new("offset_face", None);
        op.attach(&e, 0);
        assert!(op.anchor.is_some());
        assert_eq!(cached, e.doc.parts[0].pick_geometry().unwrap() as *const _);
        Panel::new(op, Target::Append(0), Some(0))
            .apply(&mut e)
            .unwrap();
        assert_ne!(cached, e.doc.parts[0].pick_geometry().unwrap() as *const _);
        let mut p = e.doc.parts[0].spec.clone();
        p.base.as_mut().unwrap().args["radius"] = json!(12.);
        e.replace_part(0, p.clone()).unwrap();
        reopen(&mut e);
        let expected = std::f64::consts::PI * 14. * 14. * 20.;
        assert!((e.doc.parts[0].volume - expected).abs() < 1e-4);
        p.base.as_mut().unwrap().args["base"] = json!([3, 0, 0]);
        assert!(e.replace_part(0, p).is_err());
        assert!((e.doc.parts[0].volume - expected).abs() < 1e-4);
    }
    #[test]
    fn curved_brep_hits_section_and_hidden_at_three_scales() {
        let mut e = editor();
        Panel::new(Op::new("cylinder", None), Target::New, None)
            .apply(&mut e)
            .unwrap();
        for dpi in [1., 1.5, 2.] {
            let r = Rect::from_min_size(pos2(32., 11.), vec2(600., 450.) * dpi);
            e.camera = e.camera.turned(0., std::f32::consts::FRAC_PI_2);
            e.camera.section = None;
            let h = e.hits_at(r, r.center()).unwrap()[0];
            assert!((h.point[1] + 10.).abs() < 1e-5);
            assert!(h.normal.unwrap()[1] < -0.99999);
            e.select_hit(h);
            assert!(e.face.is_none());
            e.camera.section = Some((1, 0.5, true));
            let hits = e.hits_at(r, r.center()).unwrap();
            let cap = hits[0];
            assert!(cap.is_cut() && cap.point[1].abs() < 1e-5);
            assert_eq!(cap.normal, Some([0., -1., 0.]));
            e.select_hit(cap);
            assert!(e.current_hit().is_none() && e.face.is_none());
            let h = hits[1];
            assert!(!h.is_cut());
            assert!((h.point[1] - 10.).abs() < 1e-5);
            e.doc.hidden.push(0);
            assert!(e.hits_at(r, r.center()).unwrap().is_empty());
            e.doc.hidden.clear();
        }
    }

    #[test]
    fn adjust_faces_align_and_replay_preview() {
        for (key, expected) in [
            ("split_face", 8000.),
            ("replace_face", 12000.),
            ("align", 8000.),
        ] {
            let mut e = with_box();
            let mut op = Op::new(key, None);
            if key != "align" {
                op.args["faces"] = json!([[20., 10., 10.]]);
            }
            let panel = Panel::new(op, Target::Append(0), Some(0));
            let preview = panel
                .clone()
                .compute(e.doc.clone())
                .unwrap_or_else(|err| panic!("{key} {err}"));
            assert!(e.doc.parts[0].spec.details.is_empty());
            assert!((preview.parts[0].volume - expected).abs() < 1e-5);
            panel.apply(&mut e).unwrap();
            reopen(&mut e);
            assert!((e.doc.parts[0].volume - expected).abs() < 1e-5);
        }
    }
}

pub(in crate::editor) fn record_part(record: String, model_id: u64) -> Result<Part> {
    record_profile(record, model_id).make()
}

pub(in crate::editor) fn record_profile(record: String, model_id: u64) -> Profile {
    let mut op = Op::new("snapshot", None);
    op.tool = Some(Operand {
        id: 0,
        record: record.into(),
    });
    op.args = json!({});
    Profile {
        base: Some(op),
        model_id,
        ..Default::default()
    }
}

impl Profile {
    pub(super) fn packed_snapshot(&self) -> bool {
        self.base.as_ref().and_then(|op| op.tool.as_ref())
            .is_some_and(|src| src.record.starts_with("zlib:"))
    }
}

impl Editor {
    pub(in crate::editor) fn direct_trial(
        &self,
        key: &str,
        v: f64,
        direction: usize,
        chain: bool,
        round: bool,
    ) -> Result<Document> {
        let hit = self.current_hit().ok_or("Выберите грань")?;
        self.direct_faces(key, v, direction, chain, round, &[hit])
    }
    pub(in crate::editor) fn direct_faces(
        &self,
        key: &str,
        v: f64,
        direction: usize,
        chain: bool,
        round: bool,
        hits: &[viewport::Hit],
    ) -> Result<Document> {
        let hit = self.current_hit().ok_or("Выберите грань")?;
        let i = hit.body;
        let mut op = Op::new(key, self.face.as_ref());
        if hits.len() == 1 {
            op.attach(self, i);
        } else {
            if hits.iter().any(|h| h.body != i || h.is_cut()) {
                return Err("Укажите грани одного тела".into());
            }
            let inv = assembly::Pose::default().relative(self.doc.parts[i].spec.component.pose);
            op.args["faces"] = json!(hits.iter().map(|h| inv.point(h.point)).collect::<Vec<_>>());
        }
        if key=="shell"{
            op.args["thickness"]=json!(v);
            op.args["direction"]=json!(["inside","outside","both"][direction]);
            op.args["tangent_chain"]=json!(chain);
            if round{
                let n=self.face.as_ref().ok_or("Для скругления выберите плоскую грань")?.frame[2];
                op.args["rim_round"]=json!({"normal":n,"radius":1.5*v});
            }
        }else{
            op.args["distance"]=json!(v);
        }
        Panel::new(op,Target::Append(i),Some(i)).compute(self.doc.clone())
    }
}
