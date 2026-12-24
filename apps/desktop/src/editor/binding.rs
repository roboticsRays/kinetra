//! A failed solver trial never replaces the live document. Retain its inputs
//! and the exact operation key only while the user is repairing a reference.
use super::*;
use std::fmt;
use viewport::Hit;
type Error = Box<dyn std::error::Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Slot {
    Face,
    FaceAt(usize),
    Edge(usize),
    Limit(usize, u64),
    Guide(usize, u64, bool),
    Mate(usize, u64, usize),
    Projection(usize, u64),
}
impl Slot {
    pub(super) fn name(self) -> String {
        match self {
            Self::Mate(k, _, side) => format!(
                "Соединение {} · {}",
                k + 1,
                if side == 0 {
                    "Подвижная грань"
                } else {
                    "Опора"
                }
            ),
            Self::Projection(index, _) => format!("Ребро проекции {}", index + 1),
            Self::Face => "Опорная грань".into(),
            Self::FaceAt(index) => format!("Грань {}", index + 1),
            Self::Edge(i) => format!("Ребро {}", i + 1),
            Self::Limit(i, _) => format!("Грань ограничения {}", i + 1),
            Self::Guide(i, _, face) => format!(
                "{} направляющей {}",
                if face { "Грань" } else { "Ребро" },
                i + 1
            ),
        }
    }
    fn edge(self) -> bool {
        matches!(
            self,
            Self::Edge(_) | Self::Guide(_, _, false) | Self::Projection(..)
        )
    }
}
#[derive(Clone)]
pub(super) struct Failure {
    pub(super) key: [u64; 2],
    pub(super) slot: Slot,
    pub(super) text: String,
    resolved: Option<Rc<Profile>>,
    trial: Option<Rc<Document>>,
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}
impl fmt::Debug for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("MissingReference")
            .field(&self.key)
            .field(&self.slot)
            .field(&self.text)
            .finish()
    }
}
impl std::error::Error for Failure {}
pub(super) fn mark(slot: Slot, e: Error) -> Error {
    Box::new(Failure {
        key: [0, 0],
        slot,
        text: e.to_string(),
        resolved: None,
        trial: None,
    })
}
pub(super) fn stage(mut e: Error, p: &Profile, id: u64, name: &str) -> Error {
    let text = format!("Шаг #{id} · {name} · {e}");
    if let Some(issue) = e.downcast_mut::<Failure>() {
        issue.text = text;
        issue.key = [p.model_id, id];
        issue.resolved = Some(Rc::new(p.clone()));
        e
    } else {
        text.into()
    }
}
pub(super) fn context(mut e: Error, i: usize, id: u64) -> Error {
    let text = format!("Тело {} · #{id} · {e}", i + 1);
    if let Some(issue) = e.downcast_mut::<Failure>() {
        issue.text = text;
        if issue.key[0] == 0 {
            issue.key[0] = id;
        }
        e
    } else {
        text.into()
    }
}
pub(super) fn locate(mut e: Error, key: [u64; 2]) -> Error {
    if let Some(issue) = e.downcast_mut::<Failure>() {
        issue.key = key;
    }
    e
}
pub(super) fn mate(mut e: Error, owner: u64, index: usize) -> Error {
    if let Some(issue) = e.downcast_mut::<Failure>()
        && let Slot::Mate(_, _, _) = issue.slot
    {
        issue.key = [owner, 0];
        if let Slot::Mate(ref mut slot, _, _) = issue.slot {
            *slot = index;
        }
    }
    e
}
pub(super) fn pattern(mut e: Error, owner: u64) -> Error {
    if let Some(issue) = e.downcast_mut::<Failure>() {
        issue.key = [owner, 0];
    }
    e
}
pub(super) fn capture(mut e: Error, d: &Document) -> Error {
    if let Some(issue) = e.downcast_mut::<Failure>()
        && issue.trial.is_none()
    {
        issue.trial = Some(Rc::new(d.clone()));
    }
    e
}
pub(super) fn failure(e: &(dyn std::error::Error + 'static)) -> Option<Failure> {
    e.downcast_ref::<Failure>()
        .filter(|issue| issue.trial.is_some() && issue.key[0] != 0)
        .cloned()
}
impl Profile {
    pub(super) fn binding_slots(&self, id: u64) -> Vec<Slot> {
        let mut slots = self.limit_slots(id);
        if let Some(f) = self.features.iter().find(|f| f.id == id)
            && f.pull.is_none()
        {
            slots.push(Slot::Face);
        }
        if let Some(d) = self.details.iter().find(|d| d.id == id) {
            match &d.kind {
                Kind::Finish { edges, .. } => slots.extend((0..edges.len()).map(Slot::Edge)),
                Kind::Model(op) if op.anchor.is_some() => slots.push(Slot::Face),
                Kind::Model(op) => slots.extend((0..op.editable_face_count()).map(Slot::FaceAt)),
                _ => (),
            }
        }
        slots
    }
    fn apply_reference(&mut self, step: u64, slot: Slot, part: &Part, pick: Pick) -> Result<()> {
        let Pick { hit, edge } = pick;
        if let Slot::Limit(i, _) = slot {
            return self.repair_limit(step, i, part, hit);
        }
        if self.model_id != part.spec.model_id {
            return Err("Выбрано другое тело".into());
        }
        if let Some(f) = self
            .features
            .iter_mut()
            .find(|f| f.id == step && f.pull.is_none())
        {
            if slot != Slot::Face {
                return Err("Выберите грань".into());
            }
            return Support::pick(part.local(), hit.id)?.reattach(part.local(), f, false);
        }
        let d = self
            .details
            .iter_mut()
            .find(|d| d.id == step)
            .ok_or("Операция удалена")?;
        match (&mut d.kind, slot) {
            (Kind::Finish { edges, .. }, Slot::Edge(index)) => {
                let mut key = detail::EdgeKey::from(part.local(), edge.ok_or("Выберите ребро")?)?;
                detail::EdgeKey::remember_stock(std::slice::from_mut(&mut key), part.local());
                *edges.get_mut(index).ok_or("Ребро больше не используется")? = key;
            }
            (Kind::Model(op), Slot::FaceAt(index)) if index < op.editable_face_count() => {
                let local = assembly::Pose::default()
                    .relative(part.spec.component.pose)
                    .point(hit.point);
                if op.editable_face_count() == 1 {
                    let plane = Support::pick(part.local(), hit.id).ok();
                    op.attach_hit(part, Some(hit), plane.as_ref());
                } else {
                    op.args["faces"][index] = serde_json::to_value(local)?;
                }
            }
            (Kind::Model(op), Slot::Face) if op.anchor.is_some() => {
                let plane = Support::pick(part.local(), hit.id).ok();
                op.attach_hit(part, Some(hit), plane.as_ref());
                if op.anchor.is_none() {
                    return Err("Поверхность не подходит для этой операции".into());
                }
            }
            _ => return Err("Тип опоры изменился".into()),
        }
        Ok(())
    }
}
#[derive(Clone, Copy)]
struct Pick {
    hit: Hit,
    edge: Option<usize>,
}
pub(super) struct Picker {
    issue: Failure,
    scene: Document,
    camera: Camera,
    texture: Option<(Camera, [usize; 2], TextureHandle)>,
    selected: Option<Pick>,
    error: String,
    title: String,
}
impl Picker {
    fn new(issue: Failure, mut camera: Camera) -> Result<Self> {
        let [id, step] = issue.key;
        let d = issue.trial.as_ref().ok_or("Нет данных расчёта")?;
        let source = match issue.slot {
            Slot::Limit(_, source)
            | Slot::Guide(_, source, _)
            | Slot::Mate(_, source, _)
            | Slot::Projection(_, source) => source,
            _ => id,
        };
        let row = d.row_id(source).ok_or("Тело опоры удалено")?;
        let target = &d.parts[row];
        let before = if source == id && step != 0 {
            let mut s = issue.resolved.as_deref().unwrap_or(&target.spec).clone();
            s.resume_at = Some(step);
            Rc::new(s.make()?)
        } else {
            target.clone()
        };
        let title = if matches!(issue.slot, Slot::Mate(..) | Slot::Projection(..)) {
            format!("#{} · {}", id, issue.slot.name())
        } else if matches!(issue.slot, Slot::Guide(..)) {
            format!("Массив #{id}")
        } else if let Some(i) = d.row_id(id) {
            let p = &d.parts[i].spec;
            let name = p
                .features
                .iter()
                .find(|v| v.id == step)
                .map(|v| v.name().to_owned())
                .or_else(|| p.details.iter().find(|v| v.id == step).map(Detail::title))
                .unwrap_or_else(|| "Основа".into());
            format!("{} · {}", d.name(i), p.display_step(step, name))
        } else {
            return Err("Шаг удалён".into());
        };
        let scene = Document {
            parts: vec![before],
            selected: Some(0),
            ..Default::default()
        };
        camera.fit();
        camera.section = None;
        camera.style = Camera::default().style;
        Ok(Self {
            issue,
            scene,
            camera,
            texture: None,
            selected: None,
            error: String::new(),
            title,
        })
    }
    fn rebuild(&self) -> Result<Document> {
        let [id, step] = self.issue.key;
        let mut d = self.issue.trial.as_deref().ok_or("Нет расчёта")?.clone();
        let pick = self.selected.ok_or("Сначала выберите опору")?;
        let part = &self.scene.parts[0];
        if let Slot::Projection(index, _) = self.issue.slot {
            d.repair_projection(id, step, index, part, pick.edge.ok_or("Выберите ребро")?)?;
            d.rebuild_profiles(true, |_| Ok(()))?;
        } else if let Slot::Mate(index, _, side) = self.issue.slot {
            d.repair_mate(id, index, side, part, pick.hit.id)?;
            d.rebuild_profiles(true, |_| Ok(()))?;
        } else if let Slot::Guide(index, _, _) = self.issue.slot {
            d.repair_guide(id, index, part, pick.hit, pick.edge)?;
            d.rebuild_profiles(true, |_| Ok(()))?;
        } else {
            let row = d.row_id(id).ok_or("Операция удалена")?;
            let mut s = d.parts[row].spec.clone();
            s.apply_reference(step, self.issue.slot, part, pick)?;
            // Force all providers, including earlier edited bodies whose stale
            // meshes were carried in the transaction until their graph pass.
            d.rebuild_profiles(true, |p| {
                if p.model_id == id {
                    *p = s.clone();
                }
                Ok(())
            })?;
        }
        Ok(d)
    }
    fn pick(&self, proj: view::Projection, r: Rect, pos: Pos2) -> Option<Pick> {
        let hit = *self
            .scene
            .projected_hits(&proj, self.camera.style, (pos - r.min).into(), |_| true)
            .ok()?
            .first()?;
        let edge = if self.issue.slot.edge() {
            Some(modify::edge_at(
                &self.scene.parts[0].mesh,
                hit.id,
                pos,
                r,
                proj,
            )?)
        } else {
            None
        };
        Some(Pick { hit, edge })
    }
    fn viewport(&mut self, ui: &mut Ui) -> Result<()> {
        let (r, res) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if r.width() < 2. || r.height() < 2. {
            return Ok(());
        }
        let delta = res.drag_delta();
        if res.dragged_by(PointerButton::Primary) {
            self.camera.yaw += delta.x * 0.008;
            self.camera.tilt = (self.camera.tilt + delta.y * 0.008).clamp(-1.57, 1.57);
        } else if res.dragged() {
            let scale = r.width().min(r.height());
            self.camera.pan[0] += delta.x / scale;
            self.camera.pan[1] += delta.y / scale;
        }
        if res.hovered() {
            let scroll = ui.input(|s| s.smooth_scroll_delta.y);
            self.camera.zoom = (self.camera.zoom * (scroll * 0.003).exp()).clamp(0.08, 80.);
        }
        let size = [r.width().round() as usize, r.height().round() as usize];
        let bounds = self.scene.body_bounds(None).ok_or("Нет геометрии")?;
        let proj = view::Projection::new(self.camera, [r.width(), r.height()], bounds.0, bounds.1);
        let mesh = &self.scene.parts[0].mesh;
        if self
            .texture
            .as_ref()
            .is_none_or(|(cam, sz, _)| *cam != self.camera || *sz != size)
        {
            let img = view::scene_framed(
                &[(mesh, false)],
                self.camera,
                size,
                None,
                None,
                Some(bounds),
            )
            .0;
            self.texture = Some((
                self.camera,
                size,
                ui.ctx()
                    .load_texture("repair-stage", img, TextureOptions::LINEAR),
            ));
        }
        ui.painter().image(
            self.texture.as_ref().unwrap().2.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        let candidate = res.hover_pos().and_then(|pos| self.pick(proj, r, pos));
        if res.clicked() {
            self.selected = candidate;
            self.error.clear();
        }
        if let Some(p) = candidate.or(self.selected) {
            if let Some(i) = p.edge {
                let points = mesh.edges[i]
                    .iter()
                    .map(|q| {
                        let [x, y, _] = proj.point([q.x as f32, q.y as f32, q.z as f32]);
                        r.min + vec2(x, y)
                    })
                    .collect();
                ui.painter()
                    .with_clip_rect(r)
                    .add(Shape::line(points, Stroke::new(4., BLUE)));
            } else {
                self.scene.preview_projected_hit(&res, p.hit, proj);
            }
            if candidate.is_some() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand)
            }
        }
        Ok(())
    }
}
impl Editor {
    pub(super) fn binding_title(&self, issue: &Failure) -> String {
        let [id, step] = issue.key;
        if matches!(issue.slot, Slot::Mate(..) | Slot::Projection(..)) {
            return issue.slot.name();
        }
        if matches!(issue.slot, Slot::Guide(..)) {
            return format!("Массив #{id}");
        }
        if let Some(row) = self.doc.row_id(id) {
            let p = &self.doc.parts[row].spec;
            let name = p
                .features
                .iter()
                .find(|f| f.id == step)
                .map(|f| f.name().to_owned())
                .or_else(|| p.details.iter().find(|d| d.id == step).map(Detail::title))
                .unwrap_or_else(|| "Основа".into());
            return format!("{} · {}", self.doc.name(row), p.display_step(step, name));
        }
        issue.slot.name()
    }
    pub(super) fn missing_binding(&self) -> Option<&Failure> {
        self.model_tool
            .as_ref()
            .and_then(|p| p.missing.as_ref())
            .or_else(|| self.pull.as_ref().and_then(|p| p.missing.as_ref()))
            .or(self.controls.missing.as_ref())
    }
    pub(super) fn offer_binding(&mut self, e: &(dyn std::error::Error + 'static)) {
        if let Some(issue) = failure(e) {
            self.show_binding(issue);
        }
    }
    pub(super) fn show_binding(&mut self, issue: Failure) {
        if !self.begin_edit() {
            return;
        }
        match Picker::new(issue, self.camera) {
            Ok(p) => self.binding = Some(Box::new(p)),
            Err(e) => self.message = e.to_string(),
        }
    }
    pub(super) fn replace_binding(&mut self, key: [u64; 2], slot: Slot) {
        // The menu can target a parked step. Keep the end-of-history
        // geometry private until the replacement and its suffix both solve.
        let (at, end) = self.doc.build_range();
        let trial = if at == Some(end) {
            self.doc.clone()
        } else {
            match self.doc.build_at(end) {
                Ok(doc) => doc,
                Err(e) => {
                    self.message = e.to_string();
                    return;
                }
            }
        };
        self.show_binding(Failure {
            key,
            slot,
            text: String::new(),
            resolved: None,
            trial: Some(Rc::new(trial)),
        });
    }
    fn finish_binding(&mut self, p: &Picker) -> Result<()> {
        if self.doc.revision != p.issue.trial.as_ref().ok_or("Нет расчёта")?.revision {
            return Err("Документ изменился. Повторите правку".into());
        }
        let d = p.rebuild()?;
        if self.parameter_panel.is_some() && self.apply_shared_edits(&d)? {
            return Ok(());
        }
        if !self.apply_rebuilt_model(d) {
            return Err(self.message.clone().into());
        }
        self.draft = None;
        self.stop_direct();
        self.cancel_body_command();
        self.shell.mode = WorkspaceMode::Model;
        self.sk_ui.close();
        self.message = "Опора заменена · модель перестроена".into();
        Ok(())
    }
    pub(super) fn binding_view(&mut self, ctx: &Context) {
        let Some(mut p) = self.binding.take() else {
            return;
        };
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut apply = false;
        SidePanel::left("missing-reference")
            .resizable(true)
            .default_width(315.)
            .width_range(235. ..=480.)
            .show(ctx, |ui| {
                ui.add_space(12.);
                ui.heading("Дерево построений");
                ui.add_space(12.);
                let lost = !p.issue.text.is_empty();
                if lost {
                    ui.colored_label(
                        Color32::from_rgb(220, 83, 34),
                        RichText::new("!   Потеряна привязка").strong(),
                    );
                }
                let accent = if lost {
                    Color32::from_rgb(211, 77, 25)
                } else {
                    BLUE
                };
                let fill = accent.gamma_multiply(0.13);
                Frame::NONE
                    .fill(fill)
                    .corner_radius(4.)
                    .inner_margin(7.)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(&p.title).strong().color(accent));
                    });
                ui.separator();
                ui.heading("Замена опоры");
                ui.label(p.issue.slot.name());
                ui.add_space(8.);
                ui.label(if p.issue.slot.edge() {
                    "Выберите новое ребро мышью."
                } else {
                    "Выберите новую грань мышью."
                });
                ui.label("ЛКМ — вращение, колесо — масштаб, ПКМ — сдвиг.");
                if ui.button("Вписать в окно").clicked() {
                    p.camera.fit();
                }
                if let Some(s) = p.selected {
                    ui.label(match s.edge {
                        Some(i) => format!("Выбрано ребро {}", i + 1),
                        None => format!("Выбрана грань {}", s.hit.id + 1),
                    });
                }
                ui.add_space(8.);
                apply = ui
                    .add_enabled(p.selected.is_some(), Button::new("Применить и перестроить"))
                    .clicked();
                cancel |= ui.button("Отмена   Esc").clicked();
                ui.separator();
                ScrollArea::vertical().show(ui, |ui| {
                    if !p.error.is_empty() {
                        ui.colored_label(Color32::from_rgb(220, 83, 34), &p.error);
                    }
                    if lost {
                        ui.label(&p.issue.text);
                    }
                    ui.label("До подтверждения исходная модель сохранена.");
                });
            });
        CentralPanel::default().show(ctx, |ui| {
            if let Err(e) = p.viewport(ui) {
                p.error = e.to_string();
            }
        });
        if cancel {
            return;
        }
        if apply || p.selected.is_some() && ctx.input(|i| i.key_pressed(Key::Enter)) {
            match self.finish_binding(&p) {
                Ok(()) => return,
                Err(e) => {
                    if let Some(next) = failure(&*e)
                        && (next.key != p.issue.key || next.slot != p.issue.slot)
                        && let Ok(next) = Picker::new(next, p.camera)
                    {
                        self.binding = Some(Box::new(next));
                        return;
                    }
                    p.error = e.to_string();
                }
            }
        }
        self.binding = Some(p);
    }
}

#[cfg(test)]
mod tests;
