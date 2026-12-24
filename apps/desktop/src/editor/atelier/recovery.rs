use super::*;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub(in crate::editor) struct RecoveryPanel {
    pub(in crate::editor) prompt: bool,
    pub(in crate::editor) load: bool,
    next: Option<f64>,
    status: String,
}
#[derive(Serialize, Deserialize)]
struct Inputs {
    #[serde(default)]
    source_prefix: String,
    #[serde(default)]
    dimension_style: Option<(usize, bool)>,
    batch_values: Option<Vec<(String, String)>>,
    pattern_count: [String; 2],
    #[serde(default)]
    pattern: patterns::Pattern,
    #[serde(default)]
    mirror: selection::Mirror,
    #[serde(default)]
    offset_options: modify::OffsetOptions,
    #[serde(default)]
    offset_chain: bool,
    #[serde(default)]
    move_pivot: Option<Pt>,
    #[serde(default)]
    picking_pivot: bool,
    pattern_edit: String,
    axis: usize,
    filters: [bool; 4],
    separate: bool,
    at: Pt,
    magnet: bool,
    angle: f64,
    copy: bool,
    text: String,
    name: String,
    new_name: String,
    expression: String,
    command: String,
    raw: String,
    polar: bool,
    span: f64,
    direction: f64,
    ink_color: [u8; 3],
    guide_length: String,
    guide_distance: String,
    solution: usize,
    associative: bool,
    pending_copy: Option<(Rc<Snapshot>, u32)>,
    snap_filters: [bool; 6],
    #[serde(default)]
    snap_axes: Option<bool>,
    snap_radius: f64,
    snap_infer: bool,
    snap_auto: bool,
}
impl Inputs {
    fn take(a: &Studio2) -> Self {
        Self {
            source_prefix: a.source_prefix.clone(),
            dimension_style: Some((a.dim_precision, a.dim_stack)),
            batch_values: a.batch_values.clone(),
            pattern_count: a.pattern_count.clone(),
            pattern: a.pattern.clone(),
            mirror: a.mirror.clone(),
            offset_options:a.offset_options,
            offset_chain:a.offset_chain,
            move_pivot: a.move_pivot,
            picking_pivot: a.picking_pivot,
            pattern_edit: a.pattern_edit.clone(),
            axis: a.axis,
            filters: a.filters,
            separate: a.separate,
            at: a.at,
            magnet: a.magnet,
            angle: a.angle,
            copy: a.copy,
            text: a.text.clone(),
            name: a.name.clone(),
            new_name: a.new_name.clone(),
            expression: a.expression.clone(),
            command: a.command.clone(),
            raw: a.raw.clone(),
            polar: a.polar,
            span: a.span,
            direction: a.direction,
            ink_color: a.ink_color,
            guide_length: a.guide_length.clone(),
            guide_distance: a.guide_distance.clone(),
            solution: a.solution,
            associative: a.associative,
            pending_copy: a.pending_copy.clone(),
            snap_filters: a.palette.filters,
            snap_axes: Some(a.palette.axes),
            snap_radius: a.palette.radius,
            snap_infer: a.palette.infer,
            snap_auto: a.palette.auto,
        }
    }
    fn restore(self, a: &mut Studio2) -> Result<()> {
        if self.axis > 2
            || !(0.1..=1000.).contains(&self.snap_radius)
            || self.batch_values.as_ref().is_some_and(|x| x.len() > 2000)
        {
            return Err("Повреждены настройки команды".into());
        }
        a.batch_values = self.batch_values;
        a.source_prefix = self.source_prefix;
        if let Some((precision, stack)) = self.dimension_style {
            a.dim_precision = precision.min(6);
            a.dim_stack = stack;
        }
        a.pattern_count = self.pattern_count;
        a.pattern = self.pattern;
        a.mirror = self.mirror;
        a.offset_options = self.offset_options;
        a.offset_chain = self.offset_chain;
        a.move_pivot = self.move_pivot;
        a.picking_pivot = self.picking_pivot && a.tool == "move";
        a.pattern.picking_direction = a.pattern.picking_direction.filter(|i| *i < 2);
        a.pattern_edit = self.pattern_edit;
        a.axis = self.axis;
        a.filters = self.filters;
        a.separate = self.separate;
        a.at = self.at;
        a.magnet = self.magnet;
        a.angle = self.angle;
        a.copy = self.copy;
        a.text = self.text;
        a.name = self.name;
        a.new_name = self.new_name;
        a.expression = self.expression;
        a.command = self.command;
        a.raw = self.raw;
        a.polar = self.polar;
        a.span = self.span;
        a.direction = self.direction;
        a.ink_color = self.ink_color;
        a.guide_length = self.guide_length;
        a.guide_distance = self.guide_distance;
        a.solution = self.solution;
        a.associative = self.associative;
        a.pending_copy = self.pending_copy;
        a.palette.filters = self.snap_filters;
        a.palette.axes = self.snap_axes.unwrap_or(true);
        a.palette.radius = self.snap_radius;
        a.palette.infer = self.snap_infer;
        a.palette.auto = self.snap_auto;
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
struct Pending {
    #[serde(default)]
    inputs: Option<Inputs>,
    workplane: usize,
    tool: String,
    xy: Vec<Pt>,
    refs: Vec<Option<String>>,
    z: Vec<f64>,
    level: f64,
    picks: Vec<String>,
    dims: [String; 3],
    #[serde(default)]
    extra: std::collections::BTreeMap<String, String>,
    amount: String,
    second: String,
    forms: forms::Forms,
    guide: bool,
    style: usize,
    continuation: bool,
    auto_dim: bool,
    locate: bool,
    chain: bool,
    n: usize,
    ny: usize,
    kind: String,
    driven: bool,
    editing: Option<(String, String)>,
}
#[derive(Serialize, Deserialize)]
struct Recovery {
    version: u32,
    project: File,
    state: DraftState,
    index: Option<usize>,
    saved: Option<usize>,
    #[serde(default)]
    support_name: Option<String>,
    face: Option<(usize, [[f64; 3]; 4])>,
    #[serde(default)]
    witness: Option<Pt>,
    reuse: bool,
    past: Vec<DraftState>,
    future: Vec<DraftState>,
    command: Option<Pending>,
    input: Pt,
}
#[cfg(feature = "manual-audit")]
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/native-qa/drafts")
}
#[cfg(not(feature = "manual-audit"))]
fn folder() -> PathBuf {
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")));
    #[cfg(not(target_os = "linux"))]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    base.unwrap_or_else(std::env::temp_dir)
        .join("Kinetra")
        .join("Drafts")
}
fn stamp() -> Result<u128> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos())
}
impl Recovery {
    fn take(doc: &Document, d: &Draft) -> Self {
        let project = File {
            parameter_workbook: false,
            views: doc.views.clone(),
            variables: doc.variables.clone(),
            format: doc.file_format().into(),
            selected: doc.selected,
            drawing: doc.drawing.clone(),
            versions: doc.versions.clone(),
            sketches: doc.sketches.clone(),
            hidden: doc.stored_hidden(),
            profiles: doc.stored_profiles(),
        };
        let tail = |xs: &Vec<DraftState>| xs[xs.len().saturating_sub(8)..].to_vec();
        let command = d.studio.as_ref().map(|a| Pending {
            inputs: Some(Inputs::take(a)),
            workplane: a.workplane,
            tool: a.tool.clone(),
            xy: a.xy.clone(),
            refs: a.palette.refs.clone(),
            z: a.z_values.clone(),
            level: a.level,
            picks: a.picks.clone(),
            dims: a.dims.clone(),
            extra: a.entry.extra.clone(),
            amount: a.amount.clone(),
            second: a.second.clone(),
            forms: a.forms.clone(),
            guide: a.guide,
            style: a.palette.style,
            continuation: a.continuation,
            auto_dim: a.auto_dim,
            locate: a.locate,
            chain: a.chain,
            n: a.n,
            ny: a.ny,
            kind: a.kind.clone(),
            driven: a.driven,
            editing: a.editing.clone(),
        });
        Self {
            version: 1,
            project,
            state: d.snapshot(),
            index: d.index,
            saved: d.saved,
            support_name: d.support_name.clone(),
            reuse: d.reuse,
            witness: d.on_face.as_ref().and_then(|f| f.support.witness()),
            face: d.on_face.as_ref().map(|f| (f.slot, f.support.frame)),
            past: tail(&d.past),
            future: tail(&d.future),
            command,
            input: d.input,
        }
    }
    fn save(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() > 64_000_000 {
            return Err("Черновик больше 64 МБ".into());
        }
        let tmp = path.with_extension(format!("{}.tmp", stamp()?));
        project::write_file(&tmp, &bytes, false)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }
    fn read(path: &Path) -> Result<(Document, Draft)> {
        if path.is_symlink() || path.metadata()?.len() > 64_000_000 {
            return Err("Недопустимый файл восстановления".into());
        }
        let mut r: Self =
            serde_json::from_reader(std::io::BufReader::new(std::fs::File::open(path)?))?;
        let doc = File::restore(r.project)?;
        if r.version != 1
            || r.past.len() > 8
            || r.future.len() > 8
            || r.index.is_some_and(|i| i >= doc.parts.len())
            || r.saved.is_some_and(|i| i >= doc.sketches.len())
            || r.saved.is_some() && r.index.is_some()
        {
            return Err("Проверьте версию и ссылки черновика".into());
        }
        for state in r
            .past
            .iter_mut()
            .chain(&mut r.future)
            .chain(std::iter::once(&mut r.state))
        {
            if state.spec.plane >= 3
                || state.spec.points.len() > 512
                || state.spec.features.len() > 64
                || state.spec.details.len() > 64
            {
                return Err("Повреждён эскиз".into());
            }
            state.spec.seed(&doc.variables);
            if let Some(b) = &state.spec.book {
                b.validate()?
            }
        }
        let mut d = Draft::new(r.state.spec, r.index);
        d.saved = r.saved;
        d.support_name = r.support_name.or_else(|| {
            r.saved.and_then(|_| doc.views.supports.get(&d.spec.model_id).cloned())
        });
        if let Some(name) = &d.support_name
            && (r.index.is_some() || !doc.datum_planes().any(|(s, _)| s == name))
        {
            return Err("Не найдена опорная плоскость эскиза".into());
        }
        d.input = r.input;
        d.reuse = r.reuse;
        if let Some((slot, frame)) = r.face {
            let mut s = doc.parts[r.index.ok_or("Нет опорного тела")?].spec.clone();
            if slot > s.features.len() {
                return Err("Нет опорной операции".into());
            }
            s.resume_at = None;
            s.features.truncate(slot);
            s.suppressed.retain(|&i| i < slot);
            s.details.retain(|d| d.after <= slot);
            let base = s.make()?;
            d.on_face = Some(FaceDraft {
                slot,
                support: Support::restore(base.local(), frame, r.witness)?,
                cut: r.state.cut.ok_or("Не указан тип операции")?,
            });
        }
        if let Some(p) = r.command {
            if p.xy.len() > 2000 || p.n > 10000 || p.ny > 10000 || p.style > 3 || p.tool.len() > 256
            {
                return Err("Повреждён ввод команды".into());
            }
            d.studio_start();
            d.sync_studio();
            let a = d.studio.as_mut().ok_or("Недоступен редактор")?;
            a.choose(if legacy_modify(&p.tool) { "@select" } else { &p.tool });
            a.workplane = p.workplane.min(2);
            a.xy = p.xy;
            a.palette.refs = p.refs;
            a.z_values = p.z;
            a.level = p.level;
            a.picks = p.picks;
            a.dims = p.dims;
            a.entry.extra = p.extra;
            a.entry.raw = a.xy.last().copied();
            a.amount = p.amount;
            a.second = p.second;
            a.forms = p.forms;
            a.guide = p.guide;
            a.palette.style = p.style;
            a.continuation = p.continuation;
            a.auto_dim = p.auto_dim;
            a.locate = p.locate;
            a.chain = p.chain;
            a.n = p.n;
            a.ny = p.ny;
            a.kind = p.kind;
            a.driven = p.driven;
            a.editing = p.editing;
            if let Some(inputs) = p.inputs {
                inputs.restore(a)?
            }
        } else {
            d.closed = r.state.closed
        }
        d.past = r.past;
        d.future = r.future;
        d.pending = Some(d.snapshot());
        Ok((doc, d))
    }
}
impl Editor {
    fn save_recovery(&mut self) -> Result<()> {
        let d = self.draft.as_mut().ok_or("Нет открытого эскиза")?;
        let dir = folder();
        std::fs::create_dir_all(&dir)?;
        let name = Path::new(&self.path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Эскиз");
        let path = d
            .recovery
            .clone()
            .unwrap_or(dir.join(format!("{}-{name}.draft", stamp()?)));
        Recovery::take(&self.doc, d).save(&path)?;
        d.recovery = Some(path);
        Ok(())
    }
    pub(in crate::editor) fn recovery_ui(&mut self, ctx: &Context) {
        self.model_recovery_ui(ctx, &folder().join("Models"));
        let now = ctx.input(|i| i.time);
        if self.draft.is_some() {
            if command_key(ctx, Key::S).is_some() {
                self.recovery.prompt = true
            }
            let due = *self.recovery.next.get_or_insert(now + 30.);
            if !cfg!(test) {
                ctx.request_repaint_after(std::time::Duration::from_secs(30));
            }
            if !cfg!(test) && now >= due && !ctx.input(|i| i.pointer.any_down()) {
                self.recovery.next = Some(now + 30.);
                if let Err(e) = self.save_recovery() {
                    self.message = format!("Ошибка автосохранения · {e}")
                }
            }
            if self.recovery.prompt {
                Window::new("Сохранение эскиза").collapsible(false).show(ctx,|ui|{
                    ui.label("Копия включает проект, текущий ввод и до восьми шагов отмены и повтора.");
                    if ui.button("Сохранить отдельный черновик").clicked(){
                        match self.save_recovery(){Ok(())=>{self.message="Черновик сохранён. После выхода из эскиза откройте «Файл / Восстановить эскиз».".into();self.recovery.prompt=false},Err(e)=>self.message=e.to_string()}
                    }
                    if ui.button("Завершить и сохранить проект").clicked(){
                        self.finish_sketch();
                        if self.draft.is_none(){self.recovery.prompt=false;self.io(1)}
                    }
                    ui.label(&self.message);
                    if ui.button("Вернуться").clicked(){self.recovery.prompt=false}
                });
            }
        } else {
            self.recovery.next = None;
            self.recovery.prompt = false;
            if self.recovery.load {
                let mut open = true;
                let mut restore = None;
                Window::new("Открыть копию проекта с эскизом")
                    .open(&mut open)
                    .vscroll(true)
                    .show(ctx, |ui| {
                        ui.label("Восстановление откроет копию без перезаписи исходного файла.");
                        ui.small(folder().display().to_string());
                        let mut paths = Vec::new();
                        let mut dirs = vec![folder()];
                        #[cfg(not(feature = "manual-audit"))]
                        if let Some(base) = folder().parent().and_then(Path::parent) {
                            dirs.push(base.join("SolidarCAD").join("Drafts"));
                        }
                        for files in dirs.into_iter().filter_map(|dir| std::fs::read_dir(dir).ok()) {
                            paths.extend(files.flatten().map(|f| f.path()).filter(|p| {
                                p.extension().and_then(|x| x.to_str()) == Some("draft")
                            }));
                        }
                        paths.sort();
                        if paths.is_empty() {
                            ui.label("Нет сохранённых эскизов");
                        }
                        for p in paths.into_iter().rev() {
                            if ui
                                .button(p.file_stem().unwrap_or_default().to_string_lossy())
                                .clicked()
                            {
                                restore = Some(p)
                            }
                        }
                        ui.label(&self.recovery.status);
                    });
                self.recovery.load = open;
                if let Some(path) = restore {
                    match Recovery::read(&path) {
                        Err(e) => self.recovery.status = e.to_string(),
                        Ok((doc, d)) => {
                            if let Err(e) = self.restored_tab(doc, "Восстановлено.sldrcad")
                            {
                                self.recovery.status = e.to_string();
                                return;
                            }
                            if !self.begin_edit() { return; }
                            self.plane = d.spec.plane;
                            self.draft = Some(d);
                            self.shell.mode = WorkspaceMode::Model;
                            self.recovery.load = false;
                            self.message = "Восстановлена копия".into();
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn recover_new_plane_sketch_before_first_save() -> Result<()> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.doc = e.datum_trial("plane.offset", json!({"base":"XY","offset":12}), None)?;
    let name = e.doc.datum_planes().next().unwrap().0.to_owned();
    e.start_plane_sketch(&name);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("plane.draft");
    Recovery::take(&e.doc, e.draft.as_ref().unwrap()).save(&path)?;
    let (doc, d) = Recovery::read(&path)?;
    assert_eq!(d.support_name.as_deref(), Some(name.as_str()));
    assert_eq!(d.spec.mount, Some(doc.datum_planes().next().unwrap().1));
    Ok(())
}

#[cfg(test)]
#[test]
fn recover_arc_and_undo_without_touching_project() {
    let doc = Document::default();
    let mut d = Draft::new(Profile::default(), None);
    d.studio_start();
    d.track(false);
    let b = d.spec.book.as_mut().unwrap();
    let a = d.studio.as_mut().unwrap();
    a.one(b, "circle.center", json!({"center":[2,2],"radius":4}));
    d.sync_studio();
    d.track(false);
    let b = d.spec.book.as_mut().unwrap();
    let a = d.studio.as_mut().unwrap();
    a.choose("arc.three_point");
    a.command = "line".into();
    a.raw = r#"{"points":[[12,1],"#.into();
    a.pattern_count = ["N".into(), "3".into()];
    a.angle = 45.;
    a.palette.filters[2] = false;
    a.guide_distance = "W / 3".into();
    a.batch_values = Some(vec![("d1".into(), "W/2".into())]);
    a.point(b, [0., 0.]);
    a.point(b, [3., 4.]);
    assert!(d.unfinished());
    let path = std::env::temp_dir().join(format!("solidarcad-{}.draft", stamp().unwrap()));
    let save = Recovery::take(&doc, &d);
    save.save(&path).unwrap();
    save.save(&path).unwrap();
    let (base, mut draft) = Recovery::read(&path).unwrap();
    assert!(base.parts.is_empty());
    let studio = draft.studio.as_ref().unwrap();
    assert_eq!(studio.xy.len(), 2);
    assert_eq!(studio.command, "line");
    assert_eq!(studio.raw, r#"{"points":[[12,1],"#);
    assert_eq!(studio.pattern_count, ["N", "3"]);
    assert_eq!(studio.angle, 45.);
    assert!(!studio.palette.filters[2]);
    assert_eq!(studio.guide_distance, "W / 3");
    assert_eq!(studio.batch_values.as_ref().unwrap()[0].1, "W/2");
    draft.rewind(false);
    draft.sync_studio();
    assert!(draft.studio.unwrap().scene.lines.is_empty());
    std::fs::remove_file(path).unwrap();
}
