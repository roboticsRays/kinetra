//! Local source tabs. No connection or hardware access is initiated by the editor.
use super::*;
use std::path::Path;
use workspace::*;

mod bridge;
mod drive;
mod rover;
mod examples;
mod modules;
pub(super) use modules::Rack;
mod lab;
mod placement;
mod simulation;
use lab::Lab;
pub(super) use lab::{DRIVER, STRIP, nominal};
use solidarcad_firmware::Scene;

impl Editor {
    pub(crate) fn open_simulation(&mut self, path: Option<&str>) {
        self.open_arduino(path);
        self.navigate(WorkspaceMode::Sim);
    }

    pub(crate) fn open_arduino(&mut self, path: Option<&str>) {
        if let Some(path) = path {
            if path.ends_with(".ino") {
                match Source::read(Path::new(path)) {
                    Ok(file) => {
                        self.code.files = vec![file];
                        self.code.select(0);
                    }
                    Err(e) => {
                        self.code.log = format!("Не открыт {path}. {e}");
                        self.code.show_files = true;
                    }
                }
            } else {
                self.open_project(path);
                if self.folder.is_none() {
                    self.code.log = format!("Не открыт проект {path}. {}", self.message)
                }
            }
        }
        self.navigate(WorkspaceMode::Code);
    }
}

const STARTER: &str = "void setup() {\n}\n\nvoid loop() {\n}\n";
#[cfg(test)]
const BLINK: &str = include_str!("../../../../examples/Blink/Blink.ino");
pub(super) fn create_sketch(root: &Path) -> Result<()> {
    let dir = root.join("Arduino");
    std::fs::create_dir(&dir)?;
    project::write_file(&dir.join("Arduino.ino"), STARTER.as_bytes(), false)?;
    project::write_file(
        &dir.join("Arduino.sldrcircuit"),
        Scene::default().encode()?.as_bytes(),
        false,
    )
}

struct Source {
    path: String,
    text: String,
    saved: String,
    on_disk: bool,
    lab: Option<Box<Lab>>,
}
impl Source {
    fn new(path: &str, text: &str) -> Self {
        Self {
            path: path.into(),
            text: text.into(),
            saved: text.into(),
            on_disk: false,
            lab: path
                .ends_with(".ino")
                .then(|| Box::new(Lab::new(Scene::default()))),
        }
    }
    fn loaded(path: &Path, text: &str) -> Self {
        let mut file = Self::new(&path.display().to_string(), text);
        file.on_disk = true;
        if file.lab.is_some() {
            file.lab = Some(Box::new(Lab::load(path)))
        }
        file
    }
    fn read(path: &Path) -> Result<Self> {
        if !path.is_file() || path.metadata()?.len() > 512 * 1024 {
            return Err("Нужен обычный файл до 512 КБ".into());
        }
        Ok(Self::loaded(path, &std::fs::read_to_string(path)?))
    }
    fn dirty(&self) -> bool {
        self.text != self.saved || self.lab.as_ref().is_some_and(|lab| lab.dirty())
    }
    fn name(&self) -> String {
        let name = Path::new(&self.path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        format!("{}{}", name, if self.dirty() { " *" } else { "" })
    }
}
#[derive(Clone, Copy, PartialEq)]
enum LayoutMode {
    Circuit,
    Split,
    Code,
}

pub(super) struct Program {
    binding: Option<bridge::Dialog>,
    placement: placement::Placement,
    request_assembly: bool,
    request_demo: bool,
    request_link: bool,
    request_model: bool,
    directory: Option<std::path::PathBuf>,
    files: Vec<Source>,
    active: usize,
    reveal_tab: bool,
    path: String,
    log: String,
    confirm: Option<(usize, String)>,
    monitor: bool,
    show_files: bool,
    gallery: examples::Gallery,
    show_library: bool,
    view: LayoutMode,
    font: f32,
}
impl Default for Program {
    fn default() -> Self {
        Self {
            binding: None,
            placement: Default::default(),
            request_assembly: false,
            request_demo: false,
            request_link: false,
            request_model: false,
            directory: None,
            files: vec![Source::new("Arduino.ino", STARTER)],
            active: 0,
            reveal_tab: false,
            path: "Arduino.ino".into(),
            log: String::new(),
            confirm: None,
            monitor: false,
            show_files: false,
            gallery: examples::Gallery::default(),
            show_library: true,
            view: LayoutMode::Split,
            font: 15.,
        }
    }
}
fn highlight(s: &str, size: f32, palette: &appearance::Palette) -> text::LayoutJob {
    let mut job = text::LayoutJob::default();
    let mut rest = s;
    while !rest.is_empty() {
        let first = rest.chars().next().unwrap();
        let keyword = palette.pair(Color32::from_rgb(132, 62, 171), Color32::from_rgb(199, 144, 255));
        let (n, c) = if rest.starts_with("//") || first == '#' {
            (
                rest.find('\n').unwrap_or(rest.len()),
                if first == '#' { keyword } else { palette.good },
            )
        } else if matches!(first, '"' | '\'') {
            let end = rest[1..].find([first, '\n']).map_or(rest.len(), |i| i + 2);
            (end, palette.pair(Color32::from_rgb(0, 122, 98), Color32::from_rgb(110, 231, 183)))
        } else if first.is_ascii_alphanumeric() || first == '_' {
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let token = &rest[..end];
            let color = if first.is_ascii_digit() {
                palette.pair(Color32::from_rgb(178, 88, 17), Color32::from_rgb(255, 181, 111))
            } else if matches!(
                token,
                "void"
                    | "long"
                    | "volatile"
                    | "unsigned"
                    | "byte"
                    | "int"
                    | "if"
                    | "else"
                    | "const"
                    | "return"
                    | "for"
                    | "while"
                    | "float"
                    | "bool"
                    | "char"
                    | "double"
            ) {
                keyword
            } else if rest[end..].starts_with('(') {
                palette.accent
            } else if token.bytes().all(|c| !c.is_ascii_lowercase()) {
                palette.pair(Color32::from_rgb(15, 107, 144), Color32::from_rgb(94, 224, 232))
            } else {
                palette.ink
            };
            (end, color)
        } else {
            let consumed = rest
                .find(|c: char| {
                    c.is_ascii_alphanumeric() || matches!(c, '#' | '/' | '_' | '"' | '\'')
                })
                .unwrap_or(rest.len());
            (consumed.max(first.len_utf8()), palette.ink)
        };
        job.append(
            &rest[..n],
            0.,
            TextFormat::simple(FontId::monospace(size), c),
        );
        rest = &rest[n..];
    }
    job
}
impl Program {
    /// Include saved diagrams without a matching sketch too. An open tab
    /// owns its circuit, including unsaved edits or an intentional deletion.
    pub(super) fn circuits(&self) -> Result<Vec<(String, Scene)>> {
        let mut sources = std::collections::BTreeMap::new();
        if let Some(dir) = &self.directory {
            if dir.is_symlink() {
                return Err("Папка Arduino не должна быть ссылкой".into());
            }
            if dir.try_exists()? {
                for item in std::fs::read_dir(dir)? {
                    let item = item?;
                    let p = item.path();
                    if item.file_type()?.is_file()
                        && p.extension().is_some_and(|ext| ext == "sldrcircuit")
                        && !p
                            .file_stem()
                            .is_some_and(|s| s.to_string_lossy().ends_with(".bak"))
                    {
                        sources.insert(p, None);
                    }
                }
            }
        }
        for f in &self.files {
            let path = Path::new(&f.path);
            if let Some(lab) = &f.lab
                && self
                    .directory
                    .as_deref()
                    .is_none_or(|dir| path.parent() == Some(dir))
            {
                let key = path.with_extension("sldrcircuit");
                let scene = lab.drawing_scene()?;
                // A new, empty Arduino.ino tab is created even in a project
                // containing only an orphan Arduino.sldrcircuit file.
                if !lab.placeholder() {
                    sources.insert(key, Some(scene));
                }
            }
        }
        let mut result = Vec::new();
        for (path, open) in sources {
            let loaded;
            let scene = if let Some(scene) = open {
                scene
            } else {
                loaded = Lab::load(&path);
                loaded.drawing_scene()?
            };
            if scene.has_board || !scene.parts.is_empty() {
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                result.push((name, scene.clone()));
            }
        }
        result
            .sort_by_key(|(name, _)| (!name.eq_ignore_ascii_case("Arduino"), name.to_lowercase()));
        Ok(result)
    }

    pub(super) fn circuit_tab(&self, name: &str) -> Option<usize> {
        self.files.iter().position(|f| {
            f.lab.is_some() && Path::new(&f.path).file_stem().is_some_and(|n| n == name)
        })
    }
    pub(super) fn select_circuit(&mut self, tab: usize) {
        self.select(tab);
        self.view = LayoutMode::Split;
        self.gallery.open = false;
    }

    pub(super) fn from_project(root: &Path) -> Result<Self> {
        let dir = root.join("Arduino");
        let main = dir.join("Arduino.ino");
        let mut files = vec![];
        let mut skipped = vec![];
        if dir.is_symlink() {
            return Err("Папка Arduino не должна быть ссылкой".into());
        }
        if dir.try_exists()? {
            let mut size = 0;
            for entry in std::fs::read_dir(&dir)? {
                let entry = entry?;
                let p = entry.path();
                if !entry.file_type()?.is_file()
                    || !matches!(
                        p.extension().and_then(|s| s.to_str()),
                        Some("ino" | "cpp" | "h" | "hpp" | "c")
                    )
                    || p.file_stem()
                        .is_some_and(|s| s.to_string_lossy().ends_with(".bak"))
                {
                    continue;
                }
                let len = entry.metadata()?.len();
                if len > 512 * 1024 || size + len > 8 * 1024 * 1024 || files.len() >= 128 {
                    skipped.push(p.display().to_string());
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&p) else {
                    skipped.push(p.display().to_string());
                    continue;
                };
                size += len;
                files.push(Source::loaded(&p, &text));
            }
        }
        files.sort_by_key(|s| {
            (
                Path::new(&s.path) != main,
                !s.path.ends_with(".ino"),
                s.path.clone(),
            )
        });
        let log = if files.is_empty() {
            let target = if main.exists() {
                dir.join("Новый.ino")
            } else {
                main
            };
            files.push(Source::new(&target.display().to_string(), STARTER));
            "Новый скетч. При сохранении будет создан Arduino/Arduino.ino."
        } else {
            "Открыты исходные файлы Arduino из папки проекта."
        };
        Ok(Self {
            directory: Some(dir),
            path: files[0].path.clone(),
            files,
            log: if skipped.is_empty() {
                log.into()
            } else {
                format!(
                    "Проверьте размер и кодировку UTF-8. Пропущено {0}",
                    skipped.join(", ")
                )
            },
            ..Default::default()
        })
    }
    pub(super) fn dirty(&self) -> bool {
        self.files.iter().any(Source::dirty)
    }
    #[cfg(test)]
    pub(super) fn save_project_files(&mut self) -> Result<()> {
        let mut save = storage::Batch::default();
        let programs = self.stage_project(&mut save)?;
        save.commit()?;
        self.finish_project(programs);
        Ok(())
    }
    pub(super) fn checkpoint_files(&self,files: &mut std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>)->Result<()>{
        let Some(dir)=&self.directory else{return Ok(())};
        for src in &self.files{
            let path=Path::new(&src.path);
            if path.parent()!=Some(dir) {
                if src.dirty(){return Err("Сохраните внешний исходник Arduino отдельно".into());}
                continue;
            }
            if !src.on_disk && !src.dirty(){continue;}
            let key=Path::new("Arduino").join(path.file_name().ok_or("Нет имени файла")?);
            if src.text.len()>512*1024 || files.insert(key.clone(),src.text.as_bytes().to_vec()).is_some() {
                return Err("Проверьте имя и размер исходника Arduino".into());
            }
            if let Some(lab)=&src.lab && !lab.placeholder(){
                files.insert(key.with_extension("sldrcircuit"),lab.drawing_scene()?.encode()?.into_bytes());
            }
        }
        Ok(())
    }
    pub(super) fn stage_project(&self, save: &mut storage::Batch) -> Result<Vec<(usize, Option<String>)>> {
        let mut pending = Vec::new();
        let Some(dir) = &self.directory else { return Ok(pending) };
        for (i, source) in self.files.iter().enumerate().filter(|(_, s)| s.dirty()) {
            let file = Path::new(&source.path);
            if file.parent() != Some(dir) || dir.is_symlink() {
                return Err("Сохраните внешний исходный файл в редакторе Arduino".into());
            }
            if source.text.len() > 512 * 1024 {
                return Err("Файл больше 512 КБ".into());
            }
            if !dir.try_exists()? {
                std::fs::create_dir(dir)?;
            }
            let expected = source.on_disk.then(|| storage::digest(source.saved.as_bytes()));
            if source.text != source.saved || !source.on_disk {
                save.add(file, source.text.as_bytes(), expected)?;
            } else {
                storage::check(file, expected)?;
            }
            let data = source.lab.as_ref().map(|lab| lab.stage(save, file, true)).transpose()?.flatten();
            pending.push((i, data));
        }
        Ok(pending)
    }
    pub(super) fn finish_project(&mut self, programs: Vec<(usize, Option<String>)>) {
        for (i, data) in programs {
            let source = &mut self.files[i];
            if let (Some(data), Some(lab)) = (data, &mut source.lab) {
                lab.saved_scene(data);
            }
            source.on_disk = true;
            source.saved.clone_from(&source.text);
        }
    }
    fn select(&mut self, i: usize) {
        if self.active != i {
            if let Some(lab) = &mut self.files[self.active].lab {
                lab.stop()
            }
            self.log.clear();
            self.monitor = false;
        }
        self.active = i;
        self.reveal_tab = true;
        self.path = self.files[i].path.clone()
    }
    fn candidate(&self) -> Result<String> {
        let path = self.path.trim();
        if !matches!(
            Path::new(path).extension().and_then(|v| v.to_str()),
            Some("ino" | "cpp" | "h" | "hpp" | "c")
        ) {
            return Err("Укажите файл .ino, .h, .hpp, .c или .cpp".into());
        }
        if let Some(dir) = &self.directory
            && Path::new(path).components().count() == 1
        {
            return Ok(dir.join(path).display().to_string());
        }
        Ok(path.into())
    }
    fn open(&mut self, new: bool) -> Result<()> {
        if new && (self.path.trim().is_empty() || self.path == self.files[self.active].path) {
            self.new_tab();
            return Ok(());
        }
        let path = self.candidate()?;
        if let Some(i) = self.files.iter().position(|f| f.path == path) {
            self.select(i);
            return Ok(());
        }
        let file = if new {
            if Path::new(&path).exists() {
                return Err("Файл уже есть на диске. Используйте «Открыть».".into());
            }
            let mut file = Source::new(&path, if path.ends_with(".ino") { STARTER } else { "" });
            file.saved.clear();
            file
        } else {
            Source::read(Path::new(&path))?
        };
        if new && file.lab.is_some() {
            self.show_files = false;
            if self.view == LayoutMode::Code {
                self.view = LayoutMode::Split;
            }
        }
        self.files.push(file);
        self.select(self.files.len() - 1);
        Ok(())
    }
    fn write(&mut self, i: usize, path: String, replace: bool) -> Result<()> {
        if self
            .files
            .iter()
            .enumerate()
            .any(|(j, f)| i != j && f.path == path)
        {
            return Err("Этот путь открыт в другой вкладке".into());
        }
        if !replace && Path::new(&path).exists() {
            self.confirm = Some((i, path));
            return Ok(());
        }
        let source = &mut self.files[i];
        if let Some(dir) = &self.directory
            && Path::new(&path).parent() == Some(dir)
        {
            if dir.is_symlink() {
                return Err("Папка Arduino не должна быть ссылкой".into());
            }
            if !dir.try_exists()? {
                std::fs::create_dir(dir)?;
            }
        }
        if source.text.len() > 512 * 1024 {
            return Err("Файл больше 512 КБ".into());
        }
        if source.lab.is_some() != path.ends_with(".ino") {
            return Err("Для схемы нужен файл .ino. Для остальных исходников выберите .h, .hpp, .c или .cpp.".into());
        }
        let same = path == source.path;
        let target = Path::new(&path);
        let mut save = storage::Batch::default();
        let prepared = source.lab.as_ref().map(|lab| lab.stage(&mut save, target, same)).transpose()?.flatten();
        let expected = if replace && same && source.on_disk {
            Some(storage::digest(source.saved.as_bytes()))
        } else if replace {
            storage::current(target)?
        } else {
            None
        };
        if !same || !replace || source.text != source.saved {
            save.add(target, source.text.as_bytes(), expected)?;
        } else {
            storage::check(target, expected)?;
        }
        if let Some(root) = self.directory.as_deref().filter(|dir|target.parent()==Some(*dir))
            .and_then(Path::parent).filter(|root|root.join("project.sldrproj").is_file()) {
            save.commit_project(root)?;
        } else {save.commit()?;}
        if let (Some(data), Some(lab)) = (prepared, &mut source.lab) {
            lab.saved_scene(data);
        }
        source.on_disk = true;
        source.path = path.clone();
        source.saved.clone_from(&source.text);
        self.log = format!("Сохранено   {path}");
        if self.active == i {
            self.path = path;
        }
        Ok(())
    }
    fn save(&mut self) {
        self.monitor = false;
        if let Err(e) = self
            .candidate()
            .and_then(|p| self.write(self.active, p, false))
        {
            self.log = e.to_string()
        }
    }
    fn ui_files(&mut self, ui: &mut Ui) {
        title(ui, "Файлы программы");
        ui.separator();
        ScrollArea::vertical().show(ui, |ui| {
            for i in 0..self.files.len() {
                if nav_row(
                    ui,
                    "FileCode2",
                    &self.files[i].name(),
                    i == self.active,
                    35.,
                )
                .on_hover_text(&self.files[i].path)
                .clicked()
                {
                    self.select(i)
                }
            }
            ui.add_space(12.);
            heading(ui, "ПУТЬ К ФАЙЛУ");
            ui.add(
                TextEdit::singleline(&mut self.path)
                    .desired_width(f32::INFINITY)
                    .margin(6),
            );
            ui.horizontal_wrapped(|ui| {
                for (n, title) in [(true, "Новый"), (false, "Открыть")] {
                    if ui.button(title).clicked() {
                        self.monitor = false;
                        self.log = match self.open(n) {
                            Ok(()) => format!("Активный файл   {}", self.path),
                            Err(e) => e.to_string(),
                        };
                    }
                }
            });
            if ui.button("Сохранить по пути").clicked() {
                self.save()
            }
            ui.small(if self.directory.is_some() {
                "Имя файла в Arduino или полный путь."
            } else {
                "Укажите полный путь или имя файла в рабочем каталоге."
            });
        });
    }
    fn new_tab(&mut self) {
        self.open_sketch("Arduino", STARTER, Scene::default());
    }
    fn open_sketch(&mut self, prefix: &str, code: &str, circuit: Scene) {
        for n in 1.. {
            let name = format!("{prefix}{n}.ino");
            let path = self
                .directory
                .as_ref()
                .map_or_else(|| std::path::PathBuf::from(&name), |d| d.join(&name));
            if path.exists()
                || path.with_extension("sldrcircuit").exists()
                || self.files.iter().any(|s| Path::new(&s.path) == path)
            {
                continue;
            }
            let mut f = Source::new(&path.display().to_string(), code);
            f.lab = Some(Box::new(Lab::new(circuit)));
            self.gallery.open = false;
            f.saved.clear();
            self.files.push(f);
            self.select(self.files.len() - 1);
            self.view = LayoutMode::Split;
            self.show_files = false;
            break;
        }
    }
    pub(super) fn controller_title(&self) -> &'static str {
        self.files[self.active]
            .lab
            .as_ref()
            .map_or("Arduino", |lab| lab.title())
    }
    pub(super) fn toggle_files(&mut self) {
        self.show_files = self.gallery.open || !self.show_files;
        self.gallery.open = false;
    }
    pub(super) fn toggle_editor(&mut self) {
        self.gallery.open = false;
        self.view = if self.view == LayoutMode::Split {
            LayoutMode::Circuit
        } else {
            LayoutMode::Split
        }
    }
    fn output(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("src-output")
            .frame(panel_frame(ctx, 7))
            .show(ctx, |ui| {
                let file = &self.files[self.active];
                ui.horizontal_wrapped(|ui| {
                    if file.lab.is_some() {
                        ui.toggle_value(&mut self.monitor, "Serial")
                            .on_hover_text("Монитор порта");
                    }
                    if let Some(lab) = &file.lab {
                        lab.status(ui);
                        if self.monitor {
                            lab.serial_feedback(ui);
                        }
                    }
                    if !self.log.is_empty() {
                        ui.add(
                            Label::new(RichText::new(&self.log).color(ui.colors().muted).small()).truncate(),
                        )
                        .on_hover_text(&self.log);
                        if ui.small_button("×").clicked() {
                            self.log.clear();
                        }
                    }
                });
                if self.monitor
                    && let Some(lab) = &mut self.files[self.active].lab
                {
                    ui.push_id(("serial-monitor", self.active), |ui| lab.serial_monitor(ui));
                }
            });
    }
    pub(super) fn ui(&mut self, ctx: &Context, _shell: &Workspace) {
        if let Some((i, p)) = self.confirm.clone() {
            Modal::new(Id::new("replace_source")).show(ctx, |ui| {
                title(ui, "Сохранить с резервной копией?");
                ui.label(format!("Обновить файл {p}?"));
                ui.horizontal(|ui| {
                    if ui.add(primary("Сохранить")).clicked() {
                        self.confirm = None;
                        if let Err(e) = self.write(i, p, true) {
                            self.log = e.to_string()
                        }
                    }
                    if ui.button("Отмена").clicked() {
                        self.confirm = None;
                    }
                });
            });
        } else if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
            self.save()
        }
        if let Some(lab) = &mut self.files[self.active].lab {
            lab.tick(ctx)
        }
        TopBottomPanel::top("source-toolbar")
            .frame(panel_frame(ctx, 8))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .selectable_label(self.show_files && !self.gallery.open, "Файлы")
                        .clicked()
                    {
                        self.toggle_files();
                    }
                    if ui
                        .selectable_label(self.gallery.open, "Примеры")
                        .on_hover_text("Готовые схемы со скетчами Arduino")
                        .clicked()
                    {
                        self.gallery.open ^= true;
                    }
                    if self.gallery.open {
                        ui.separator();
                        if ui
                            .button("К редактору")
                            .on_hover_text("Вернуться к текущей вкладке • Esc")
                            .clicked()
                        {
                            self.gallery.open = false;
                        }
                        ui.add(
                            Label::new(RichText::new(self.files[self.active].name()).color(ui.colors().muted))
                                .truncate(),
                        );
                        return;
                    }
                    if (!self.show_library || self.show_files)
                        && self.files[self.active].lab.is_some()
                        && matches!(self.view, LayoutMode::Circuit | LayoutMode::Split)
                        && ui.button("Компоненты").clicked()
                    {
                        self.show_files = false;
                        self.show_library = true;
                    }
                    if ui
                        .button("Сохранить")
                        .on_hover_text("Сохранить код и схему • Ctrl+S")
                        .clicked()
                    {
                        self.save()
                    }
                    ui.separator();
                    let file = &mut self.files[self.active];
                    if let Some(lab) = &mut file.lab {
                        Frame::new()
                            .fill(ui.colors().wash)
                            .corner_radius(6.)
                            .stroke(Stroke::new(1., ui.colors().line))
                            .inner_margin(3)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for (mode, caption) in [
                                        (LayoutMode::Circuit, "Схема"),
                                        (LayoutMode::Split, "Схема и код"),
                                        (LayoutMode::Code, "Код"),
                                    ] {
                                        if ui
                                            .add(
                                                Button::new(RichText::new(caption).color(
                                                    if self.view == mode { ui.colors().accent } else { ui.colors().muted },
                                                ))
                                                .fill(if self.view == mode { ui.colors().panel } else { ui.colors().wash })
                                                .stroke(if self.view == mode {
                                                    Stroke::new(1., ui.colors().line)
                                                } else {
                                                    Stroke::NONE
                                                }),
                                            )
                                            .clicked()
                                        {
                                            self.view = mode;
                                        }
                                    }
                                });
                            });
                        if self.view != LayoutMode::Code
                            && ui
                                .button("В сборку")
                                .on_hover_text("Добавить компоненты схемы в CAD и расставить их")
                                .clicked()
                        {
                            self.request_assembly = true;
                        }
                        if self.view != LayoutMode::Code
                            && ui
                                .button("Привязать к сборке")
                                .on_hover_text("Выбрать сборку и сопоставить локальные STEP")
                                .clicked()
                        {
                            self.request_link = true;
                        }
                        if ui.available_size_before_wrap().x > 660. {
                            ui.add_space(5.);
                            ui.label(RichText::new(lab.title()).color(ui.colors().ink).strong());
                            ui.add_space((ui.available_size_before_wrap().x - 548.).max(0.));
                        }
                        ui.separator();
                        lab.controls(ui, &file.text);
                    } else {
                        ui.label("Откройте скетч .ino для симуляции");
                    }
                    if ui.available_size_before_wrap().x > 117. {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(
                                DragValue::new(&mut self.font)
                                    .range(11.0..=23.)
                                    .suffix(" пт"),
                            );
                            ui.label("Шрифт");
                        });
                    }
                });
            });
        if self.gallery.open {
            self.ui_examples(ctx);
            return;
        }
        if self.show_files {
            SidePanel::left("src-files")
                .resizable(true)
                .default_width(228.)
                .width_range(186.0..=360.0)
                .frame(panel_frame(ctx, 12))
                .show(ctx, |ui| self.ui_files(ui));
        } else if self.show_library
            && matches!(self.view, LayoutMode::Circuit | LayoutMode::Split)
            && let Some(lab) = &mut self.files[self.active].lab
        {
            self.show_library = lab.library(ctx);
        }
        self.output(ctx);
        let view = if self.files[self.active].lab.is_none() {
            LayoutMode::Code
        } else {
            self.view
        };
        if view == LayoutMode::Split {
            let w = ctx.available_rect().width();
            SidePanel::right("uno-sketch")
                .resizable(true)
                .frame(panel_frame(ctx, 9))
                .width_range((w * 0.25).clamp(195., 315.)..=(w * 0.57).max(315.))
                .default_width((w * 0.34).clamp(248., 540.))
                .show(ctx, |ui| self.code_editor(ui));
        }
        CentralPanel::default()
            .frame(panel_frame(ctx, if view == LayoutMode::Code { 9 } else { 0 }))
            .show(ctx, |ui| {
                if view == LayoutMode::Code {
                    self.code_editor(ui)
                } else if let Some(lab) = &mut self.files[self.active].lab {
                    lab.canvas(ui)
                }
            });
    }
    fn code_editor(&mut self, ui: &mut Ui) {
        ScrollArea::horizontal()
            .id_salt("tabs")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for i in 0..self.files.len() {
                        let tab = ui
                            .selectable_label(i == self.active, self.files[i].name())
                            .on_hover_text(&self.files[i].path);
                        if tab.clicked() {
                            self.select(i)
                        }
                        if i == self.active && self.reveal_tab {
                            tab.scroll_to_me(Some(Align::Center));
                            self.reveal_tab = false;
                        }
                    }
                    if ui
                        .small_button("+")
                        .on_hover_text("Новый скетч с пустой схемой")
                        .clicked()
                    {
                        self.new_tab()
                    }
                });
            });
        ui.separator();
        let font = self.font;
        let source = &mut self.files[self.active];
        let width = ui.available_width();
        ScrollArea::both()
            .id_salt(("editor", self.active))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12., 0.);
                    let numbers = (1..=source.text.split('\n').count())
                        .map(|i| format!("{i:>4}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.label(
                        RichText::new(numbers)
                            .font(FontId::monospace(font))
                            .color(ui.colors().muted),
                    );
                    let mut layout =
                        |ui: &Ui, s: &str, _: f32| ui.fonts(|f| f.layout_job(highlight(s, font, ui.colors())));
                    let changed = ui
                        .add(
                            TextEdit::multiline(&mut source.text)
                                .id_salt(("source", self.active))
                                .code_editor()
                                .font(FontId::monospace(font))
                                .frame(false)
                                .margin(0)
                                .desired_rows(25)
                                .desired_width((width - 60.).max(200.))
                                .layouter(&mut layout),
                        )
                        .changed();
                    if changed {
                        if let Some(lab) = &mut source.lab {
                            lab.stop()
                        }
                        self.log.clear();
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawing_collects_orphans_and_unsaved_tabs_once() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "kinetra-diagrams-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let dir = root.join("Arduino");
        std::fs::create_dir_all(&dir)?;
        let blink = Scene::blink();
        std::fs::write(dir.join("Arduino.sldrcircuit"), blink.encode()?)?;
        std::fs::write(dir.join("Old.bak.sldrcircuit"), blink.encode()?)?;
        std::fs::write(dir.join("Blank.sldrcircuit"), Scene::default().encode()?)?;
        let mut p = Program::from_project(&root)?;
        assert_eq!(p.circuits()?, vec![("Arduino".into(), blink.clone())]);
        p.open_sketch("New", STARTER, blink.clone());
        assert_eq!(p.circuits()?[1], ("New1".into(), blink.clone()));
        let empty = Scene::default();
        p.files[0].lab = Some(Box::new(Lab::new(Scene {
            has_board: true,
            ..empty
        })));
        let circuits = p.circuits()?;
        assert_eq!(circuits.len(), 2);
        assert!(circuits[0].1.parts.is_empty());
        std::fs::write(dir.join("Broken.sldrcircuit"), "bad data")?;
        assert!(p.circuits().unwrap_err().to_string().contains("Broken"));
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }
    #[test]
    fn project_code_is_optional_and_portable() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "solidar-ino-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&root)?;
        let mut p = Program::from_project(&root)?;
        let path = root.join("Arduino/Arduino.ino");
        assert!(!path.exists());
        p.files[0].text.push_str("// Проверка");
        p.path = "config.h".into();
        p.open(true)?;
        p.files[1].text.push_str("#pragma once");
        p.save_project_files()?;
        assert!(!p.dirty());
        let mut q = Program::from_project(&root)?;
        assert!(q.files[0].text.ends_with("// Проверка"));
        assert_eq!(q.files[1].text, "#pragma once");
        q.files[0].text.push_str(" 42");
        q.save_project_files()?;
        assert_eq!(Program::from_project(&root)?.files.len(), 2);
        std::fs::write(&path, "external")?;
        q.files[0].text.push_str(" 43");
        assert!(q.save_project_files().is_err() && q.dirty());
        assert_eq!(std::fs::read_to_string(path)?, "external");
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }
    #[test]
    fn source_highlighting_preserves_utf8() {
        let code = "void loop() { // Русский текст\n  Serial.println(\"вал 🔵\");\n}\n";
        assert_eq!(highlight(code, 15., &appearance::LIGHT).text, code);
    }
    #[test]
    fn local_source_tabs_and_confirmation() {
        let target = std::env::temp_dir().join(format!(
            "solidar-{}-{}.ino",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut p = Program::default();
        p.path = target.to_string_lossy().to_string();
        p.files[0].text.push_str("// Проверка");
        assert!(p.dirty());
        p.save();
        assert!(!p.dirty());
        p.files[0].text.clear();
        p.save();
        assert!(p.confirm.is_some());
        assert!(
            std::fs::read_to_string(&target)
                .unwrap()
                .ends_with("// Проверка")
        );
        let mut other = Program::default();
        other.path = target.to_string_lossy().to_string();
        other.open(false).unwrap();
        assert_eq!(other.active, 1);
        assert!(other.files[1].text.ends_with("// Проверка"));
        other.select(0);
        assert_eq!(other.path, "Arduino.ino");
        std::fs::remove_file(target.with_extension("sldrcircuit")).unwrap();
        std::fs::remove_file(target).unwrap();
    }
}
