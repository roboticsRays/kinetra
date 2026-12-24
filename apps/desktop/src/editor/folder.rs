//! Folder projects are portable. Only names relative to the root are persisted.
use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
mod links;
mod team;
pub(super) mod shared;
pub(super) mod recovery;
pub(super) mod session;
pub(super) struct Usage {
    file: String,
    source: u64,
    name: String,
    model: u64,
    state: String,
}
#[cfg(test)]
mod tests;

const INDEX: &str = "project.sldrproj";
pub(super) const ASSEMBLY: &str = "Сборка.sldrcad";
const FIRST: &str = "Деталь 1.sldrcad";
const VERSION: &str = "solidarcad.project/1";

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: String,
    assembly: String,
    #[serde(default, skip_serializing_if="shared::Links::empty")]
    parameters: shared::Links,
    #[serde(flatten)]
    extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Link {
    pub file: String,
    // Source model IDs in instance order, independent of global assembly IDs.
    pub bodies: Vec<u64>,
    pub offset: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<u64>,
}

#[derive(Default)]
struct Tab {
    doc: Document,
    undo: Vec<Document>,
    redo: Vec<Document>,
    saved_revision: u64,
    baseline: Option<storage::Baseline>,
    checkpoint: recovery::Checkpoint,
    dirty: bool,
    camera: Camera,
    plane: usize,
}

pub(super) struct Project {
    pub(super) root: PathBuf,
    pub(super) names: Vec<String>,
    tabs: BTreeMap<String, Tab>,
    pub(super) shared: shared::State,
    team: team::Team,
}

pub(super) fn valid_name(s: &str) -> bool {
    let head = s.split('.').next().unwrap_or("").trim().to_uppercase();
    !head.is_empty()
        && s.trim() == s
        && !s.ends_with('.')
        && !s
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !matches!(head.as_str(), "CON" | "NUL" | "PRN" | "AUX")
        && !["COM", "LPT"].iter().any(|p| {
            head.strip_prefix(p)
                .is_some_and(|v| v.len() == 1 && v.as_bytes()[0].is_ascii_digit())
        })
}
fn cad_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    valid_name(name) && lower.ends_with(".sldrcad") && !lower.ends_with(".bak.sldrcad")
}
fn regular(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}
fn filename(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
}

impl Document {
    pub(super) fn bytes(&self) -> Result<Vec<u8>> {
        self.model_bytes(false)
    }
    pub(super) fn model_bytes(&self, parameter_workbook: bool) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec_pretty(&File {
            parameter_workbook,
            views: self.views.clone(),
            selected: self.selected,
            drawing: self.drawing.clone(),
            variables: self.variables.clone(),
            versions: self.versions.clone(),
            format: self.file_format().into(),
            sketches: self.stored_sketches(),
            hidden: self.stored_hidden(),
            profiles: self.stored_profiles(),
        })?;
        if bytes.len() > 32_000_000 {
            return Err("Файл CAD превышает 32 МБ".into());
        }
        Ok(bytes)
    }
}
impl Project {
    pub(super) fn assembly_tab(&self) -> Option<&Document> {
        self.tabs.get(ASSEMBLY).map(|tab| &tab.doc)
    }
    fn create(parent: &Path, name: &str, first: &Document, arduino: bool) -> Result<PathBuf> {
        if !valid_name(name) {
            return Err("Проверьте имя новой папки".into());
        }
        let root = std::path::absolute(parent.join(name))?;
        let empty = Document::default().bytes()?;
        let index = serde_json::to_vec_pretty(&Manifest {
            format: VERSION.into(),
            assembly: ASSEMBLY.into(),
            parameters: Default::default(),
            extra: Default::default(),
        })?;
        // Never reuse an existing directory, even if it appears empty.
        fs::create_dir(&root)
            .map_err(|e| format!("Не удалось создать папку {}. {e}", root.display()))?;
        first.create_model(&root.join(FIRST))?;
        project::write_file(&root.join(ASSEMBLY), &empty, false)?;
        if arduino {
            firmware::create_sketch(&root)?;
        }
        project::write_file(&root.join(INDEX), &index, false)?;
        Ok(root.join(FIRST))
    }
    fn open(root: PathBuf) -> Result<Self> {
        let mut project=Self::read_index(root)?;
        project.load_shared()?;
        project.team.read_locks(&project.root)?;
        Ok(project)
    }
    fn read_index(root: PathBuf) -> Result<Self> {
        let index = root.join(INDEX);
        if !regular(&index) || index.metadata()?.len() > shared::INDEX_LIMIT {
            return Err("Выберите папку с project.sldrproj или отдельный файл .sldrcad".into());
        }
        let bytes = fs::read(&index)?;
        let info: Manifest = serde_json::from_slice(&bytes)?;
        if info.format != VERSION || info.assembly != ASSEMBLY {
            return Err("Неизвестный формат проекта".into());
        }
        storage::journal::ensure_clean(&root)?;
        let mut project = Self {
            root,
            names: vec![],
            tabs: Default::default(),
            shared: shared::State::new(info, storage::digest(&bytes)),
            team: Default::default(),
        };
        project.scan()?;
        Ok(project)
    }
    pub(super) fn scan(&mut self) -> Result<()> {
        let mut names = vec![];
        for entry in fs::read_dir(&self.root)? {
            let item = entry?;
            if item.file_type()?.is_file()
                && let Ok(s) = item.file_name().into_string()
                && cad_name(&s)
            {
                names.push(s);
            }
        }
        for (name, t) in &self.tabs {
            if t.dirty && !names.contains(name) {
                names.push(name.clone());
            }
        }
        names.sort_by_key(|s| (s != ASSEMBLY, s.to_lowercase()));
        self.names = names;
        Ok(())
    }
    fn path(&self, name: &str) -> Result<String> {
        if !self.names.iter().any(|s| s == name)
            || !cad_name(name)
            || !regular(&self.root.join(name))
        {
            return Err(format!("В проекте отсутствует файл {name}").into());
        }
        Ok(self.root.join(name).display().to_string())
    }
    fn new_part(&mut self, name: &str, doc: &Document) -> Result<()> {
        if !cad_name(name) || name.to_lowercase() == ASSEMBLY.to_lowercase() {
            return Err("Укажите допустимое имя детали".into());
        }
        doc.create_model(&self.root.join(name))?;
        self.scan()
    }
}
pub(super) fn resolve_project(source: &str) -> Result<Option<(Project, String)>> {
    let path = std::path::absolute(source.trim())?;
    let parent = path.parent().unwrap_or(&path);
    let dir = path.is_dir();
    let index = filename(source).eq_ignore_ascii_case(INDEX);
    if !dir && !index && !(cad_name(filename(source)) && regular(&parent.join(INDEX))) {
        return Ok(None);
    }
    let root = if dir { path } else { parent.to_owned() };
    let p = Project::open(root)?;
    let name = if dir || index { ASSEMBLY } else { filename(source) };
    let target = p.path(name)?;
    Ok(Some((p, target)))
}

impl Editor {
    pub(super) fn has_pending_changes(&self) -> bool {
        self.project.dirty
            || self.code.dirty()
            || self
                .folder
                .as_ref()
                .is_some_and(|p| p.shared.dirty || p.tabs.values().any(|t| t.dirty))
    }
    pub(super) fn project_location(&self) -> String {
        self.folder
            .as_ref()
            .map_or_else(|| self.path.clone(), |p| p.root.display().to_string())
    }
    pub(super) fn save_all(&mut self) -> Result<()> {
        if self.folder.is_none() || self.draft.is_some() {
            return Err("Сначала завершите эскиз и откройте проект".into());
        }
        let (_guards, deferred) = self.save_locks()?;
        let p = self.folder.as_mut().unwrap();
        let mut save = storage::Batch::default();
        let shared_state = p.shared.stage(&p.root, &mut save)?;
        let mut stage = |path: &Path, doc: &Document, baseline: &Option<storage::Baseline>| -> Result<_> {
            let hash = baseline.as_ref().and_then(|b| b.expected(path))
                .ok_or("Неизвестна версия файла на диске. Сохраните отдельную копию.")?;
            if deferred.contains(filename(&path.to_string_lossy())) {
                save.depend_on(path.to_owned(), hash);
                return Ok(baseline.as_ref().unwrap().clone());
            }
            if p.shared.contains(filename(&path.to_string_lossy())) {
                return p.shared.stage_member(&mut save, path, doc, baseline.as_ref().unwrap(), hash);
            }
            doc.stage_model(&mut save, path, Some(hash), baseline.as_ref())
        };
        let active = self.project.dirty
            .then(|| stage(Path::new(&self.path), &self.doc, &self.baseline))
            .transpose()?;
        let mut tabs = Vec::new();
        for (name, t) in &mut p.tabs {
            if t.dirty {
                let state = stage(&p.root.join(name), &t.doc, &t.baseline)?;
                tabs.push((t, state));
            }
        }
        let programs = self.code.stage_project(&mut save)?;
        save.commit_project(&p.root)?;
        p.shared.saved(shared_state);
        self.sessions.saved();
        self.code.finish_project(programs);
        for (t, state) in tabs {
            t.baseline = Some(state);
            t.checkpoint.finish();
            t.saved_revision = t.doc.revision;
            t.dirty = false;
        }
        if let Some(state) = active {
            self.baseline = Some(state);
            self.checkpoint.finish();
            self.saved_revision = self.doc.revision;
            self.project.saved();
            self.remember(self.project_location());
        }
        self.release_idle_edits();
        Ok(())
    }
    pub(super) fn save_all_ui(&mut self) -> bool {
        match self.save_all() {
            Ok(()) => {
                self.message = "Все файлы проекта сохранены".into();
                true
            }
            Err(e) => {
                self.message = e.to_string();
                false
            }
        }
    }
    pub(super) fn restored_tab(&mut self, doc: Document, name: &str) -> Result<()> {
        if let Some(p) = self.folder.as_mut() {
            let mut file = name.to_owned();
            for i in 2.. {
                if !p.root.join(&file).try_exists()? {
                    break;
                }
                file = format!("{} {i}.sldrcad", stem(name));
            }
            p.new_part(&file, &doc)?;
            self.switch_tab(&file)?;
        } else {
            self.change(doc);
            self.path = name.into();
            self.baseline = None;
        }
        Ok(())
    }
    pub(super) fn is_assembly(&self) -> bool {
        self.folder.is_some() && filename(&self.path) == ASSEMBLY
    }
    pub(super) fn output_path(&self, suffix: &str, fallback: &str) -> String {
        self.folder.as_ref().map_or_else(
            || fallback.to_owned(),
            |p| {
                p.root
                    .join(format!("{}{suffix}", stem(&self.path)))
                    .display()
                    .to_string()
            },
        )
    }
    pub(super) fn save_copy(&mut self, path: &str) -> Result<()> {
        if !cad_name(filename(path)) {
            return Err("Укажите новое имя файла .sldrcad".into());
        }
        self.doc.create_model(Path::new(path))?;
        if let Some(p) = &mut self.folder {
            p.scan()?;
        }
        Ok(())
    }
    pub(super) fn load_workspace(&mut self, source: &str, destination: &str) -> Result<()> {
        if !source.is_empty() && source==destination {
            let path=std::path::absolute(source.trim())?;
            let root=if path.is_dir(){path.as_path()}else{path.parent().unwrap_or(&path)};
            if root.join(INDEX).is_file() && storage::journal::pending(root) {
                self.model_recovery.interrupted=Some((root.to_owned(),source.to_string()));
                self.model_recovery.problem.clear();
                storage::journal::ensure_clean(root)?;
            }
        }
        let mut target = destination.to_string();
        let mut folder = None;
        let mut code = firmware::Program::default();
        let mut baseline = None;
        let mut pending = false;
        let doc = if source.is_empty() {
            Document::default()
        } else {
            if source == destination && let Some((mut p, file)) = resolve_project(source)? {
                target = file;
                code = firmware::Program::from_project(&p.root)?;
                let doc = if let Some(tab) = p.tabs.remove(filename(&target)) {
                    baseline = tab.baseline;
                    pending = tab.dirty;
                    tab.doc
                } else {
                    let (doc, state) = File::open_disk(&target)?;
                    baseline = Some(state);
                    doc
                };
                folder = Some(p);
                doc
            } else {
                if !source.to_lowercase().ends_with(".sldrcad") {
                    return Err("Выберите файл .sldrcad или папку проекта".into());
                }
                let (doc, state) = File::open_tracked(source)?;
                if source == destination { baseline = Some(state); }
                doc
            }
        };
        // Finish validating every file before changing the current workspace.
        self.sessions.switch();
        self.folder = folder;
        self.code = code;
        let plane = doc.selected.map_or(0, |i| doc.parts[i].spec.plane);
        self.activate(
            target,
            Tab {
                doc,
                baseline,
                dirty: pending,
                plane,
                ..Default::default()
            },
        );
        self.go_home();
        if let Some(p) = &self.folder && !p.shared.warning.is_empty() {
            self.message = p.shared.warning.clone();
        }
        if self.doc.home_zoom().is_some() && self.doc.parts.len()>1{self.clear_model_selection();}
        if !source.is_empty() && source == destination {
            self.remember(self.project_location());
        }
        Ok(())
    }
    fn activate(&mut self, path: String, t: Tab) {
        self.uses_report = None;
        self.nav.switch_document();
        self.reset_solid_ui();
        self.step_list = None;
        self.step_copy.clear();
        self.model_tool = None;
        self.cancel_model_tool();
        self.last_sketch = None;
        self.sketch_overlay = Default::default();
        self.path = path;
        self.doc = t.doc;
        self.undo = t.undo;
        self.redo = t.redo;
        self.saved_revision = t.saved_revision;
        self.baseline = t.baseline;
        self.checkpoint = t.checkpoint;
        self.plane = t.plane;
        self.camera = t.camera;
        self.project = Default::default();
        self.project.dirty = t.dirty;
        self.assembly = Default::default();
        self.sheet = Default::default();
        self.config_panel = None;
        self.parameter_panel = None;
        if let Some(p) = &mut self.folder { p.shared.close_setup(); }
        self.controls = Default::default();
        self.face = None;
        self.texture = None;
        self.solo = false;
        self.shell.save_path = None;
        #[cfg(windows)]
        { self.shell.save_picker = Default::default(); }
        self.shell.target = None;
        self.shell.tree_filter.clear();
        self.shell.hide_left = false;
        self.shell.hide_right = false;
        self.message.clear();
        self.export = self.output_path(".step", "Тело.step");
        self.navigate(WorkspaceMode::Model);
    }
    pub(super) fn switch_tab(&mut self, name: &str) -> Result<()> {
        if self.draft.is_some() {
            return Err("Сначала завершите эскиз".into());
        }
        let current = filename(&self.path).to_owned();
        if current == name {
            self.navigate(WorkspaceMode::Model);
            return Ok(());
        }
        let p = self.folder.as_mut().ok_or("Нет проекта")?;
        let path = if p.tabs.contains_key(name) {
            p.root.join(name).display().to_string()
        } else {
            p.path(name)?
        };
        let tab = if let Some(tab) = p.tabs.remove(name) {
            tab
        } else {
            let (doc, state) = File::open_tracked(&path)?;
            let plane = doc.selected.map_or(0, |i| doc.parts[i].spec.plane);
            Tab {
                doc,
                baseline: Some(state),
                plane,
                ..Default::default()
            }
        };
        p.tabs.insert(
            current,
            Tab {
                doc: std::mem::take(&mut self.doc),
                undo: std::mem::take(&mut self.undo),
                redo: std::mem::take(&mut self.redo),
                camera: self.camera,
                plane: self.plane,
                dirty: self.project.dirty,
                saved_revision: self.saved_revision,
                baseline: self.baseline.take(),
                checkpoint: std::mem::take(&mut self.checkpoint),
            },
        );
        self.activate(path, tab);
        self.release_idle_edits();
        if name == ASSEMBLY && let Some(p) = &mut self.folder {
            p.team.refresh_assembly();
        }
        Ok(())
    }
    fn insert_file(&mut self, name: &str) -> Result<()> {
        if name == ASSEMBLY {
            return Err("Нельзя вставить сборку в себя".into());
        }
        let p = self.folder.as_ref().ok_or("Нет проекта")?;
        let path = p.path(name)?;
        let input = if filename(&self.path) == name {
            self.doc.clone()
        } else if let Some(tab) = p.tabs.get(name).filter(|tab| tab.dirty) {
            tab.doc.clone()
        } else {
            File::load(&path)?
        };
        let mut assembly = if self.is_assembly() {
            self.doc.clone()
        } else if let Some(tab) = p.tabs.get(ASSEMBLY) {
            tab.doc.clone()
        } else {
            File::load(&p.path(ASSEMBLY)?)?
        };
        assembly.append_components(input, Some(name))?;
        let join_shared = p.shared.contains(name) && !p.shared.contains(ASSEMBLY);
        if join_shared { self.prepare_linked_assembly(&mut assembly)?; }
        self.switch_tab(ASSEMBLY)?;
        self.take_edit()?;
        let revision=self.doc.revision;
        // Appending a source can rebuild earlier components with a larger
        // parameter table. It cannot edit their source geometry. Preserve
        // existing local overrides without marking these rebuilds as edits.
        self.change_model(assembly, false);
        if self.doc.revision==revision {return Err(self.message.clone().into());}
        if join_shared { self.link_new_assembly()?; }
        self.message = format!("Добавлено в сборку · {}", stem(name));
        Ok(())
    }
    fn refresh_instance(&mut self) -> Result<()> {
        self.refresh_links(Some(self.doc.selected.ok_or("Выберите компонент")?))?;
        Ok(())
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Action {
    Create,
    Open,
    Part,
    Import,
}
pub(super) struct Form {
    #[cfg(windows)]
    picker: native_files::Picker,
    #[cfg(windows)]
    project_directory: bool,
    step_files: bool,
    extensions: Option<&'static [&'static str]>,
    action: Action,
    name: String,
    pub(super) path: String,
    include: bool,
    discard: bool,
    arduino: bool,
    pub(super) error: String,
    browse: bool,
    entries: Vec<(String, bool)>,
}
impl Form {
    pub(super) fn exchange_picker(path: String, extensions: &'static [&'static str]) -> Self {
        let mut f = Self::new(Action::Import, path);
        f.extensions = Some(extensions);
        #[cfg(not(windows))]
        {
            let dir = PathBuf::from(&f.path);
            if dir.is_dir() {
                if let Err(err) = f.browse_to(&dir) { f.error = err.to_string(); }
            }
        }
        f
    }
    pub(super) fn model_picker(path: String, step_files: bool) -> Self {
        Self { step_files, ..Self::new(Action::Import, path) }
    }
    fn new(action: Action, path: String) -> Self {
        Self {
            #[cfg(windows)]
            picker: Default::default(),
            #[cfg(windows)]
            project_directory: false,
            step_files: false,
            extensions: None,
            action,
            path,
            name: String::new(),
            include: false,
            discard: false,
            arduino: true,
            error: String::new(),
            browse: false,
            entries: vec![],
        }
    }
    fn browse_to(&mut self, folder: &Path) -> Result<()> {
        let mut files = vec![];
        for item in fs::read_dir(folder)?.flatten() {
            let Ok(t) = item.file_type() else { continue };
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            if t.is_dir()
                || (self.action != Action::Create
                    && t.is_file()
                    && if let Some(exts) = self.extensions {
                        name.rsplit_once('.').is_some_and(|(_, x)| exts.iter().any(|e| x.eq_ignore_ascii_case(e)))
                    } else if self.step_files {
                        matches!(name.to_lowercase().rsplit('.').next(), Some("step" | "stp"))
                    } else { cad_name(&name) || self.action == Action::Open && (name == INDEX || exchange::supported(Path::new(&name))) })
            {
                files.push((name, t.is_dir()));
            }
        }
        files.sort_by_key(|(name, dir)| (!dir, name.to_lowercase()));
        self.entries = files;
        self.path = folder.display().to_string();
        self.browse = true;
        self.error.clear();
        Ok(())
    }
    #[cfg(windows)]
    fn pick(&mut self, ctx: &Context) -> Result<()> {
        use native_files::Kind;
        let kind = match self.action {
            Action::Create => Kind::Parent,
            Action::Open if self.project_directory => Kind::ProjectFolder,
            Action::Open => Kind::Open,
            _ => Kind::Import(self.extensions.unwrap_or(if self.step_files {
                &["step", "stp"]
            } else {
                &["sldrcad"]
            })),
        };
        self.picker.start(ctx, kind, &self.path)
    }
    pub(super) fn choose(&mut self, ui: &mut Ui) {
        #[cfg(windows)]
        if let Some(result) = self.picker.poll() {
            match result {
                Ok(Some(file)) => {
                    if self.action == Action::Import && self.name.is_empty() {
                        self.name = stem(&file).to_owned();
                    }
                    self.path = file;
                    self.error.clear();
                    self.browse = false;
                }
                Ok(None) => {}
                Err(e) => self.error = e.to_string(),
            }
        }
        let mut next = None;
        ui.horizontal(|ui| {
            if ui
                .add(TextEdit::singleline(&mut self.path).desired_width((ui.available_width()-88.).clamp(72.,364.)))
                .changed()
            {
                self.browse = false;
            }
            if ui.button("Обзор…").clicked() {
                #[cfg(windows)]
                if let Err(e) = self.pick(ui.ctx()) {
                    self.error = e.to_string();
                }
                #[cfg(not(windows))]
                {
                    let p = if self.path.trim().is_empty() {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    } else {
                        std::path::absolute(self.path.trim()).unwrap_or_else(|_| PathBuf::from(self.path.trim()))
                    };
                    next = p.ancestors().find(|dir| dir.is_dir()).map(Path::to_owned);
                }
            }
        });
        if self.browse {
            let dir = PathBuf::from(&self.path);
            ScrollArea::vertical()
                .id_salt("folder-picker")
                .max_height(172.)
                .show(ui, |ui| {
                    if let Some(parent) = dir.parent()
                        && ui.button("..   На уровень выше").clicked()
                    {
                        next = Some(parent.to_owned());
                    }
                    for (file, is_dir) in &self.entries {
                        if ui
                            .selectable_label(
                                false,
                                if *is_dir {
                                    format!("[ {file} ]")
                                } else {
                                    file.clone()
                                },
                            )
                            .clicked()
                        {
                            let p = dir.join(file);
                            if *is_dir {
                                next = Some(p);
                            } else {
                                self.path = p.display().to_string();
                                self.browse = false;
                                if self.action == Action::Import && self.name.is_empty() {
                                    self.name = stem(file).to_owned();
                                }
                            }
                        }
                    }
                });
        }
        if let Some(p) = next
            && let Err(e) = self.browse_to(&p)
        {
            self.error = e.to_string();
        }
    }
}
impl Editor {
    pub(super) fn start_directory(&self) -> String {
        let p = self
            .folder
            .as_ref()
            .and_then(|f| f.root.parent().map(Path::to_owned))
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(|p| PathBuf::from(p).join("Documents"))
                    .filter(|p| p.is_dir())
            })
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        p.display().to_string()
    }
    pub(super) fn new_form(&mut self) {
        let mut f = Form::new(Action::Create, self.start_directory());
        f.include =
            self.folder.is_none() && (!self.doc.parts.is_empty() || !self.doc.sketches.is_empty()
                || !self.doc.views.meshes.is_empty());
        self.project_form = Some(f);
    }
    #[cfg(windows)]
    pub(super) fn open_project_folder(&mut self) {
        let mut f = Form::new(Action::Open, self.start_directory());
        f.project_directory = true;
        self.project_form = Some(f);
    }
    pub(super) fn open_form(&mut self) {
        #[cfg(windows)]
        {
            let path = self.folder.as_ref().map(|p| p.root.display().to_string())
                .or_else(|| self.baseline.as_ref().map(|_| self.path.clone()))
                .unwrap_or_default();
            self.project_form = Some(Form::new(Action::Open, path));
        }
        #[cfg(not(windows))]
        {
            let mut f = Form::new(Action::Open, self.start_directory());
            let _ = f.browse_to(&PathBuf::from(&f.path));
            self.project_form = Some(f);
        }
    }
    fn needs_discard(&self, f: &Form) -> bool {
        self.has_pending_changes() && !(f.include && self.folder.is_none() && !self.code.dirty())
    }
    fn apply_form(&mut self, f: &Form) -> Result<()> {
        let name = f.name.trim();
        let path = Path::new(f.path.trim().trim_matches('"'));
        match f.action {
            Action::Create => {
                if self.needs_discard(f) && !f.discard {
                    return Err(
                        "Сохраните изменения или подтвердите закрытие текущих файлов.".into(),
                    );
                }
                if !path.is_dir() {
                    return Err("Укажите существующую родительскую папку".into());
                }
                let empty = Document::default();
                let first = if f.include { &self.doc } else { &empty };
                let file = Project::create(path, name, first, f.arduino)?
                    .display()
                    .to_string();
                self.load_workspace(&file, &file)?;
            }
            Action::Open => {
                if path.is_file() && exchange::supported(path) {
                    self.start_exchange("exchange", Some(path.to_owned()), None);
                    return Ok(());
                }
                if !path.exists() {
                    return Err("Папка или файл не найдены".into());
                }
                let file = path.display().to_string();
                let absolute = std::path::absolute(path)?;
                if let Some(p) = &self.folder
                    && absolute.parent() == Some(&p.root)
                    && cad_name(filename(&file))
                {
                    self.switch_tab(filename(&file))?;
                } else if self.has_pending_changes() {
                    self.request_switch(file.clone(), file);
                } else {
                    self.load_workspace(&file, &file)?;
                }
            }
            Action::Part | Action::Import => {
                let part = if f.action == Action::Import {
                    File::load(path.to_str().ok_or("Проверьте путь")?)?
                } else {
                    Document::default()
                };
                let name = if name.is_empty() && f.action == Action::Import {
                    path.file_name()
                        .and_then(|v| v.to_str())
                        .unwrap_or_default()
                } else {
                    name
                };
                let file = if name.to_lowercase().ends_with(".sldrcad") {
                    name.to_owned()
                } else {
                    format!("{name}.sldrcad")
                };
                self.folder
                    .as_mut()
                    .ok_or("Нет папки проекта")?
                    .new_part(&file, &part)?;
                self.switch_tab(&file)?;
            }
        }
        Ok(())
    }
    pub(super) fn folder_dialog(&mut self, ctx: &Context) {
        self.usage_dialog(ctx);
        let Some(mut f) = self.project_form.take() else {
            return;
        };
        #[cfg(windows)]
        if f.action == Action::Open && (f.error.is_empty() || f.picker.active()) {
            if let Err(e) = f.pick(ctx) {
                f.error = e.to_string();
            } else {
                match f.picker.poll() {
                    None => {
                        self.project_form = Some(f);
                        return;
                    }
                    Some(Ok(None)) => return,
                    Some(Ok(Some(path))) => {
                        f.path = path;
                        match self.apply_form(&f) {
                            Ok(()) => return,
                            Err(e) => f.error = e.to_string(),
                        }
                    }
                    Some(Err(e)) => f.error = e.to_string(),
                }
            }
        }
        let (heading, ok) = match f.action {
            Action::Create => ("Создать проект", "Создать"),
            Action::Open => ("Открыть проект или модель", "Открыть"),
            Action::Part => ("Новая деталь", "Создать"),
            Action::Import => ("Добавить копию модели", "Добавить"),
        };
        let mut apply = false;
        let mut cancel = false;
        let modal = Modal::new(Id::new("folder-form")).show(ctx, |ui| {
            ui.set_width(460.);
            title(ui, heading);
            if f.action != Action::Open {
                ui.label(match f.action {
                    Action::Create => "Имя папки проекта",
                    Action::Import => "Новое имя детали (необязательно)",
                    _ => "Имя детали",
                });
                let r = ui.add(
                    TextEdit::singleline(&mut f.name)
                        .desired_width(f32::INFINITY)
                        .hint_text(if f.action == Action::Create {
                            "Робот"
                        } else {
                            "Кронштейн"
                        }),
                );
                apply = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            }
            if f.action != Action::Part {
                ui.label(match f.action {
                    Action::Create => "Родительская папка",
                    Action::Open => "Папка проекта, SLDRPROJ, SLDRCAD, STEP, STP или STL",
                    _ => "Исходный файл .sldrcad",
                });
                f.choose(ui);
            }
            if f.action == Action::Create {
                ui.checkbox(&mut f.arduino, "Добавить программу Arduino");
                if !self.doc.parts.is_empty() || !self.doc.sketches.is_empty()
                    || !self.doc.views.meshes.is_empty() {
                    ui.checkbox(
                        &mut f.include,
                        "Скопировать текущую модель как первую деталь",
                    );
                }
                ui.small("В новой папке появятся Деталь 1.sldrcad и Сборка.sldrcad.");
            }
            if f.action == Action::Create && self.needs_discard(&f) {
                if self.folder.is_some() && ui.button("Сохранить текущий проект").clicked()
                {
                    f.error = self
                        .save_all()
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_default();
                }
                ui.checkbox(&mut f.discard, "Закрыть текущие вкладки без сохранения");
            } else {
                f.discard = false;
            }
            if !f.error.is_empty() {
                ui.colored_label(ui.colors().error, &f.error);
            }
            ui.separator();
            ui.horizontal(|ui| {
                apply |= ui.add(primary(ok)).clicked();
                cancel = ui.button("Отмена").clicked();
            });
        });
        if cancel || modal.should_close() {
            return;
        }
        if apply {
            match self.apply_form(&f) {
                Ok(()) => return,
                Err(e) => f.error = e.to_string(),
            }
        }
        self.project_form = Some(f);
    }
    // egui resolves Tab focus before update(). Consume document navigation
    // while focus still belongs to the widget from the previous frame.
    pub(super) fn document_shortcuts(&mut self, ctx: &Context, raw: &mut RawInput) {
        if !raw.focused
            || raw.events.contains(&Event::WindowFocused(false))
            || self.mode() != WorkspaceMode::Model
            || self.pull.is_some()
            || self.picking_plane
            || self.project_form.is_some()
            || self.exchange.is_some()
            || self.project.switch.is_some()
            || self.folder.as_ref().is_none_or(|p| p.names.len() < 2)
            || ctx.memory(|m| {
                m.any_popup_open() || m.top_modal_layer().is_some() || m.focused().is_some()
            })
        {
            return;
        }
        raw.events.retain(|event| {
            let Event::Key {
                key: Key::Tab,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if !(modifiers.command || modifiers.ctrl) || modifiers.alt {
                return true;
            }
            if *repeat {
                return false;
            }
            let Some(p) = &self.folder else { return true };
            let Some(index) = p.names.iter().position(|v| v == filename(&self.path)) else {
                return true;
            };
            let count = p.names.len();
            let next =
                p.names[(index + if modifiers.shift { count - 1 } else { 1 }) % count].clone();
            if let Err(e) = self.switch_tab(&next) {
                self.message = e.to_string();
            }
            ctx.request_repaint();
            false
        });
    }
    pub(super) fn document_tabs(&mut self, ctx: &Context) {
        let show_selector = self.mode() != WorkspaceMode::Model || self.sk_ui.classic;
        TopBottomPanel::top("documents")
            .frame(panel_frame(ctx, if show_selector { 0 } else { 4 }))
            .show(ctx, |ui| {
                if show_selector {
                    ui.horizontal(|ui| {
                        let height = if ctx.screen_rect().height() < 940. { 50. } else { 88. };
                        self.workspace_selector(ui, height);
                        self.document_row(ui);
                    });
                } else {
                    self.document_row(ui);
                }
            });
    }
    fn document_row(&mut self, ui: &mut Ui) {
        ScrollArea::horizontal()
            .id_salt("open-documents")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(6.);
                    if self.folder.is_some() {
                        self.team_button(ui);
                    }
                    if let Some(p) = &self.folder {
                        let root = p.root.clone();
                        let tabs = p
                            .names
                            .iter()
                            .map(|name| {
                                let active = filename(&self.path) == name;
                                let dirty = if active {
                                    self.project.dirty
                                } else {
                                    p.tabs.get(name).is_some_and(|t| t.dirty)
                                };
                                let owner = p.team.external(name).map(str::to_owned);
                                (name.clone(), active, dirty, owner, p.team.owns(name))
                            })
                            .collect::<Vec<_>>();
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
                        icon(ui, "FolderOpen", icon_rect);
                        ui.menu_button(
                            RichText::new(filename(&root.display().to_string()))
                                .strong()
                                .color(ui.colors().accent),
                            |ui| {
                                ui.label(root.display().to_string());
                                ui.separator();
                                if ui.button("Новая деталь…").clicked() {
                                    self.project_form =
                                        Some(Form::new(Action::Part, String::new()));
                                    ui.close_menu();
                                }
                                if ui.button("Добавить файл CAD…").clicked() {
                                    self.show_import();
                                    ui.close_menu();
                                }
                                if ui.link("Сборки и сопряжения · инструкция").clicked() {
                                    self.shell.guide.assembly();
                                    ui.close_menu();
                                }
                                if ui.button("Обновить список файлов").clicked()
                                {
                                    if let Err(e) = self.folder.as_mut().unwrap().scan() {
                                        self.message = e.to_string();
                                    }
                                    ui.close_menu();
                                }
                                if self.mode() != WorkspaceMode::Code {
                                    if ui.button("Создать проект…").clicked() {
                                        self.new_form();
                                        ui.close_menu();
                                    }
                                    if ui.button("Открыть…").clicked() {
                                        self.open_form();
                                        ui.close_menu();
                                    }
                                }
                            },
                        );
                        ui.separator();
                        for (name, active, dirty, owner, mine) in tabs {
                            let mut caption = format!("{}{}", stem(&name), if dirty { " *" } else { "" });
                            if let Some(who)=&owner {caption.push_str(&format!(" · {who}"));}
                            else if mine {caption.push_str(" · вы");}
                            let hint=owner.map_or_else(||name.clone(),|who| format!("{name} · только просмотр, редактирует {who}"));
                            if ui
                                .selectable_label(
                                    active && self.mode() == WorkspaceMode::Model,
                                    caption,
                                )
                                .on_hover_text(hint)
                                .clicked()
                                && let Err(e) = self.switch_tab(&name)
                            {
                                self.message = e.to_string();
                            }
                        }
                        if ui.button("+ Деталь").clicked() {
                            self.project_form = Some(Form::new(Action::Part, String::new()));
                        }
                        if ui.button("Добавить CAD…").clicked() {
                            self.show_import();
                        }
                    } else {
                        if self.mode() != WorkspaceMode::Code {
                            if ui.add(primary("+ Создать проект")).clicked() {
                                self.new_form();
                            }
                            if ui.button("Открыть…").clicked() {
                                self.open_form();
                            }
                            ui.separator();
                        }
                        if ui
                            .selectable_label(self.mode() == WorkspaceMode::Model, stem(&self.path))
                            .clicked()
                        {
                            self.navigate(WorkspaceMode::Model);
                        }
                    }
                    ui.separator();
                    if (self.mode() == WorkspaceMode::Drawing
                        || self.doc.drawing != drawing::Settings::default())
                        && ui
                            .selectable_label(self.mode() == WorkspaceMode::Drawing, "Чертёж")
                            .on_hover_text(format!("Чертёж · {}", stem(&self.path)))
                            .clicked()
                    {
                        self.navigate(WorkspaceMode::Drawing);
                    }
                    let label = if self.code.dirty() {
                        "Arduino *"
                    } else {
                        "Arduino"
                    };
                    if ui
                        .selectable_label(self.mode() == WorkspaceMode::Code, label)
                        .clicked()
                    {
                        self.navigate(WorkspaceMode::Code);
                    }
                });
            });
    }
    pub(super) fn show_import(&mut self) {
        #[cfg(windows)]
        { self.project_form = Some(Form::new(Action::Import, String::new())); }
        #[cfg(not(windows))]
        {
            let mut f = Form::new(Action::Import, self.start_directory());
            let _ = f.browse_to(&PathBuf::from(&f.path));
            self.project_form = Some(f);
        }
    }
    pub(super) fn project_guide(&mut self, ui: &mut Ui) {
        if self.is_assembly() {
            heading(ui, "ДЕТАЛИ ПРОЕКТА");
            ui.label("Выберите файл для вставки в сборку.");
            for name in self.folder.as_ref().unwrap().names.clone() {
                if name != ASSEMBLY
                    && ui.button(format!("+  {}", stem(&name))).clicked()
                    && let Err(e) = self.insert_file(&name)
                {
                    self.message = e.to_string();
                }
            }
            ui.separator();
            ui.label("Для размещения выберите тело и откройте «Компоненты» или «Сопряжения».");
        } else {
            heading(ui, "НОВАЯ ДЕТАЛЬ");
            ui.label("1. Создайте эскиз на XY, XZ или YZ.");
            ui.label("2. Замкните контур и завершите эскиз.");
            ui.label("3. Нажмите «Выдавливание» и выберите область.");
            ui.label("4. Выберите «В сборку» или «Создать чертёж».");
        }
        ui.separator();
        if ui.button("Добавить файл CAD…").clicked() {
            self.show_import();
        }
        if ui.button("Открыть Arduino").clicked() {
            self.navigate(WorkspaceMode::Code);
        }
    }
    pub(super) fn parts_card(&mut self, ui: &mut Ui) {
        if let Some(p) = &self.folder {
            for name in p.names.clone() {
                if name == ASSEMBLY {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.label(stem(&name));
                    if self.is_assembly()
                        && ui.button("Вставить").clicked()
                        && let Err(e) = self.insert_file(&name)
                    {
                        self.message = e.to_string();
                    }
                });
            }
            if ui.button("Добавить CAD…").clicked() {
                self.show_import();
            }
        } else {
            ui.small("Откройте проект для вставки файлов в сборку");
        }
    }
    pub(super) fn assembly_tools(&mut self, ui: &mut Ui) {
        self.module_controls(ui);
        if self.folder.is_none() {
            return;
        }
        bank(ui, "СБОРКА", |ui| {
            if self.is_assembly() {
                let compact = ui.ctx().screen_rect().width() < 1380.;
                menu::menu_custom_button(
                    ui,
                    Button::new(
                        RichText::new(if compact {
                            "Вставить"
                        } else {
                            "Вставить деталь"
                        })
                        .strong()
                        .color(ui.colors().accent),
                    )
                    .min_size(vec2(if compact { 78. } else { 122. }, 50.))
                    .fill(ui.colors().active),
                    |ui| {
                        ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                            for file in self.folder.as_ref().unwrap().names.clone() {
                                if file != ASSEMBLY && ui.button(stem(&file)).clicked() {
                                    if let Err(e) = self.insert_file(&file) {
                                        self.message = e.to_string();
                                    }
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui.button("Добавить CAD…").clicked() {
                            self.show_import();
                            ui.close_menu();
                        }
                    },
                );
                if tool(ui, "RefreshCw", "Обновить деталь", false)
                    .on_hover_text("Обновить выбранный экземпляр из файла проекта")
                    .clicked()
                {
                    self.message = match self.refresh_instance() {
                        Ok(()) => "Деталь обновлена".into(),
                        Err(e) => e.to_string(),
                    };
                }
                if tool(ui, "Boxes", "Сопряжения", self.assembly.open).clicked() {
                    self.assembly.open ^= true;
                }
                if tool(ui, "Layers", "Компоненты", self.project.table).clicked() {
                    self.project.table ^= true;
                }
            } else if tool(ui, "Boxes", "В сборку", false)
                .on_hover_text("Вставить все тела текущего файла в сборку")
                .clicked()
            {
                self.send_assembly();
            }
        });
    }
}

impl Editor{
    pub(in crate::editor) fn send_assembly(&mut self){
        let name=filename(&self.path).to_owned();
        if let Err(e)=self.insert_file(&name){self.message=e.to_string();}
    }
}
