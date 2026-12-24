use super::*;
use std::path::Path;
// egui's area senses drags behind click-only controls. If movement to a
// button and the press arrive in one frame it can apply the entire delta
// to the window. Only allow a drag that began on its title bar.
pub(super) fn history_window(ctx: &Context, title: &'static str) -> Window<'static> {
    let id = Id::new(title);
    let permit = id.with("title_grab");
    let (pressed, origin) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.press_origin()));
    let movable = if let Some(point) = origin {
        if pressed {
            let style = ctx.style();
            let font = TextStyle::Heading.resolve(&style);
            let height = ctx
                .fonts(|f| f.row_height(&font))
                .max(style.spacing.interact_size.y)
                + style.spacing.window_margin.sum().y;
            let header = ctx
                .memory(|m| m.area_rect(id))
                .is_some_and(|r| r.contains(point) && point.y <= r.top() + height);
            ctx.data_mut(|d| d.insert_temp(permit, header));
            // Ignore the motion that preceded the press.
            false
        } else {
            ctx.data(|d| d.get_temp::<bool>(permit).unwrap_or(false))
        }
    } else {
        true
    };
    Window::new(title).movable(movable)
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Component {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<folder::Link>,
    pub no_cut: bool,
    pub category: usize,
    pub format: String,
    pub zone: String,
    pub remark: String,
    pub pose: assembly::Pose,
    pub mates: Vec<assembly::Mate>,
    pub name: String,
    pub code: String,
    pub group: String,
    pub fixed: bool,
}
#[derive(Default)]
pub(super) struct Panel {
    pub switch: Option<(String, String)>,
    version: String,
    pub dirty: bool,
    pub replace: Option<String>,
    pub history: bool,
    pub impact: Option<String>,
    pub groups: atelier::FolderEdit,
    pub suppress_rows: std::collections::BTreeSet<usize>,
    pub reorder_rows: std::collections::BTreeSet<usize>,
    pub reorder_slot: usize,
    pub reorder_active: Option<bool>,
    pub delete_rows: std::collections::BTreeSet<usize>,
    pub delete_preview: Option<(u64, Box<Document>)>,
    pub stage_preview: Option<(std::rc::Weak<Part>, TextureHandle, String)>,
    pub table: bool,
    pub numbers: drawing::Numbers,
    pub reveal: Option<usize>,
    pending_close: bool,
    exit: bool,
    edit: Option<(usize, Component)>,
    delta: [f64; 3],
    folder: String,
    target: usize,
    axis: usize,
    gap: f64,
}
impl Panel {
    pub fn reset_reorder(&mut self) {
        self.reorder_rows.clear();
        self.reorder_slot = 0;
        self.reorder_active = None;
    }
    pub fn changed(&mut self) {
        self.suppress_rows.clear();
        self.reset_reorder();
        self.stage_preview = None;
        self.impact = None;
        self.delete_preview = None;
        self.delete_rows.clear();
        self.groups = Default::default();
        self.switch = None;
        self.dirty = true;
        self.edit = None;
        self.delta = [0.; 3];
        self.replace = None;
    }
    pub fn saved(&mut self) {
        self.dirty = false;
        self.replace = None;
    }
}
pub(super) fn write_file(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    if !replace {
        return storage::create(path, bytes);
    }
    replace_file(path, bytes, |temp, target| std::fs::rename(temp, target))
}
fn replace_file(
    path: &Path,
    bytes: &[u8],
    commit: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> Result<()> {
    if !path.is_file() || path.is_symlink() {
        return Err("Выберите обычный файл".into());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("sldrcad");
    let bak = path.with_extension(format!("{stamp}.bak.{ext}"));
    let temp = path.with_extension(format!("{stamp}.tmp"));
    write_file(&temp, bytes, false)?;
    let mut backup = std::fs::File::create_new(&bak)?;
    std::io::copy(&mut std::fs::File::open(path)?, &mut backup)?;
    backup.sync_all()?;
    drop(backup);
    commit(&temp, path)?;
    Ok(())
}
impl Profile {
    pub(super) fn validate_sketch(&self) -> Result<()> {
        if self.plane >= 3
            || !self.features.is_empty()
            || !self.details.is_empty()
            || self.points.len() > 512
            || (self.book.is_none()
                && if self.tool == Tool::Poly {
                    self.points.len() < 3
                } else {
                    self.points.len() != 2
                })
            || self
                .points
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() > 1e7)
        {
            return Err("Некорректный эскиз".into());
        }
        if let Some(b) = &self.book {
            b.validate()?;
        }
        self.check_rules()
    }
}
impl Part {
    pub(super) fn bounds(&self, axis: usize) -> [f64; 2] {
        if let Some((lo, hi)) = self.world_box() {
            return [lo[axis], hi[axis]];
        }
        Self::mesh_bounds(&self.mesh, axis)
    }
    pub(super) fn mesh_bounds(mesh: &Mesh, axis: usize) -> [f64; 2] {
        mesh.positions
            .iter()
            .map(|p| [p.x, p.y, p.z][axis])
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], x| {
                [lo.min(x), hi.max(x)]
            })
    }
}
impl Document {
    pub(super) fn plane_name(&self, spec: &Profile) -> &str {
        self.views
            .supports
            .get(&spec.shared.unwrap_or(spec.model_id))
            .map(String::as_str)
            .unwrap_or_else(|| {
                if spec.mount.is_some() {
                    "Грань"
                } else {
                    PLANES[spec.plane]
                }
            })
    }
    pub(super) fn file_format(&self) -> &'static str {
        let mut profiles = self
            .parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .map(|p| &p.spec)
            .chain(&self.sketches)
            .chain(
                self.versions
                    .iter()
                    .flat_map(|v| v.profiles.iter().chain(&v.sketches)),
            );
        if !self.views.empty_patterns.is_empty()
            || self.versions.iter().any(|v| !v.views.empty_patterns.is_empty())
            || profiles.clone().filter_map(Profile::array_link).any(|l| l.carrier.is_some()
                || l.definition.as_ref().is_some_and(|d| !d.excluded.is_empty()))
        {
            return "solidarcad.sketch/51";
        }
        if profiles.clone().any(|p| p.base.as_ref().is_some_and(|op| op.linked_axes())) {
            return "solidarcad.sketch/50";
        }
        if profiles.clone().any(|p| {
            p.base.as_ref().is_some_and(|op| op.path_binding().is_some())
        }) {
            return "solidarcad.sketch/49";
        }
        if self.views.modules.has_drives() || self.versions.iter().any(|v| v.views.modules.has_drives()) {
            return "solidarcad.sketch/48";
        }
        if profiles.clone().any(|p| p.array_link().is_some()) {
            return "solidarcad.sketch/47";
        }
        if !self.views.meshes.is_empty() || self.versions.iter().any(|v| !v.views.meshes.is_empty())
            || profiles.clone().any(Profile::packed_snapshot)
        {
            return "solidarcad.sketch/46";
        }
        if !self.views.modules.empty() || self.versions.iter().any(|v| !v.views.modules.empty()) {
            return "solidarcad.sketch/45";
        }
        if profiles.clone().any(Profile::has_revolution) {
            return "solidarcad.sketch/44";
        }
        if profiles.clone().any(Profile::has_join_inputs) {
            return "solidarcad.sketch/43";
        }
        if profiles.clone().any(|p| p.cut_groups().next().is_some()) {
            return "solidarcad.sketch/42";
        }
        if profiles.clone().any(|p| p.component.mates.iter().any(|m| m.is_planar()))
            || self.views.build.has_planar_pairs()
            || self.versions.iter().any(|v| v.views.build.has_planar_pairs())
        {
            return "solidarcad.sketch/41";
        }
        if profiles.clone().any(|p| p.component.mates.iter().any(|m| m.is_spherical()))
            || self.views.build.has_spherical_pairs()
            || self.versions.iter().any(|v| v.views.build.has_spherical_pairs())
        {
            return "solidarcad.sketch/40";
        }
        if profiles.clone().any(|p| p.component.mates.iter().any(|m| m.is_screw()))
            || self.views.build.has_screw_pairs()
            || self.versions.iter().any(|v| v.views.build.has_screw_pairs())
        {
            return "solidarcad.sketch/39";
        }
        if profiles.clone().any(|p| p.component.mates.iter().any(|m| m.is_cylindrical()))
            || self.views.build.has_cylindrical_pairs()
            || self.versions.iter().any(|v| v.views.build.has_cylindrical_pairs())
        {
            return "solidarcad.sketch/38";
        }
        if profiles.clone().any(|p| p.component.mates.iter().any(|m| m.has_limits()))
            || self.views.build.has_joint_limits()
            || self.versions.iter().any(|v| v.views.build.has_joint_limits())
        {
            return "solidarcad.sketch/37";
        }
        let tree_data = |views:&viewport::Views| !views.tree.empty() || views.build.has_joint_metadata();
        if profiles.clone().any(|p| p.component.mates.iter().any(|m| !m.info.empty()))
            || tree_data(&self.views) || self.versions.iter().any(|v|tree_data(&v.views)) {
            return "solidarcad.sketch/36";
        }
        if profiles.clone().any(|p| p.component.mates.iter().any(|m| m.is_pair()))
            || self.views.build.has_kinematic_pairs()
            || self.versions.iter().any(|v| v.views.build.has_kinematic_pairs())
        {
            return "solidarcad.sketch/35";
        }
        if self.views.has_review_anchors()
            || self.versions.iter().any(|v| v.views.has_review_anchors())
        {
            return "solidarcad.sketch/34";
        }
        if self.views.has_sets() || self.versions.iter().any(|v| v.views.has_sets()) {
            return "solidarcad.sketch/33";
        }
        if profiles.clone().any(Profile::anchored_limits) {
            return "solidarcad.sketch/32";
        }
        if profiles
            .clone()
            .any(|p| p.component.mates.iter().any(|m| m.disabled))
            || self.views.build.has_disabled_mates()
            || self
                .versions
                .iter()
                .any(|v| v.views.build.has_disabled_mates())
        {
            return "solidarcad.sketch/31";
        }
        if self.views.build.has_folders()
            || self.versions.iter().any(|v| v.views.build.has_folders())
        {
            return "solidarcad.sketch/30";
        }
        if self.views.build.has_datum_steps()
            || self
                .versions
                .iter()
                .any(|v| v.views.build.has_datum_steps())
        {
            return "solidarcad.sketch/29";
        }
        if self.views.build.has_sketch_steps()
            || self
                .versions
                .iter()
                .any(|v| v.views.build.has_sketch_steps())
        {
            return "solidarcad.sketch/28";
        }
        if !self.views.build.is_empty()
            || self.versions.iter().any(|v| !v.views.build.is_empty())
            || profiles
                .clone()
                .any(|p| p.component.mates.iter().any(|m| m.before.is_some()))
        {
            return "solidarcad.sketch/27";
        }
        if profiles
            .clone()
            .any(|p| p.component.mates.iter().any(|m| m.anchored_faces()))
        {
            return "solidarcad.sketch/26";
        }
        if profiles.any(|p| p.parent_row().is_some() || p.operations3().any(|op| op.requires_v25()))
        {
            return "solidarcad.sketch/25";
        }
        if !self.views.production.is_empty()
            || self.versions.iter().any(|v| !v.views.production.is_empty())
        {
            return "solidarcad.sketch/24";
        }
        if self
            .parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .map(|p| &p.spec)
            .chain(&self.sketches)
            .chain(
                self.versions
                    .iter()
                    .flat_map(|v| v.profiles.iter().chain(&v.sketches)),
            )
            .any(|p| p.operations3().any(|op| op.requires_v23()))
        {
            return "solidarcad.sketch/23";
        }
        if self.views.configs.is_some()
            || self.versions.iter().any(|v| v.views.configs.is_some())
            || self
                .parts
                .iter()
                .chain(self.deferred.iter().map(|(p, _)| p))
                .map(|p| &p.spec)
                .chain(&self.sketches)
                .chain(
                    self.versions
                        .iter()
                        .flat_map(|v| v.profiles.iter().chain(&v.sketches)),
                )
                .any(|p| p.operations3().any(|op| op.requires_v22()))
        {
            return "solidarcad.sketch/22";
        }
        if !self.views.supports.is_empty()
            || self.versions.iter().any(|v| !v.views.supports.is_empty())
            || !self.views.finishes.is_empty()
            || self.versions.iter().any(|v| !v.views.finishes.is_empty())
            || !self.views.local_edits.is_empty()
            || self
                .versions
                .iter()
                .any(|v| !v.views.local_edits.is_empty())
        {
            return "solidarcad.sketch/21";
        }
        if self
            .parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .map(|p| &p.spec)
            .chain(self.versions.iter().flat_map(|v| v.profiles.iter()))
            .any(|p| {
                p.component
                    .source
                    .as_ref()
                    .is_some_and(|l| !l.members.is_empty())
            })
        {
            return "solidarcad.sketch/20";
        }
        // Old readers would put the name on the wrong side of a cut.
        if self
            .parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .map(|p| &p.spec)
            .chain(&self.sketches)
            .chain(
                self.versions
                    .iter()
                    .flat_map(|v| v.profiles.iter().chain(&v.sketches)),
            )
            .any(|p| p.operations3().any(|op| op.requires_v19()))
        {
            return "solidarcad.sketch/19";
        }
        // An older reader must not turn a drafted wall back into a prism.
        if self
            .parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .map(|p| &p.spec)
            .chain(&self.sketches)
            .chain(
                self.versions
                    .iter()
                    .flat_map(|v| v.profiles.iter().chain(&v.sketches)),
            )
            .any(Profile::has_draft_angle)
        {
            return "solidarcad.sketch/18";
        }
        if self
            .variables
            .iter()
            .chain(self.versions.iter().flat_map(|v| v.variables.iter()))
            .any(|v| v.favorite)
            || !self.views.items.is_empty()
            || self.drawing.linked_positions()
            || self
                .versions
                .iter()
                .any(|v| !v.views.items.is_empty() || v.drawing.linked_positions())
        {
            return "solidarcad.sketch/17";
        }
        if self
            .parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .map(|p| &p.spec)
            .chain(self.versions.iter().flat_map(|v| v.profiles.iter()))
            .any(|p| p.operations3().any(|op| op.requires_v17()))
        {
            return "solidarcad.sketch/17";
        }
        if self
            .parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .map(|p| &p.spec)
            .chain(self.versions.iter().flat_map(|v| v.profiles.iter()))
            .any(|p| {
                p.operations3()
                    .any(|op| op.key == "split_body" && op.args["bounded"] == true)
            })
            || !self.views.sequence.is_empty()
            || self.versions.iter().any(|v| !v.views.sequence.is_empty())
        {
            return "solidarcad.sketch/16";
        }
        if !self.views.paused_order.is_empty()
            || self
                .versions
                .iter()
                .any(|v| !v.views.paused_order.is_empty())
        {
            return "solidarcad.sketch/15";
        }
        if self
            .parts
            .iter()
            .chain(self.deferred.iter().map(|(p, _)| p))
            .map(|p| &p.spec)
            .chain(&self.sketches)
            .chain(self.versions.iter().flat_map(|v| v.profiles.iter()))
            .any(|p| {
                p.operations3().any(|o| {
                    matches!(o.key.as_str(), "split_body" | "split_result")
                        && o.args["plane"] == "face"
                })
            })
        {
            return "solidarcad.sketch/15";
        }
        if !self.deferred.is_empty()
            || self
                .parts
                .iter()
                .map(|p| &p.spec)
                .chain(&self.sketches)
                .chain(self.versions.iter().flat_map(|v| v.profiles.iter()))
                .any(|p| p.operations3().any(|o| o.requires_v14()))
        {
            return "solidarcad.sketch/14";
        }
        if self
            .parts
            .iter()
            .map(|p| &p.spec)
            .chain(&self.sketches)
            .chain(self.versions.iter().flat_map(|v| v.profiles.iter()))
            .any(Profile::needs_v13)
            || self.views.needs_v13()
            || self.versions.iter().any(|s| s.views.needs_v13())
        {
            return "solidarcad.sketch/13";
        }
        if self.parts.iter().any(|p| p.spec.has_model())
            || !self.views.is_empty()
            || self
                .versions
                .iter()
                .any(|v| !v.views.is_empty() || v.profiles.iter().any(Profile::has_model))
        {
            return "solidarcad.sketch/12";
        }
        // An older reader would silently discard the direction, face and offset.
        let new_data = |p: &Profile| {
            p.mount.is_some() || p.pull.is_some() || p.features.iter().any(|f| f.pull.is_some())
        };
        if self.parts.iter().any(|p| new_data(&p.spec))
            || self.sketches.iter().any(new_data)
            || self
                .versions
                .iter()
                .any(|v| v.profiles.iter().chain(&v.sketches).any(new_data))
        {
            "solidarcad.sketch/11"
        } else {
            "solidarcad.sketch/10"
        }
    }
    pub(super) fn name(&self, i: usize) -> String {
        let c = &self.parts[i].spec.component;
        let name = if c.name.trim().is_empty() {
            c.source.as_ref().map_or_else(
                || format!("Тело {}", i + 1),
                |link| {
                    if link.bodies.len() == 1 {
                        stem(&link.file).to_owned()
                    } else {
                        format!("{} · {}", stem(&link.file), link.offset + 1)
                    }
                },
            )
        } else {
            c.name.clone()
        };
        format!("{} {}", c.code, name).trim().into()
    }
    fn summary(&self) -> String {
        let total = self.finished_parts().fold(0., |acc, (_, p)| acc + p.volume);
        let (position, end) = self.build_range();
        let marker = position.map_or_else(|| "по телам".into(), |k| format!("{k}/{end}"));
        format!(
            "Этап {marker} · тел {} · эскизов {} · {total:.1} мм³",
            self.finished_parts().count(),
            self.sketches.len()
        )
    }
    pub(super) fn package(&self, folder: &Path) -> Result<()> {
        if self.parts.is_empty() {
            return Err("Добавьте тело".into());
        }
        publish_package(folder, |dir| self.write_components(dir))
    }
    fn write_components(&self, folder: &Path) -> Result<()> {
        let mut csv = String::from(
            "\u{feff}Позиция;Обозначение;Наименование;Группа;Фиксация;Объём мм³;STEP\r\n",
        );
        for (position, (i, p)) in self.finished_parts().enumerate() {
            let c = &p.spec.component;
            let quote = |v: &str| {
                let v = v.replace(['\n', '\r', '\t'], " ");
                let prefix = if v.trim_start().starts_with(['=', '+', '-', '@']) {
                    "'"
                } else {
                    ""
                };
                format!("\"{prefix}{}\"", v.replace('"', "\"\""))
            };
            let file = format!("part-{:03}.step", position + 1);
            write_file(&folder.join(&file), p.step()?.as_bytes(), false)?;
            csv.push_str(&format!(
                "{};{};{};{};{};{};{}\r\n",
                position + 1,
                quote(&c.code),
                quote(&if c.name.is_empty() {
                    format!("Тело {}", i + 1)
                } else {
                    c.name.clone()
                }),
                quote(&c.group),
                if self.grounded(i) { "Да" } else { "Нет" },
                format!("{:.4}", p.volume).replace('.', ","),
                file
            ));
        }
        write_file(&folder.join("components.csv"), csv.as_bytes(), false)
    }
}
// Do not expose a partial STEP set if a later conversion or the CSV fails.
fn publish_package(folder: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    if folder.file_name().is_none() || folder.try_exists()? || folder.is_symlink() {
        return Err("Для комплекта STEP выберите новую папку".into());
    }
    let parent = folder.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let pending = tempfile::Builder::new().prefix(".kinetra-step-").tempdir_in(parent)?;
    write(pending.path())?;
    if folder.try_exists()? || folder.is_symlink() {
        return Err("Папка экспорта уже занята".into());
    }
    std::fs::rename(pending.path(), folder)?;
    let _ = pending.keep();
    Ok(())
}
impl Editor {
    pub(super) fn travel(&mut self, forward: bool) {
        if self.draft.is_some() {
            return;
        }
        if (if forward {self.redo.is_empty()} else {self.undo.is_empty()}) || !self.begin_edit() {
            return;
        }
        if let Some(previous) = (if forward {self.redo.last()} else {self.undo.last()})
            && let Err(e) = self.check_shared_history(previous) {
            self.message = e.to_string();
            return;
        }
        let (from, to) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(doc) = from.pop() {
            to.push(std::mem::replace(&mut self.doc, doc));
            self.cancel_model_tool();
            self.sheet.invalidate();
            self.assembly.clear();
            self.project.changed();
            self.project.dirty = self.saved_revision != self.doc.revision;
            self.reset_scene();
            self.release_idle_edits();
        }
    }
    fn reset_scene(&mut self) {
        self.binding = None;
        self.nav.reset_selection();
        self.step_list = None;
        self.controls = Controls::default();
        self.face = None;
        self.texture = None;
        self.solo = false;
        self.message.clear();
    }
    pub(super) fn store_sketch(&mut self) {
        let Some(d) = &self.draft else { return };
        if d.unfinished() {
            self.message = "Сначала завершите команду или нажмите Esc".into();
            return;
        }
        if d.index.is_some() || (!d.closed && d.spec.book.is_none()) {
            return;
        }
        if let Err(e) = d.spec.validate_sketch() {
            self.message = e.to_string();
            return;
        }
        if d.saved.is_some()
            && (d.migration_unchanged()
                || d.saved
                    .is_some_and(|k| self.doc.sketches.get(k) == Some(&d.spec)))
        {
            self.last_sketch = Some(d.spec.model_id);
            self.draft = None;
            self.message.clear();
            return;
        }
        let mut doc = self.doc.clone();
        if let Some(k) = d.saved {
            doc.sketches[k] = d.spec.clone()
        } else if doc.sketches.len() + doc.deferred_sketches.len() < 100 {
            let mut spec = d.spec.clone();
            spec.model_id = doc.next_id();
            if let Some(name) = &d.support_name {
                doc.views.supports.insert(spec.model_id, name.clone());
            }
            doc.sketches.push(spec)
        } else {
            self.message = "Предел — 100 эскизов".into();
            return;
        }
        let result = match d.saved {
            Some(_) => doc.solve_edited_inputs(),
            None => doc.solve(),
        };
        if let Err(e) = result {
            self.offer_binding(&*e);
            self.message = e.to_string();
            return;
        }
        let last_sketch = doc
            .sketches
            .get(d.saved.unwrap_or(doc.sketches.len() - 1))
            .map(|s| s.model_id);
        let edited = d.saved.is_some();
        let count = doc.parts.len();
        let previous = self.doc.parts.len();
        if !self.apply_rebuilt_model(doc) {
            return;
        }
        self.last_sketch = last_sketch;
        self.draft = None;
        self.message = if previous != count {
            format!("Эскиз обновлён · тел было {previous}, стало {count}")
        } else if edited {
            "Эскиз обновлён".into()
        } else {
            "Эскиз добавлен в дерево".into()
        };
    }
    pub(super) fn sketch_tree(&mut self, ui: &mut Ui) {
        if self.doc.sketches.is_empty() {
            return;
        }
        heading(ui, "ЭСКИЗЫ");
        let mut delete = None;
        let mut edit = None;
        ui.add_enabled_ui(self.draft.is_none() && !self.picking_plane, |ui| {
            for (i, s) in self.doc.sketches.iter().enumerate() {
                ui.horizontal(|ui| {
                    if self.pull.is_none() {
                        let show = self.sketch_overlay.visible(&self.doc, s.model_id);
                        if small_icon(
                            ui,
                            if show { "Eye" } else { "EyeOff" },
                            if show {
                                "Скрыть эскиз"
                            } else {
                                "Показать эскиз"
                            },
                        )
                        .clicked()
                        {
                            self.sketch_overlay.show(s.model_id, !show);
                        }
                    }
                    let plane = self.doc.plane_name(s);
                    if ui
                        .selectable_label(
                            self.pull
                                .as_ref()
                                .is_some_and(|c| c.source_index() == Some(i)),
                            format!("Эскиз {} · {plane}", i + 1),
                        )
                        .clicked()
                    {
                        edit = Some(i)
                    }
                    if self.pull.is_none()
                        && ui
                            .small_button("×")
                            .on_hover_text("Удалить эскиз")
                            .clicked()
                    {
                        delete = Some(i)
                    }
                });
            }
        });
        if let Some(k) = delete {
            let mut doc = self.doc.clone();
            if doc.used_by_body(doc.sketches[k].model_id) {
                self.message = "Эскиз используется телами. Сначала отключите связь".into();
                return;
            }
            doc.sketches.remove(k);
            self.change(doc);
        }
        if let Some(k) = edit {
            if self.pull.is_some() {
                self.switch_pull_sketch(k);
                return;
            }
            self.edit_saved_sketch(k);
        }
        ui.separator();
    }
    pub(super) fn edit_saved_sketch(&mut self, k: usize) {
        if !self.begin_edit() { return; }
        self.cancel_model_tool();
        self.reset_scene();
        self.shell.mode = WorkspaceMode::Model;
        let mut d = Draft::new(self.doc.sketches[k].clone(), None);
        d.saved = Some(k);
        d.support_name = self.doc.views.supports.get(&d.spec.model_id).cloned();
        d.studio_start();
        if let Some(a)=&mut d.studio{a.begin_selection();}
        self.plane = d.spec.plane;
        self.draft = Some(d);
    }
    pub(super) fn toggle_visibility(&mut self, i: usize) {
        let mut doc = self.doc.clone();
        if doc.hidden.contains(&i) {
            doc.hidden.retain(|&x| x != i);
            doc.selected = Some(i)
        } else {
            doc.hidden.push(i);
            if doc.selected == Some(i) {
                doc.selected = (0..doc.parts.len()).find(|j| !doc.hidden.contains(j))
            }
        }
        self.change(doc)
    }
    fn place(&mut self, i: usize, c: Component, delta: [f64; 3], copy: bool) -> Result<()> {
        let mut spec = self.doc.parts[i].spec.clone();
        if copy && self.doc.parts.len() >= 100 {
            return Err("Предел — 100 тел".into());
        }
        if !copy && self.doc.grounded(i) && delta != [0.; 3] {
            return Err("Сначала снимите фиксацию и примените".into());
        }
        spec.component = c;
        if copy {
            spec.component.source = None;
            spec.refresh_pattern(None)?;
            spec.remap_owner(self.doc.next_id());
            spec.model_id = self.doc.next_id();
            spec.component.fixed = false;
            spec.component.mates.clear();
        }
        for k in 0..3 {
            spec.component.pose.t[k] += delta[k]
        }
        let part = Rc::new(spec.make()?);
        let mut doc = self.doc.clone();
        if copy {
            doc.selected = Some(doc.parts.len());
            doc.parts.push(part)
        } else {
            doc.parts[i] = part;
        }
        doc.solve()?;
        self.change(doc);
        Ok(())
    }
    fn components(&mut self, ui: &mut Ui) {
        ui.label(self.doc.summary());
        let mut visible = None;
        let mut select = None;
        ScrollArea::vertical()
            .id_salt("components")
            .max_height(155.)
            .show(ui, |ui| {
                Grid::new("bom").striped(true).show(ui, |ui| {
                    for title in ["Вид", "Компонент", "Группа", "Положение", "мм³"]
                    {
                        ui.strong(title);
                    }
                    ui.end_row();
                    for (i, p) in self.doc.finished_parts() {
                        let c = &p.spec.component;
                        let mut shown = !self.doc.hidden.contains(&i);
                        if ui.checkbox(&mut shown, "").changed() {
                            visible = Some(i)
                        }
                        if ui
                            .selectable_label(
                                Some(i) == self.doc.selected,
                                format!("{}  {}", i + 1, self.doc.name(i)),
                            )
                            .clicked()
                        {
                            select = Some(i)
                        }
                        ui.label(&c.group);
                        ui.label(if self.doc.grounded(i) {
                            "База"
                        } else {
                            "Свободно"
                        });
                        ui.monospace(format!("{:.2}", p.volume));
                        ui.end_row();
                    }
                });
            });
        if let Some(i) = visible {
            self.toggle_visibility(i);
        }
        if let Some(i) = select {
            if self.doc.hidden.contains(&i) {
                self.toggle_visibility(i)
            } else {
                self.doc.selected = Some(i);
                self.reset_scene();
            }
        }
        if let Some(i) = self.doc.selected {
            ui.separator();
            let panel = &mut self.project;
            if panel.edit.as_ref().map(|x| x.0) != Some(i) {
                panel.edit = Some((i, self.doc.parts[i].spec.component.clone()));
                panel.delta = [0.; 3];
            }
            let (_, c) = panel.edit.as_mut().unwrap();
            let field_width = (ui.available_width() - 120.).clamp(140., 380.);
            for (name, v) in [
                ("Наименование", &mut c.name),
                ("Обозначение", &mut c.code),
                ("Группа узла", &mut c.group),
                ("Формат", &mut c.format),
                ("Зона", &mut c.zone),
                ("Примечание", &mut c.remark),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized([108., 18.], Label::new(name));
                    ui.add_sized([field_width, 18.], TextEdit::singleline(v).char_limit(64));
                });
            }
            ComboBox::from_id_salt("category")
                .selected_text(*drawing::CATEGORIES.get(c.category).unwrap_or(&"Детали"))
                .show_ui(ui, |ui| {
                    for (j, name) in drawing::CATEGORIES.iter().enumerate() {
                        ui.selectable_value(&mut c.category, j, *name);
                    }
                });
            ui.checkbox(&mut c.no_cut, "Не рассекать в сборочном разрезе");
            ui.checkbox(&mut c.fixed, "Зафиксировать положение");
            ui.horizontal(|ui| {
                for (axis, d) in ["ΔX", "ΔY", "ΔZ"].into_iter().zip(&mut panel.delta) {
                    ui.label(axis);
                    ui.add(DragValue::new(d).speed(0.5).suffix(" мм"));
                }
            });
            if self.doc.parts.len() > 1 {
                ui.collapsing(
                    "Разместить за габаритом другого тела",
                    |ui| {
                        if panel.target >= self.doc.parts.len() || panel.target == i {
                            panel.target = if i == 0 { 1 } else { 0 }
                        }
                        ComboBox::from_id_salt("reference")
                            .selected_text(self.doc.name(panel.target))
                            .show_ui(ui, |ui| {
                                for j in 0..self.doc.parts.len() {
                                    if i != j {
                                        ui.selectable_value(&mut panel.target, j, self.doc.name(j));
                                    }
                                }
                            });
                        ui.horizontal(|ui| {
                            for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
                                ui.selectable_value(&mut panel.axis, k, *name);
                            }
                            ui.label("Зазор");
                            ui.add(DragValue::new(&mut panel.gap).speed(0.1));
                            if ui.button("Рассчитать сдвиг").clicked() {
                                let a = panel.axis;
                                panel.delta[a] = self.doc.parts[panel.target].bounds(a)[1]
                                    + panel.gap
                                    - self.doc.parts[i].bounds(a)[0];
                            }
                        });
                    },
                );
            }
            let meta = c.clone();
            let delta = panel.delta;
            let mut action = None;
            ui.horizontal(|ui| {
                if ui.button("Применить").clicked() {
                    action = Some(false)
                }
                if ui.button("Создать копию").clicked() {
                    action = Some(true)
                }
                if ui.button("Сброс").clicked() {
                    panel.edit = None;
                }
            });
            if let Some(copy) = action {
                self.message = match self.place(i, meta, delta, copy) {
                    Ok(()) => "Размещение обновлено".into(),
                    Err(e) => e.to_string(),
                };
            }
        }
        ui.separator();
        ui.label("Все тела, включая скрытые · новая папка");
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.project.folder).hint_text("Путь к папке"));
            if ui.button("Выгрузить STEP и CSV").clicked() {
                self.message = match self.doc.package(Path::new(self.project.folder.trim())) {
                    Ok(()) => "Комплект сохранён".into(),
                    Err(e) => e.to_string(),
                };
            }
        });
        if !self.message.is_empty() {
            ui.colored_label(ui.colors().accent, &self.message);
        }
    }

    pub(super) fn project_windows(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.project.exit
            && (self.has_pending_changes() || self.draft.is_some())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.project.pending_close = true;
        }
        if self.project.pending_close {
            Modal::new(Id::new("close-project")).show(ctx, |ui| {
                title(ui, "Несохранённые изменения");
                ui.label("В проекте остались изменения.");
                ui.horizontal(|ui| {
                    if ui.button("Продолжить работу").clicked() {
                        self.project.pending_close = false;
                    }
                    if self.folder.is_some()
                        && self.draft.is_none()
                        && ui.add(primary("Сохранить всё и выйти")).clicked()
                    {
                        self.project.pending_close = false;
                        if self.save_all_ui() {
                            self.project.exit = true;
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                    }
                    if ui.button("Выйти без сохранения").clicked() {
                        self.project.exit = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                });
            });
        }
        if self.legacy || self.draft.is_some() || self.mode() == WorkspaceMode::Code {
            return;
        }
        if let Some((source, destination)) = self.project.switch.clone() {
            Modal::new(Id::new("switch-project")).show(ctx, |ui| {
                title(ui, "Смена проекта");
                ui.label("Вкладки CAD или Arduino содержат изменения. Закрыть их без сохранения?");
                ui.horizontal(|ui| {
                    if ui.button("Остаться").clicked() {
                        self.project.switch = None;
                    }
                    if self.folder.is_some() && ui.add(primary("Сохранить всё и открыть")).clicked()
                    {
                        self.project.switch = None;
                        if self.save_all_ui() {
                            self.switch_project(source.clone(), destination.clone());
                        }
                    }
                    if ui.button("Без сохранения").clicked() {
                        self.project.switch = None;
                        self.switch_project(source, destination);
                    }
                });
            });
        }
        if self.mode() != WorkspaceMode::Home
            && !ctx.wants_keyboard_input()
            && self.project.replace.is_none()
            && self.project.switch.is_none()
            && self.project_form.is_none()
            && self.shell.save_path.is_none()
        {
            if command_key(ctx, Key::N).is_some() {
                self.new_form()
            }
            if command_key(ctx, Key::O).is_some() {
                self.open_form()
            }
            if self.draft.is_none() {
                for redo in history_keys(ctx) {
                    self.travel(redo)
                }
            }
            if let Some(mods) = command_key(ctx, Key::S) {
                if mods.shift && self.folder.is_some() {
                    self.save_all_ui();
                } else if mods.shift {
                    self.shell.save_path = Some(self.path.clone());
                } else {
                    self.io(1)
                }
            }
        }
        if let Some(path) = self.project.replace.clone() {
            Window::new("Сохранение проекта")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Обновить {path}? Предыдущая версия останется рядом в .bak.sldrcad."
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Сохранить с копией").clicked() {
                            self.project.replace = None;
                            let old = std::mem::replace(&mut self.path, path);
                            self.message = match self.file(3) {
                                Ok(()) => "Файл сохранён".into(),
                                Err(e) => {
                                    self.path = old;
                                    e.to_string()
                                }
                            };
                        }
                        if ui.button("Отмена").clicked() {
                            self.project.replace = None;
                        }
                    });
                });
        }
        if self.mode() == WorkspaceMode::Home {
            return;
        }
        let mut open = self.project.table;
        if open {
            Window::new("Компоненты и размещение")
                .open(&mut open)
                .default_width(510.)
                .vscroll(true)
                .show(ctx, |ui| self.components(ui));
        }
        self.project.table = open;
        let mut history = self.project.history;
        if history {
            history_window(ctx, "История и версии")
                .default_width(510.)
                .open(&mut history)
                .vscroll(true)
                .show(ctx, |ui| self.history_contents(ui));
        }
        if history {
            self.folder_editor(ctx);
        } else {
            self.project.groups = Default::default();
            self.project.suppress_rows.clear();
            self.project.reset_reorder();
            self.project.stage_preview = None;
            self.project.impact = None;
            self.project.delete_preview = None;
            self.project.delete_rows.clear();
        }
        self.project.history = history;
    }
}
impl Editor {
    fn history_contents(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            // Reserve enough space for every menu title at Windows 200%.
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_enabled_ui(self.history_editable(), |ui| self.scene_history(ui));
            self.impact_menu(ui);
            self.deletion_menu(ui);
            if ui
                .add_enabled(self.history_editable(), Button::new("Папки"))
                .clicked()
            {
                self.project.groups.open = true;
            }
            if ui.available_size_before_wrap().x < 68. {
                ui.end_row();
            }
            ui.add_enabled_ui(self.history_editable(), |ui| self.reorder_menu(ui));
            if ui.available_size_before_wrap().x < 74. {
                ui.end_row();
            }
            ui.add_enabled_ui(self.history_editable(), |ui| self.suppress_menu(ui));
        });
        ui.label(self.doc.summary());
        if self.show_build_controls() {
            self.timeline_controls(ui, false);
        }
        ui.separator();
        if let Some(text) = &self.project.impact {
            // Leave room for confirmation, the session heading and a full row.
            let room = ui.clip_rect().bottom() - ui.cursor().top() - 114.;
            ScrollArea::vertical()
                .id_salt(("impact_result", text))
                .auto_shrink([false, true])
                .min_scrolled_height(42.)
                .max_height(room.clamp(42., 136.))
                .show(ui, |ui| {
                    ui.label(text);
                });
            ui.horizontal_wrapped(|ui| {
                let pending = self.project.delete_preview.is_some();
                if pending
                    && ui
                        .add_enabled(
                            self.history_editable(),
                            Button::new("Удалить перечисленное"),
                        )
                        .clicked()
                {
                    self.confirm_deletion();
                }
                if ui
                    .small_button(if pending {
                        "Отмена"
                    } else {
                        "Скрыть отчёт"
                    })
                    .clicked()
                {
                    self.project.impact = None;
                    self.project.delete_preview = None;
                    self.project.delete_rows.clear();
                }
            });
        } else {
            // The read-only report replaces the edit form. Stacking the two
            // scroll areas in front of session history used to clip its cursor.
            self.history_edit_form(ui);
        }
        ui.separator();
        self.session_history(ui);
    }
    fn history_edit_form(&mut self, ui: &mut Ui) {
        self.feature_history(ui);
        heading(ui, "ВЕРСИИ В ФАЙЛЕ");
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.project.version)
                    .char_limit(64)
                    .hint_text("Название версии"),
            );
            if ui
                .add_enabled(
                    self.doc.versions.len() < 16 && !self.project.version.trim().is_empty(),
                    Button::new("Запомнить"),
                )
                .clicked()
            {
                self.checkpoint();
            }
        });
        let mut event = None;
        for (k, v) in self.doc.versions.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(&v.name);
                if ui.small_button("Восстановить").clicked() {
                    event = Some((k, true))
                }
                if ui.small_button("×").clicked() {
                    event = Some((k, false))
                }
            });
        }
        if let Some((k, restore)) = event {
            if restore {
                if let Err(e) = self.restore_version(k) {
                    self.message = e.to_string()
                }
            } else {
                let mut doc = self.doc.clone();
                doc.versions.remove(k);
                self.change(doc);
            }
        }
    }
    fn session_history(&mut self, ui: &mut Ui) {
        heading(ui, "ИСТОРИЯ СЕАНСА");
        ui.small("Выберите состояние для перехода. Новая правка заменит последующие состояния.");

        // Keep the stage controls reachable even after many changes.
        // Scroll on a transition only, so the user can read older rows.
        let pos = self.undo.len();
        let mut dest = pos;
        let key = ui.id().with("last_session_revision");
        // A taller report (or resizing the window) can clip the last row
        // without changing the model. Recenter once on that transition too.
        let visible = ui.clip_rect().bottom() - ui.cursor().top() - 3.;
        let height = ui.available_height().min(visible).clamp(24., 172.);
        let list_height = height.round() as u32;
        let current = (pos, self.doc.revision, list_height);
        let reveal = ui.data_mut(|data| {
            let previous = data.get_temp::<(usize, u64, u32)>(key);
            data.insert_temp(key, current);
            previous != Some(current)
        });
        ScrollArea::vertical()
            .id_salt("session_rows")
            .min_scrolled_height(24.)
            .max_height(height)
            .animated(false)
            .show(ui, |ui| {
                for (i, d) in self
                    .undo
                    .iter()
                    .chain([&self.doc])
                    .chain(self.redo.iter().rev())
                    .enumerate()
                {
                    let row = ui.selectable_label(pos == i, format!("{:02}   {}", i, d.summary()));
                    if reveal && pos == i {
                        row.scroll_to_me(Some(Align::Center));
                    }
                    if row.clicked() {
                        dest = i;
                    }
                }
            });
        for _ in 0..pos.abs_diff(dest) {
            self.travel(dest > pos)
        }
    }
    fn checkpoint(&mut self) {
        let mut doc = self.doc.clone();
        doc.versions.push(Snapshot {
            views: doc.views.clone(),
            variables: doc.variables.clone(),
            selected: doc.selected,
            drawing: doc.drawing.clone(),
            name: std::mem::take(&mut self.project.version),
            profiles: doc.stored_profiles(),
            sketches: doc.stored_sketches(),
            hidden: doc.stored_hidden(),
        });
        self.change(doc)
    }
    fn restore_version(&mut self, k: usize) -> Result<()> {
        let v = self.doc.versions[k].clone();
        let d = File::restore(File {
            parameter_workbook: false,
            views: v.views,
            selected: v.selected,
            drawing: v.drawing,
            variables: v.variables,
            format: self.doc.file_format().into(),
            versions: self.doc.versions.clone(),
            profiles: v.profiles,
            sketches: v.sketches,
            hidden: v.hidden,
        })?;
        self.change(d);
        Ok(())
    }
}
impl Draft {
    pub(super) fn snapshot(&self) -> DraftState {
        DraftState {
            spec: self.spec.clone(),
            closed: self.closed,
            cut: self.on_face.as_ref().map(|f| f.cut),
        }
    }
    pub(super) fn track(&mut self, down: bool) {
        if let Some(old) = self.pending.take() {
            if down
                || (old.spec == self.spec
                    && old.closed == self.closed
                    && old.cut == self.on_face.as_ref().map(|f| f.cut))
            {
                self.pending = Some(old);
                return;
            }
            if old.spec != self.spec
                || old.closed != self.closed
                || old.cut != self.on_face.as_ref().map(|f| f.cut)
            {
                self.past.push(old);
                self.future.clear();
                if self.past.len() > 60 {
                    self.past.remove(0);
                }
            }
        }
        self.pending = Some(self.snapshot());
    }
    pub(super) fn rewind(&mut self, redo: bool) {
        self.track(false);
        let previous = self.snapshot();
        let (src, dst) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some(s) = src.pop() {
            dst.push(previous);
            self.spec = s.spec;
            if self.spec.book.is_none() {
                self.studio = None;
            }
            self.closed = s.closed;
            if let (Some(face), Some(cut)) = (&mut self.on_face, s.cut) {
                face.cut = cut;
            }
            self.drag = None;
            self.pick = Default::default();
            self.pending = Some(self.snapshot());
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn failed_step_package_leaves_no_partial_export_and_retry_succeeds() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("export");
        let failed = publish_package(&path, |dir| {
            std::fs::write(dir.join("part-001.step"), "first")?;
            Err("second export failed".into())
        });
        assert!(failed.is_err() && !path.exists());
        assert_eq!(std::fs::read_dir(tmp.path())?.count(), 0);
        let doc = File::load(&home::sample_path("interference.sldrcad"))?;
        doc.package(&path)?;
        assert!(path.join("part-002.step").is_file() && path.join("components.csv").is_file());
        assert!(doc.package(&path).is_err());
        Ok(())
    }
    use super::*;
    fn session() -> Editor {
        Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()))
    }
    #[test]
    fn history_keyboard_preserves_multiple_presses_in_one_frame() {
        let ctx = Context::default();
        let mut e = session();
        e.navigate(WorkspaceMode::Model);
        for n in 1..=3 {
            let mut next = e.doc.clone();
            next.sketches.push(Profile {
                model_id: n,
                ..Default::default()
            });
            e.change(next);
        }
        let send = |e: &mut Editor, keys: &[(Key, bool)]| {
            let events = keys
                .iter()
                .flat_map(|&(key, shift)| {
                    [true, false].map(|pressed| Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers {
                            command: true,
                            ctrl: true,
                            shift,
                            ..Default::default()
                        },
                    })
                })
                .collect();
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| e.project_windows(ctx),
            );
        };
        let z = (Key::Z, false);
        let y = (Key::Y, false);
        send(&mut e, &[z, z, z]);
        assert!(e.doc.sketches.is_empty());
        send(&mut e, &[z, y, (Key::Z, true), y, z]);
        assert_eq!(e.doc.sketches.len(), 2);
        send(&mut e, &[y, z, z, y, z]);
        assert_eq!(e.doc.sketches.len(), 1);
    }
    #[test]
    fn history_tree_keeps_both_markers_and_delete_inside_narrow_panel() {
        for dpi in [1., 1.5, 2.] {
            for width in [180., 200., 232.] {
                let ctx = Context::default();
                ctx.set_pixels_per_point(dpi);
                let mut right = 0.;
                let mut delete = false;
                let mut wrapped = false;
                let label = "[позже] [подавлено] Разделить тело";
                for _ in 0..3 {
                    let output = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                vec2(width + 16., 220.),
                            )),
                            ..Default::default()
                        },
                        |ctx| {
                            CentralPanel::default().show(ctx, |ui| {
                                let end = ui.max_rect().right();
                                operation_row(ui, false, label.into(), "Edit", "Delete");
                                right = ui.min_rect().right() - end;
                            });
                        },
                    );
                    for q in &output.shapes {
                        if let Shape::Text(t) = &q.shape {
                            if t.galley.text() == label {
                                wrapped = t.galley.rows.len() > 1;
                            }
                            if t.galley.text() == "×" {
                                delete = q
                                    .clip_rect
                                    .contains_rect(Rect::from_min_size(t.pos, t.galley.size()));
                            }
                        }
                    }
                }
                assert!(
                    delete && wrapped && right <= 0.5,
                    "dpi={dpi}, width={width}, gap={right}, delete={delete}, wrapped={wrapped}"
                );
            }
        }
    }
    #[test]
    fn history_suppression_menu_title_fits_even_when_toolbar_wraps() {
        for dpi in [1., 1.5, 2.] {
            for width in [410., 470., 526.] {
                let mut e = session();
                e.open_project(&home::sample_path("view3d-folders.sldrcad"));
                let ctx = Context::default();
                ctx.set_pixels_per_point(dpi);
                let mut visible = false;
                for _ in 0..4 {
                    let output = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 510.))),
                            ..Default::default()
                        },
                        |ctx| {
                            CentralPanel::default().show(ctx, |ui| e.history_contents(ui));
                        },
                    );
                    visible = output.shapes.iter().any(|q| {
                        matches!(&q.shape, Shape::Text(t)
                        if t.galley.text()=="Подавить" && t.galley.rows.len()==1 &&
                        q.clip_rect.contains_rect(Rect::from_min_size(t.pos,t.galley.size())))
                    });
                }
                assert!(visible, "DPI {dpi} width {width}");
            }
        }
    }
    #[test]
    fn history_clicks_do_not_drag_the_window_but_title_drags_still_work() {
        for dpi in [1., 1.5, 2.] {
            for title in ["История и версии", "Папки истории сборки"]
            {
                let ctx = Context::default();
                ctx.set_pixels_per_point(dpi);
                let frame = |events: Vec<Event>| {
                    let mut r = Rect::NOTHING;
                    let mut hit = false;
                    let _ = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 740.))),
                            events,
                            ..Default::default()
                        },
                        |ctx| {
                            history_window(ctx, title)
                                .default_pos(pos2(80., 60.))
                                .default_size(vec2(430., 340.))
                                .show(ctx, |ui| {
                                    ui.add_space(70.);
                                    let response = ui.button("Проверить удаление");
                                    r = response.rect;
                                    hit |= response.clicked();
                                });
                        },
                    );
                    (ctx.memory(|m| m.area_rect(Id::new(title))).unwrap(), r, hit)
                };
                let button = |pos, pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                frame(vec![]);
                frame(vec![]);
                let (start, target, _) = frame(vec![Event::PointerMoved(pos2(30., 25.))]);
                let p = target.center();
                frame(vec![Event::PointerMoved(p), button(p, true)]);
                let (after, _, hit) = frame(vec![button(p, false)]);
                assert!(hit);
                assert_eq!(after.min, start.min, "{dpi} {title}");
                let title_pos = pos2(start.center().x, start.top() + 15.);
                frame(vec![
                    Event::PointerMoved(title_pos),
                    button(title_pos, true),
                ]);
                let dest = title_pos + vec2(90., 65.);
                frame(vec![Event::PointerMoved(dest)]);
                frame(vec![Event::PointerMoved(dest + vec2(60., 40.))]);
                let (end, _, _) = frame(vec![button(dest + vec2(60., 40.), false)]);
                assert!(
                    (end.min - start.min - vec2(150., 105.)).length() < 2.,
                    "{dpi} {title} {start:?} {end:?}"
                );
            }
        }
    }
    #[test]
    fn placement_text_field_shows_complete_component_name() -> Result<()> {
        let mut e = session();
        e.doc = File::load(&home::sample_path("view3d-patches.sldrcad"))?;
        e.doc.selected = Some(1);
        for dpi in [1., 1.5, 2.] {
            let ctx = Context::default();
            ctx.set_pixels_per_point(dpi);
            let draw = |e: &mut Editor| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(526., 610.))),
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default().show(ctx, |ui| e.components(ui));
                    },
                )
            };
            draw(&mut e);
            let out = draw(&mut e);
            let mut field = false;
            for shape in out.shapes {
                if let Shape::Text(text) = shape.shape
                    && text.galley.text() == "Секущая опора"
                {
                    assert!(
                        shape
                            .clip_rect
                            .contains_rect(Rect::from_min_size(text.pos, text.galley.size())),
                        "{:?} {:?}",
                        text.pos,
                        shape.clip_rect
                    );
                    if text.pos.x > 108. {
                        field = true;
                    }
                }
            }
            assert!(field, "Missing editable name at {dpi}");
        }
        Ok(())
    }
    #[test]
    fn history_keeps_active_row_and_controls_visible_after_undo_at_three_scales() -> Result<()> {
        for scale in [1., 1.5, 2.] {
            let mut e = session();
            e.open_project(&home::sample_path("view3d-multi-result.sldrcad"));
            e.roll_build(1)?;
            for _ in 0..42 {
                e.change(e.doc.clone());
            }
            let ctx = Context::default();
            ctx.set_pixels_per_point(scale);
            for count in [0, 19, 21] {
                for _ in 0..count {
                    e.travel(false);
                }
                let expected = format!("{:02}   {}", e.undo.len(), e.doc.summary());
                let mut seen = false;
                for _ in 0..25 {
                    let out = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(540., 480.))),
                            ..Default::default()
                        },
                        |ctx| {
                            CentralPanel::default().show(ctx, |ui| e.history_contents(ui));
                        },
                    );
                    seen=[&expected[..],"Этап сборки"].iter().all(|label| out.shapes.iter().any(|q|matches!(&q.shape, Shape::Text(t) if t.galley.text()==*label && q.clip_rect.contains_rect(Rect::from_min_size(t.pos,t.galley.size())))));
                }
                assert!(seen, "{expected} at {scale}");
            }
        }
        Ok(())
    }
    #[test]
    fn long_dependency_report_leaves_controls_and_session_selection_in_view() -> Result<()> {
        for scale in [1., 1.5, 2.] {
            let mut e = session();
            e.open_project(&home::sample_path("view3d-cascade-before.sldrcad"));
            e.roll_build(0)?;
            e.roll_build(5)?;
            e.doc.selected = Some(0);
            for _ in 0..15 {
                e.change(e.doc.clone());
            }
            let ctx = Context::default();
            ctx.set_pixels_per_point(scale);
            let expected = format!("{:02}   {}", e.undo.len(), e.doc.summary());
            for open in [false, true, false] {
                e.project.impact = open.then(|| "S5 · проверка связи\n".repeat(32));
                let mut visible = false;
                for _ in 0..24 {
                    let out = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1080., 670.))),
                            ..Default::default()
                        },
                        |ctx| {
                            history_window(ctx, "История и версии")
                                .default_width(510.)
                                .vscroll(true)
                                .show(ctx, |ui| e.history_contents(ui));
                        },
                    );
                    visible=[expected.as_str(),"Этап сборки",if open {"Скрыть отчёт"}else{"ВЕРСИИ В ФАЙЛЕ"}].iter().all(|label| out.shapes.iter().any(|q|matches!(&q.shape, Shape::Text(t) if t.galley.text()==*label && q.clip_rect.contains_rect(Rect::from_min_size(t.pos,t.galley.size())))));
                }
                assert!(visible, "{scale} report {open}");
            }
        }
        Ok(())
    }
    #[test]
    fn changing_report_height_after_eight_steps_reveals_current_revision() -> Result<()> {
        for scale in [1., 1.5, 2.] {
            let mut e = session();
            e.open_project(&home::sample_path("view3d-cascade-before.sldrcad"));
            for pos in [0, 5, 0, 1, 2, 3, 4, 5] {
                e.roll_build(pos)?;
            }
            e.doc.selected = Some(0);
            let ctx = Context::default();
            ctx.set_pixels_per_point(scale);
            assert_eq!(e.undo.len(), 8);
            let expected = format!("08   {}", e.doc.summary());
            for lines in [7, 18, 2, 20] {
                e.project.impact = Some("Зависимости · B6\n".repeat(lines));
                let mut visible = false;
                for _ in 0..32 {
                    let out = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 740.))),
                            ..Default::default()
                        },
                        |ctx| {
                            history_window(ctx, "История и версии")
                                .default_size(vec2(510., 320.))
                                .vscroll(true)
                                .show(ctx, |ui| e.history_contents(ui));
                        },
                    );
                    visible=out.shapes.iter().any(|q|matches!(&q.shape, Shape::Text(t)
                        if t.galley.text()==expected && q.clip_rect.contains_rect(Rect::from_min_size(t.pos,t.galley.size()))));
                }
                assert!(visible, "{expected}, DPI {scale}, report {lines}");
            }
        }
        Ok(())
    }
    #[test]
    fn history_probe_is_read_only_and_resets_on_document_change() -> Result<()> {
        let mut e = session();
        e.open_project(&home::sample_path("view3d-datum-marker.sldrcad"));
        let before = e.doc.bytes()?;
        let n = e.undo.len();
        e.project.impact = Some("Проверка удаления · Опора".into());
        for scale in [1., 1.5, 2.] {
            let ctx = Context::default();
            ctx.set_pixels_per_point(scale);
            for _ in 0..3 {
                let out = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(526., 610.))),
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default().show(ctx, |ui| e.history_contents(ui));
                    },
                );
                for label in ["Зависимости", "Скрыть отчёт", "Проверка удаления · Опора"]
                {
                    assert!(out.shapes.iter().any(|q|matches!(&q.shape, Shape::Text(t) if t.galley.text()==label && q.clip_rect.contains_rect(Rect::from_min_size(t.pos,t.galley.size())))),"{label} at {scale}");
                }
            }
        }
        assert_eq!(before, e.doc.bytes()?);
        assert_eq!(n, e.undo.len());
        e.roll_build(4)?;
        assert!(e.project.impact.is_none());
        Ok(())
    }
    #[test]
    fn history_shows_actual_primitive_and_full_stage_count() -> Result<()> {
        let mut e = session();
        e.open_project(&home::sample_path("view3d-multi-result.sldrcad"));
        e.roll_build(0)?;
        assert_eq!(e.doc.summary(), "Этап 0/3 · тел 0 · эскизов 0 · 0.0 мм³");
        e.roll_build(3)?;
        assert!(e.show_build_controls());
        assert_eq!(e.doc.summary(), "Этап 3/3 · тел 3 · эскизов 1 · 8000.0 мм³");
        e.doc.selected = Some(0);
        let ctx = Context::default();
        for scale in [1., 1.5, 2.] {
            ctx.set_pixels_per_point(scale);
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(526., 610.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        e.feature_history(ui);
                        e.timeline_controls(ui, false);
                    });
                },
            );
            for label in ["Основа · Параллелепипед", "3 / 3", "К операциям тела"]
            {
                assert!(out.shapes.iter().any(|q|matches!(&q.shape,Shape::Text(t) if t.galley.text()==label && q.clip_rect.contains_rect(Rect::from_min_size(t.pos,t.galley.size())))),"{label} at {scale}");
            }
        }
        Ok(())
    }
    #[test]
    fn assembly_workflow() {
        let mut e = session();
        e.open_project(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/assembly.sldrcad"
        ));
        assert_eq!(e.doc.parts.len(), 7, "{}", e.message);
        let meta = e.doc.parts[0].spec.component.clone();
        assert!(e.place(0, meta.clone(), [0., 0., 5.], false).is_err());
        e.place(0, meta, [0., 0., 22.], true).unwrap();
        assert_eq!(e.doc.parts.len(), 8);
        assert!((e.doc.parts[7].bounds(2)[0] - 22.).abs() < 1e-5);
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 7);
        e.travel(true);
        assert_eq!(e.doc.parts.len(), 8);
        e.toggle_visibility(7);
        assert_ne!(e.doc.selected, Some(7));
        let mut d = Draft::new(e.doc.sketches[0].clone(), None);
        d.saved = Some(0);
        e.draft = Some(d);
        e.commit();
        assert!(e.doc.sketches.is_empty(), "{}", e.message);
        assert_eq!(e.doc.parts.len(), 9);
    }
    #[test]
    fn version_backup_and_restore() {
        let mut e = session();
        e.edit(None, Tool::Rect);
        let d = e.draft.as_mut().unwrap();
        d.add([0., 0.]);
        d.add([10., 20.]);
        e.store_sketch();
        e.project.version = "Начало".into();
        e.checkpoint();
        let dir = std::env::temp_dir().join(format!(
            "solidarcad-v4-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        e.path = dir.join("Узел.sldrcad").display().to_string();
        e.file(1).unwrap();
        e.doc.sketches.clear();
        e.file(3).unwrap();
        e.file(0).unwrap();
        assert!(e.doc.sketches.is_empty());
        e.restore_version(0).unwrap();
        assert_eq!(e.doc.sketches.len(), 1);
        let files = std::fs::read_dir(&dir)
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect::<Vec<_>>();
        assert_eq!(files.len(), 2);
        for path in files {
            if path.to_string_lossy().contains(".bak.") {
                assert_eq!(
                    File::load(path.to_str().unwrap()).unwrap().sketches.len(),
                    1
                );
            }
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn panels_without_display() {
        let mut e = session();
        e.edit(None, Tool::Circle);
        let d = e.draft.as_mut().unwrap();
        d.add([0., 0.]);
        d.add([10., 0.]);
        let ctx = Context::default();
        crate::editor::theme(&ctx);
        for k in 0..4 {
            if k == 2 {
                e.commit();
                e.project.table = true;
                e.assembly.open = true;
                e.navigate(WorkspaceMode::Drawing);
                e.project.history = true;
            }
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1220., 800.))),
                    ..Default::default()
                },
                |ctx| e.workbench(ctx),
            );
            assert!(!output.shapes.is_empty());
        }
    }
}

#[cfg(test)]
#[test]
fn interrupted_save_keeps_last_readable_project() {
    let dir = std::env::temp_dir().join(format!(
        "solidarcad-interrupt-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("project.sldrcad");
    let previous = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketch-parameters.sldrcad"
    ));
    let next = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketch-history.sldrcad"
    ));
    write_file(&path, previous, false).unwrap();
    assert!(
        replace_file(&path, next, |tmp, dest| {
            assert_eq!(std::fs::read(tmp)?, next);
            assert_eq!(std::fs::read(dest)?, previous);
            Err(std::io::ErrorKind::Interrupted.into())
        })
        .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), previous);
    let doc = File::load(path.to_str().unwrap()).unwrap();
    assert!((doc.parts[0].volume - 25600.).abs() < 1e-4);
    let files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|p| p.unwrap().path())
        .collect();
    assert_eq!(files.len(), 3);
    let backup = files
        .iter()
        .find(|p| p.to_string_lossy().contains(".bak."))
        .unwrap();
    assert_eq!(std::fs::read(backup).unwrap(), previous);
    for p in files {
        std::fs::remove_file(p).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}
