//! Circuit → assembly. Only an explicit import reads STEP files from disk.
use super::modules::{Model, Mount};
use super::*;
#[cfg(test)]
mod tests;
use solidarcad_firmware::{AssemblyLink, Controller, Kind};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::thread::JoinHandle;

pub(super) fn key(kind: Kind) -> &'static str {
    use Kind::*;
    match kind {
        Led => "led",
        Resistor => "resistor",
        Button => "button",
        Pot => "pot",
        Ceramic => "ceramic",
        Electrolytic => "electrolytic",
        L298N => "l298n",
        Ws2812b => "ws2812b",
        TtMotor => "tt",
        N20 => "n20",
        Nema17 => "nema17",
        A4988 => "a4988",
        CncShield => "cncshield",
        Sg90 => "sg90",
        Mg996 => "mg996",
        Supply => "supply",
        Voltmeter => "voltmeter",
        Ammeter => "ammeter",
        Oscilloscope => "oscilloscope",
        LeftSensor | RightSensor => "sensor",
        LineSensor => "line",
        HcSr04 => "hc-sr04",
        LeftMotor | RightMotor => "motor",
        Breadboard => "breadboard",
    }
}

fn devices(s: &Scene) -> impl Iterator<Item = (Option<u64>, &'static str)> + '_ {
    let board = if s.controller == Controller::Uno {
        "uno"
    } else {
        "nano"
    };
    s.has_board
        .then_some((Some(0), board))
        .into_iter()
        .chain(s.parts.iter().map(|p| (p.device, key(p.kind))))
}

fn candidate(dir: &Path, kind: &str) -> Option<PathBuf> {
    let mut found = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|f| f.path())
        .filter(|p| {
            if !matches!(
                p.extension()
                    .and_then(|v| v.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str(),
                "step" | "stp"
            ) {
                return false;
            }
            let stem = p
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            let normal: String = stem.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            let words = || stem.split(|c: char| !c.is_ascii_alphanumeric());
            // A shield can include the controller and drivers, or have a
            // different pinout. Always let the user choose its revision.
            if kind == "cncshield" {
                return false;
            }
            normal == kind
                || words().any(|w| w == kind)
                || match kind {
                    "uno" | "nano" => normal.starts_with(&format!("arduino{kind}")),
                    "tt" => normal.starts_with("ttmotor"),
                    "nema17" | "mg996" | "sg90" | "ws2812b" | "l298n" | "a4988" => {
                        normal.contains(kind)
                    }
                    "led" => normal.starts_with("led5mm") || normal.starts_with("5mmled"),
                    _ => false,
                }
        });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

type Imports = BTreeMap<String, (String, Model)>;
pub(super) struct Dialog {
    target: folder::Form,
    rows: BTreeMap<String, folder::Form>,
    error: String,
    job: Option<JoinHandle<std::result::Result<Imports, String>>>,
    remove: bool,
    tab: usize,
}
fn same(a: &Path, b: &Path) -> bool {
    a.canonicalize()
        .is_ok_and(|x| b.canonicalize().is_ok_and(|y| x == y))
}
fn project_target(e: &Editor) -> Option<PathBuf> {
    e.folder.as_ref().map(|p| p.root.join(folder::ASSEMBLY))
}
fn target(e: &Editor, scene: &Scene) -> PathBuf {
    if let Some(link) = &scene.assembly {
        let path = Path::new(&link.path);
        if path.is_absolute() {
            return path.to_owned();
        }
        if let Some(root) = &e.code.directory {
            return root.parent().unwrap_or(root).join(path);
        }
        let source = Path::new(&e.code.files[e.code.active].path);
        return source.parent().unwrap_or(Path::new(".")).join(path);
    }
    project_target(e)
        .or_else(|| Path::new(&e.path).is_file().then(|| PathBuf::from(&e.path)))
        .unwrap_or_default()
}

impl Dialog {
    fn new(e: &Editor, s: &Scene) -> Self {
        let path = target(e, s);
        let mut dirs = vec![
            path.parent().unwrap_or(Path::new(".")).join("steps"),
            PathBuf::from("steps"),
        ];
        if let Ok(exe) = std::env::current_exe() {
            dirs.push(exe.with_file_name("steps"));
            // Locally packaged binaries live in <project>/output/<build>.
            if let Some(output) = exe.parent().and_then(Path::parent)
                && output.ends_with("output")
                && let Some(root) = output.parent()
            {
                dirs.push(root.join("steps"));
            }
        }
        let rows = devices(s)
            .map(|(_, k)| {
                let file = dirs.iter().find_map(|dir| candidate(dir, k));
                let file = file.filter(|path| {
                    s.assembly.as_ref().is_none_or(|link| {
                        let rack = &e.doc.views.modules;
                        !rack.mounts.iter().any(|m| {
                            m.circuit == link.id
                                && m.kind == k
                                && path.file_name().and_then(|f| f.to_str())
                                    != Some(&rack.models[&m.model].file)
                        })
                    })
                });
                (
                    k.to_owned(),
                    folder::Form::model_picker(
                        file.map_or_else(String::new, |f| f.display().to_string()),
                        true,
                    ),
                )
            })
            .collect();
        Self {
            target: folder::Form::model_picker(path.display().to_string(), false),
            rows,
            error: String::new(),
            job: None,
            remove: false,
            tab: e.code.active,
        }
    }
    fn start_import(&mut self) {
        let paths: Vec<_> = self
            .rows
            .iter()
            .filter(|(_, r)| !r.path.trim().is_empty())
            .map(|(k, r)| (k.clone(), PathBuf::from(r.path.trim().trim_matches('"'))))
            .collect();
        if !Path::new(self.target.path.trim().trim_matches('"')).is_file() {
            self.error = "Выберите существующую сборку".into();
        } else {
            match std::thread::Builder::new()
                .stack_size(32 * 1024 * 1024)
                .spawn(move || {
                    paths
                        .into_iter()
                        .map(|(k, path)| {
                            Model::import(&path)
                                .map(|model| (k, model))
                                .map_err(|e| format!("{} · {e}", path.display()))
                        })
                        .collect()
                }) {
                Ok(job) => self.job = Some(job),
                Err(e) => self.error = e.to_string(),
            }
        }
    }
    fn show(&mut self, ctx: &Context) -> (bool, Option<Imports>) {
        let mut close = false;
        let mut result = None;
        Modal::new(Id::new("link-assembly")).show(ctx, |ui| {
            ui.set_width(620_f32.min(ctx.screen_rect().width() - 60.).max(320.));
            title(ui, "Привязать к сборке");
            if let Some(job) = &self.job {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Чтение STEP и построение поверхностей…");
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                if job.is_finished() {
                    match self.job.take().unwrap().join() {
                        Ok(Ok(map)) => result = Some(map),
                        Ok(Err(err)) => self.error = err,
                        Err(_) => self.error = "Не удалось обработать STEP".into(),
                    }
                }
                if ui.button("Отмена").clicked() {
                    close = true;
                    result = None;
                }
                return;
            }
            ui.label("Файл сборки (.sldrcad)");
            self.target.choose(ui);
            if !self.target.error.is_empty() {
                ui.colored_label(Color32::RED, &self.target.error);
            }
            ui.label("Один STEP на тип устройства. Пустая строка сохраняет текущую модель. Чтобы добавить остальные устройства, нажмите «Обновить из схемы» в CAD.");
            ScrollArea::vertical().id_salt("mapping").max_height(ctx.screen_rect().height() * 0.43).show(ui, |ui| {
                for (k, f) in &mut self.rows {
                    ui.push_id(k, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_sized([100., 22.], Label::new(RichText::new(k.to_uppercase()).strong()));
                            ui.vertical(|ui| {
                                f.choose(ui);
                                if k == "cncshield" {
                                    ui.small("Проверьте ревизию. Для Uno нужна CNC Shield V3 без установленной Nano.");
                                }
                                if !f.error.is_empty() {
                                    ui.colored_label(Color32::RED, &f.error);
                                }
                            });
                        });
                    });
                }
            });
            ui.checkbox(&mut self.remove, "Убрать из сборки устройства, удалённые из этой схемы");
            ui.small("Открытая сборка изменится в редакторе. Для внешнего файла будет создана резервная копия.");
            if !self.error.is_empty() {
                ui.colored_label(Color32::from_rgb(180, 45, 38), &self.error);
            }
            ui.horizontal(|ui| {
                if ui.add(primary("Импортировать")).clicked() {
                    self.start_import();
                }
                if ui.button("Отмена").clicked() {
                    close = true;
                }
            });
        });
        (close, result)
    }
}
fn sync(
    doc: &mut Document,
    scene: &mut Scene,
    path: String,
    imports: Imports,
    remove: bool,
) -> Result<String> {
    reconcile(doc, scene, path, imports, remove, false)
}

// Explicit STEP mapping may intentionally cover only a subset. CAD placement
// and simulation also fill unmapped devices, retaining every existing STEP.
fn reconcile(
    doc: &mut Document,
    scene: &mut Scene,
    path: String,
    imports: Imports,
    remove: bool,
    fill: bool,
) -> Result<String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos() as u64;
    let id = scene.assembly.as_ref().map_or(stamp, |a| a.id);
    scene.assembly = Some(AssemblyLink { id, path });
    for (i, p) in scene.parts.iter_mut().enumerate() {
        if p.device.is_none() {
            p.device = Some(stamp.wrapping_add(i as u64 + 1));
        }
    }
    scene.check()?;
    let rack = &mut doc.views.modules;
    let wanted: BTreeSet<_> = devices(scene).map(|(d, _)| d.unwrap()).collect();
    if remove {
        rack.mounts
            .retain(|m| m.circuit != id || wanted.contains(&m.device));
    }
    let mut missing = Vec::new();
    let mut warnings = 0;
    let mut next = doc
        .parts
        .iter()
        .filter_map(|p| p.world_box())
        .map(|b| b.1[0])
        .fold(0., f64::max);
    // Reuse the already prepared geometry from the worker on re-import.
    for (hash, model) in imports.values() {
        rack.models.insert(hash.clone(), model.clone());
    }
    // Do not decode a heavy vendor STEP on the UI thread just to revisit
    // an already placed assembly. Rack::ready handles the cold render.
    let needs_layout = devices(scene).any(|(device, kind)| {
        (fill || imports.contains_key(kind))
            && !rack
                .mounts
                .iter()
                .any(|m| m.circuit == id && Some(m.device) == device)
    });
    for m in rack.mounts.iter().filter(|_| needs_layout) {
        let [w, h, d] = rack.models[&m.model].geometry()?.size;
        let pose = m.pose();
        for x in [-w / 2., w / 2.] {
            for y in [-h / 2., h / 2.] {
                for z in [0., d] {
                    next = next.max(pose.point([x, y, z])[0]);
                }
            }
        }
    }
    let start = next;
    let (mut y, mut row_height) = (0., 0_f64);
    let mut count = 0;
    let entries: Vec<_> = devices(scene).collect();
    for (index, (device, kind)) in entries.into_iter().enumerate() {
        let device = device.unwrap();
        let (reference, caption) = Lab::device_label(scene, index + usize::from(!scene.has_board));
        let name = format!("{reference} · {caption}");
        let old = rack
            .mounts
            .iter_mut()
            .find(|m| m.circuit == id && m.device == device);
        let part = index
            .checked_sub(usize::from(scene.has_board))
            .map(|i| &mut scene.parts[i]);
        let builtin;
        let mut choice = imports.get(kind);
        if choice.is_none()
            && fill
            && old
                .as_ref()
                .is_none_or(|m| m.kind != kind || modules::standard(&m.model))
        {
            builtin = Model::standard(kind, part.as_ref().map_or(1, |p| p.value));
            rack.models
                .entry(builtin.0.clone())
                .or_insert_with(|| builtin.1.clone());
            choice = Some(&builtin);
        }
        if let Some((hash, _)) = choice {
            if let Some(p) = part
                && (old
                    .as_ref()
                    .is_none_or(|m| m.model != *hash || m.kind != kind)
                    || modules::standard(hash))
            {
                p.shaft = modules::shaft(kind, hash);
            }
            let g = rack.models[hash].geometry()?;
            warnings += g.warnings;
            if let Some(m) = old {
                m.model = hash.clone();
                m.kind = kind.into();
                m.name = name;
            } else {
                if next > start && next + g.size[0] - start > 175. {
                    next = start;
                    y -= row_height + 10.;
                    row_height = 0.;
                }
                let x = next + 8. + g.size[0] * 0.5;
                row_height = row_height.max(g.size[1]);
                rack.mounts.push(Mount {
                    circuit: id,
                    device,
                    kind: kind.into(),
                    model: hash.clone(),
                    name,
                    xyz: [x, y - g.size[1] * 0.5, 0.],
                    degrees: [0.; 3],
                    hidden: false,
                });
                next = x + g.size[0] * 0.5;
            }
        } else if let Some(m) = old.filter(|m| m.kind == kind) {
            m.name = name;
        } else {
            missing.push(reference);
            continue;
        }
        count += 1;
    }
    if count == 0 && !remove {
        return Err("Нет назначенных STEP. Укажите хотя бы одну модель".into());
    }
    rack.models
        .retain(|h, _| rack.mounts.iter().any(|m| &m.model == h));
    rack.drives
        .retain(|d| rack.mounts.iter().any(|m| d.matches(m)));
    rack.validate()?;
    let mut report = format!("В сборке · {count}");
    if !missing.is_empty() {
        report.push_str(&format!(" · Без STEP · {}", missing.join(", ")))
    }
    if warnings > 0 {
        report.push_str(&format!(" · Предупреждений STEP · {warnings}"))
    }
    Ok(report)
}

impl Editor {
    fn robot_doc(&self, path: &Path) -> Result<Document> {
        if !path.is_file()
            || path.is_symlink()
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("sldrcad"))
        {
            return Err("Выберите существующий файл сборки .sldrcad".into());
        }
        if path.with_file_name("project.sldrproj").is_file()
            && path.file_name().and_then(|f| f.to_str()) != Some(folder::ASSEMBLY)
        {
            return Err("В проекте выберите Сборка.sldrcad".into());
        }
        if same(path, Path::new(&self.path)) {
            return Ok(self.doc.clone());
        }
        if project_target(self).is_some_and(|p| same(path, &p))
            && let Some(doc) = self.folder.as_ref().and_then(|f| f.assembly_tab())
        {
            return Ok(doc.clone());
        }
        File::load(&path.display().to_string())
    }
    fn apply_link(&mut self, dialog: &Dialog, imports: Imports) -> Result<()> {
        let path = std::path::absolute(dialog.target.path.trim().trim_matches('"'))?;
        let mut doc = self.robot_doc(&path)?;
        let in_folder = project_target(self).is_some_and(|p| same(&path, &p));
        let active = same(&path, Path::new(&self.path));
        let source = &self.code.files[dialog.tab];
        let mut scene = source
            .lab
            .as_ref()
            .ok_or("Откройте схему")?
            .drawing_scene()?
            .clone();
        let stored = if in_folder && self.code.directory.is_some() {
            folder::ASSEMBLY.into()
        } else {
            path.display().to_string()
        };
        let report = sync(&mut doc, &mut scene, stored, imports, dialog.remove)?;
        let bytes = doc.bytes()?;
        if in_folder || active {
            if !active {
                self.switch_tab(folder::ASSEMBLY)?;
                self.navigate(WorkspaceMode::Code);
            }
            if self.doc.views.modules != doc.views.modules {
                let before = self.doc.revision;
                self.change(doc.clone());
                if self.doc.revision == before {
                    return Err(self.message.clone().into());
                }
            }
        } else {
            project::write_file(&path, &bytes, true)?;
        }
        let lab = self.code.files[dialog.tab].lab.as_mut().unwrap();
        let old = std::mem::replace(&mut lab.scene, scene);
        lab.remember(old);
        lab.stage.set_model(doc);
        lab.stage.notice = report;
        if in_folder || active {
            self.begin_electronics_placement();
        } else {
            self.navigate(WorkspaceMode::Sim);
        }
        self.code.log = if in_folder {
            "Сохраните проект целиком".into()
        } else if active {
            "Сохраните сборку и схему".into()
        } else {
            "Сборка записана. Сохраните схему".into()
        };
        self.code.show_files = false;
        Ok(())
    }

    fn active_assembly(&self) -> Result<Document> {
        if !self.is_assembly()
            && let Some(project) = &self.folder
        {
            if let Some(doc) = project.assembly_tab() {
                return Ok(doc.clone());
            }
            return self.robot_doc(&project.root.join(folder::ASSEMBLY));
        }
        Ok(self.doc.clone())
    }

    // The gallery is read-only until "Расставить в CAD". Append a fresh
    // instance, translating the whole stand clear of the user's assembly.
    fn add_sample(doc: &mut Document, link: &mut AssemblyLink) -> Result<()> {
        let sample = examples::assembly(&link.path)?;
        let first = doc.next_id();
        let start = doc.parts.len();
        let rack = &mut doc.views.modules;
        while rack.mounts.iter().any(|m| m.circuit == link.id) {
            link.id = link.id.checked_add(1).ok_or("Недопустимый номер схемы")?;
        }
        let mut dx = 0_f64;
        if start != 0 || !rack.mounts.is_empty() {
            let right = doc
                .parts
                .iter()
                .filter_map(|p| p.world_box())
                .map(|b| b.1[0])
                .fold(0., f64::max);
            dx = rack
                .mounts
                .iter()
                .map(|m| m.xyz[0] + 60.)
                .fold(right, f64::max)
                + 100.;
        }
        let mut ids = std::collections::BTreeMap::new();
        for (i, p) in sample.parts.iter().enumerate() {
            let mut spec = p.spec.clone();
            let id = first + i as u64;
            ids.insert(spec.model_id, id);
            if let Some(coat) = sample.views.finishes.get(&spec.model_id) {
                doc.views.finishes.insert(id, coat.clone());
            }
            spec.model_id = id;
            spec.component.pose.t[0] += dx;
            for mate in &mut spec.component.mates {
                mate.target += start;
            }
            doc.parts.push(Rc::new(spec.make()?));
        }
        let modules = sample.views.modules;
        rack.models.extend(modules.models);
        for mut m in modules.mounts {
            m.xyz[0] += dx;
            m.circuit = link.id;
            rack.mounts.push(m);
        }
        for mut d in modules.drives {
            d.circuit = link.id;
            d.part = ids[&d.part];
            rack.set_drive(d);
        }
        doc.selected = sample.selected.map(|i| start + i);
        doc.solve()
    }

    pub(super) fn place_circuit(&mut self) -> Result<()> {
        let i = self.code.active;
        let mut scene = self.code.files[i]
            .lab
            .as_ref()
            .ok_or("Выберите скетч Arduino")?
            .drawing_scene()?
            .clone();
        if !scene.has_board && scene.parts.is_empty() && scene.assembly.is_none() {
            return Err("Добавьте устройства на схему в программировании".into());
        }
        let path = if self.folder.is_some() {
            folder::ASSEMBLY.to_owned()
        } else if Path::new(&self.path).is_file() {
            std::path::absolute(&self.path)?.display().to_string()
        } else {
            "@active".to_owned()
        };
        let mut doc = self.active_assembly()?;
        if let Some(link) = &mut scene.assembly
            && matches!(
                link.path.as_str(),
                examples::WHEEL | examples::ROVER | examples::LINE_ROVER | examples::SONAR_ROVER
            )
        {
            Self::add_sample(&mut doc, link)?;
        }
        let report = reconcile(&mut doc, &mut scene, path, Imports::new(), true, true)?;
        if self.folder.is_some() {
            self.switch_tab(folder::ASSEMBLY)?;
        }
        if doc.views.modules != self.doc.views.modules {
            let before = self.doc.revision;
            self.change(doc);
            if before == self.doc.revision {
                return Err(self.message.clone().into());
            }
        }
        let lab = self.code.files[i].lab.as_mut().unwrap();
        let old = std::mem::replace(&mut lab.scene, scene);
        lab.remember(old);
        self.begin_electronics_placement();
        self.message = report;
        Ok(())
    }

    // Prepare a transient copy. Merely switching workspaces never edits the
    // drawing or writes to an external assembly, even on a first preview.
    fn stage_document(&self) -> Result<(Document, Scene, bool)> {
        let lab = self.code.files[self.code.active]
            .lab
            .as_ref()
            .ok_or("Выберите скетч")?;
        let mut scene = lab.drawing_scene()?.clone();
        let mut doc = match scene.assembly.as_ref() {
            None => self.active_assembly()?,
            Some(link)
                if matches!(
                    link.path.as_str(),
                    examples::WHEEL
                        | examples::ROVER
                        | examples::LINE_ROVER
                        | examples::SONAR_ROVER
                ) =>
            {
                examples::assembly(&link.path)?
            }
            Some(link)
                if link.path == "@active"
                    || (link.path == folder::ASSEMBLY && self.folder.is_some())
                    || self
                        .doc
                        .views
                        .modules
                        .mounts
                        .iter()
                        .any(|m| m.circuit == link.id) =>
            {
                self.active_assembly()?
            }
            Some(_) => self.robot_doc(&target(self, &scene))?,
        };
        let before = doc.views.modules.clone();
        let path = scene
            .assembly
            .as_ref()
            .map_or_else(|| "@active".into(), |l| l.path.clone());
        reconcile(&mut doc, &mut scene, path, Imports::new(), true, true)?;
        let changed = doc.views.modules != before;
        Ok((doc, scene, changed))
    }
    pub(super) fn refresh_stage(&mut self) {
        let result = self.stage_document();
        if let Some(lab) = &mut self.code.files[self.code.active].lab {
            let stage = &mut lab.stage;
            match result {
                Ok((doc, mut scene, changed)) => {
                    let arena = lab.scene.assembly.is_none() && scene.world.chassis.is_some();
                    let measured = rover::Footprint::measure(&doc, &scene);
                    // A fixed assembly uses the CAD XY plane at Z = 0. For a
                    // wheeled assembly use the same frame as the contact solver.
                    if let Some(foot) = &measured {
                        foot.configure_sensors(&mut scene.world);
                    } else {
                        (scene.world.line_sensors, scene.world.sonars) =
                            rover::probes(&doc, &lab.scene, Default::default());
                    }
                    stage.set_model(doc);
                    stage.footprint = measured;
                    let moving = scene
                        .world
                        .chassis
                        .as_ref()
                        .is_some_and(|c| c.traction.is_some());
                    stage.arena = arena || moving;
                    stage.road.active = moving;
                    if changed {
                        stage.notice="Предпросмотр схемы. Нажмите «Расставить в CAD», чтобы добавить устройства в сборку.".into();
                    }
                    if moving {
                        if !stage
                            .footprint
                            .as_ref()
                            .is_some_and(|f| f.configure(&mut scene.world))
                        {
                            scene
                                .world
                                .chassis
                                .as_mut()
                                .unwrap()
                                .traction
                                .as_mut()
                                .unwrap()
                                .wheels
                                .clear();
                            scene.world.line_sensors.clear();
                            scene.world.sonars.clear();
                            stage.road.active = false;
                            stage.notice="Нет контактов CAD. Проверьте колёса на горизонтальных валах, габариты и свободное место на старте.".into();
                        }
                    }
                    if scene.world != lab.scene.world {
                        lab.scene.world = scene.world.clone();
                        lab.running = false;
                        lab.sim = None;
                    }
                    if scene != lab.scene {
                        stage.preview = Some(scene);
                    }
                }
                Err(e) => {
                    *stage = Default::default();
                    stage.notice = e.to_string();
                }
            }
        }
    }

    pub(in crate::editor) fn code_workspace(&mut self, ctx: &Context) {
        self.code.ui(ctx, &self.shell);
        if std::mem::take(&mut self.code.request_demo) {
            self.navigate(WorkspaceMode::Sim);
            return;
        }
        let i = self.code.active;
        if std::mem::take(&mut self.code.request_assembly) {
            if let Err(e) = self.place_circuit() {
                self.code.log = e.to_string();
            }
            return;
        }
        if std::mem::take(&mut self.code.request_link)
            && let Some(lab) = &self.code.files[i].lab
        {
            self.code.binding = Some(Dialog::new(self, &lab.scene));
        }
        if let Some(mut dialog) = self.code.binding.take()
            && dialog.tab == i
        {
            let (close, map) = dialog.show(ctx);
            if close {
                return;
            }
            if let Some(imports) = map {
                match self.apply_link(&dialog, imports) {
                    Ok(()) => {
                        ctx.request_repaint();
                        return;
                    }
                    Err(e) => dialog.error = e.to_string(),
                }
            }
            self.code.binding = Some(dialog);
        }
    }
}
