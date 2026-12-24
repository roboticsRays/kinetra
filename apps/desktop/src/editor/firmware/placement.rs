//! In-assembly placement. Pick the rendered solid under the cursor, then
//! intersect the camera ray with the chosen plane through the device origin.
use super::*;
use modules::Mount;
use simulation::Bounds;

type Device = (u64, u64);
fn id(m: &Mount) -> Device {
    (m.circuit, m.device)
}

struct FrameCache {
    camera: Camera,
    size: [usize; 2],
    revision: u64,
    selection: Option<usize>,
    texture: TextureHandle,
    // Keep the original CAD face id for selecting a wheel bore.
    bodies: Vec<(u32, u32)>,
    pixels: Vec<u16>,
}
impl FrameCache {
    fn pixel(&self, r: Rect, p: Pos2) -> Option<usize> {
        if !r.contains(p) {
            return None;
        }
        let [w, h] = self.size;
        let x = (((p.x - r.left()) / r.width() * w as f32) as usize).min(w - 1);
        let y = (((p.y - r.top()) / r.height() * h as f32) as usize).min(h - 1);
        Some(x + y * w)
    }
    fn pick(&self, r: Rect, p: Pos2) -> Option<usize> {
        let index = self.pixels[self.pixel(r, p)?];
        (index != u16::MAX).then_some(index as usize)
    }
}
struct Drag {
    start: [f64; 3],
    point: [f64; 3],
    preview: Mount,
    revision: u64,
}
#[derive(Default)]
pub(super) struct Placement {
    open: bool,
    selected: Option<Device>,
    plane: usize,
    snap: bool,
    frame: Option<Bounds>,
    cache: Option<FrameCache>,
    drag: Option<Drag>,
    scroll: bool,
    hint: String,
    form: Option<drive::Form>,
    trial: Option<drive::Drive>,
}
impl Placement {
    fn cancel_mate(&mut self) {
        self.trial = None;
        self.form = None;
        self.hint.clear();
        self.cache = None;
    }

    fn shaft_controls(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        m: &Mount,
        scene: Option<&Scene>,
    ) -> Option<Document> {
        let rack = &doc.views.modules;
        let attached = |i: usize| {
            rack.drives
                .iter()
                .any(|d| d.part == doc.parts[i].spec.model_id && d.matches(m))
        };
        if self.form.is_none() {
            for i in (0..doc.parts.len()).filter(|&i| attached(i)) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("На валу · {}", doc.name(i)));
                    if ui.small_button("Изменить").clicked() {
                        self.form = Some(drive::Form::for_part(doc, i, m));
                    }
                });
            }
            if ui
                .button(RichText::new("Сопрячь с валом").strong().color(ui.colors().accent))
                .clicked()
            {
                let free = |i: usize| {
                    let c = &doc.parts[i].spec.component;
                    !doc.grounded(i)
                        && !c.mates.iter().any(|m| !m.disabled)
                        && !doc.hidden.contains(&i)
                        && !doc.join_hidden.contains(&doc.parts[i].spec.model_id)
                        && !rack
                            .drives
                            .iter()
                            .any(|d| d.part == doc.parts[i].spec.model_id)
                };
                let choice = doc
                    .selected
                    .filter(|i| free(*i))
                    .or_else(|| (0..doc.parts.len()).find(|i| free(*i)))
                    .or_else(|| (0..doc.parts.len()).find(|&i| attached(i)))
                    .or(doc.selected)
                    .or_else(|| (!doc.parts.is_empty()).then_some(0));
                if let Some(i) = choice {
                    self.hint.clear();
                    self.form = Some(drive::Form::for_part(doc, i, m));
                } else {
                    self.hint = "Добавьте тело или вставьте деталь в сборку.".into();
                }
            }
            if !self.hint.is_empty() {
                ui.colored_label(ui.colors().warning, &self.hint);
            }
        }
        let mut form = self.form?;
        ui.separator();
        ui.strong("Сопряжение с валом");
        ui.small("Щёлкните по детали или цилиндрической стенке отверстия в 3D.");
        let current = doc.parts.iter().position(|p| p.spec.model_id == form.part);
        ComboBox::from_id_salt("shaft-body")
            .width(ui.available_width() - 8.)
            .selected_text(current.map_or_else(|| "Выберите деталь".into(), |i| doc.name(i)))
            .show_ui(ui, |ui| {
                for (i, p) in doc.parts.iter().enumerate() {
                    if !doc.join_hidden.contains(&p.spec.model_id)
                        && ui
                            .selectable_label(
                                Some(i) == current,
                                format!("{} · {}", i + 1, doc.name(i)),
                            )
                            .clicked()
                    {
                        form = drive::Form::for_part(doc, i, m);
                    }
                }
            });
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut form.keep, false, "Соосно");
            ui.selectable_value(&mut form.keep, true, "Как есть")
                .on_hover_text("Сохранить текущую позу относительно корпуса мотора");
        });
        if !form.keep {
            let fit = &mut form.fit;
            if let Some(face) = fit.face {
                ui.label(format!("Ось цилиндра · грань {}", face + 1));
                if ui.small_button("По центру детали").clicked() {
                    fit.face = None;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label("Ось детали");
                    for (i, label) in ["X", "Y", "Z"].into_iter().enumerate() {
                        ui.selectable_value(&mut fit.axis, i, label);
                    }
                });
            }
            ui.checkbox(&mut fit.negative, "Другой конец вала");
            ui.checkbox(&mut fit.flip, "Перевернуть деталь");
            ui.horizontal(|ui|{
                ui.label("Сдвиг");
                ui.add(DragValue::new(&mut fit.offset).speed(0.1).range(-1e5..=1e5).suffix(" мм"))
                    .on_hover_text("От торца вала до ближней стороны детали. Отрицательный сдвиг задаёт глубину посадки.");
            });
            ui.horizontal(|ui| {
                ui.label("Угол");
                ui.add(
                    DragValue::new(&mut fit.phase)
                        .speed(1.)
                        .range(-3600.0..=3600.)
                        .suffix("°"),
                );
            });
        }
        let result = form.build(doc, m, scene);
        self.form = Some(form);
        if let Err(e) = &result {
            ui.colored_label(ui.colors().warning, e.to_string());
        }
        let trial = result.ok();
        if self.trial != trial {
            self.trial = trial;
            self.cache = None;
        }
        ui.add_space(5.);
        let bound = doc
            .parts
            .iter()
            .position(|p| p.spec.model_id == form.part)
            .is_some_and(attached);
        let (apply, detach, cancel) = ui
            .horizontal_wrapped(|ui| {
                let apply = ui
                    .add_enabled(
                        self.trial.is_some(),
                        primary(if bound {
                            "Применить"
                        } else {
                            "Закрепить"
                        }),
                    )
                    .clicked();
                let detach = bound && ui.button("Снять с вала").clicked();
                (apply, detach, ui.button("Отмена").clicked())
            })
            .inner;
        if apply || detach {
            let mut next = doc.clone();
            if detach {
                next.views.modules.drives.retain(|d| d.part != form.part);
            } else if let Some(d) = self.trial.take() {
                next.views.modules.set_drive(d);
            }
            self.cancel_mate();
            return Some(next);
        }
        if cancel {
            self.cancel_mate();
        }
        None
    }
}

fn on_plane(
    proj: &view::Projection,
    r: Rect,
    p: Pos2,
    axis: usize,
    height: f64,
) -> Option<[f64; 3]> {
    let (a, d) = proj.ray([p.x - r.min.x, p.y - r.min.y]);
    if d[axis].abs() < 0.015 {
        return None;
    }
    let distance = (height - a[axis]) / d[axis];
    Some(std::array::from_fn(|i| a[i] + distance * d[i]))
}

impl Editor {
    #[cfg(test)]
    pub(in crate::editor) fn electronics_test_point(&self, index: usize) -> Pos2 {
        let frame = self.code.placement.cache.as_ref().unwrap();
        let (r, _) = self.nav.scene_frame.unwrap();
        let [w, h] = frame.size;
        let ids: Vec<_> = frame
            .pixels
            .iter()
            .enumerate()
            .filter(|(_, i)| **i as usize == index)
            .collect();
        let k = ids[ids.len() / 2].0;
        r.min
            + vec2(
                r.width() * ((k % w) as f32 + 0.5) / w as f32,
                r.height() * ((k / w) as f32 + 0.5) / h as f32,
            )
    }
    pub(in crate::editor) fn close_placement(&mut self) {
        self.code.placement = Default::default();
    }
    pub(super) fn begin_electronics_placement(&mut self) {
        self.navigate(WorkspaceMode::Model);
        self.sk_ui.classic = false;
        self.reset_solid_ui();
        self.shell.hide_left = false;
        self.shell.hide_right = true;
        self.solo = false;
        self.camera = Camera::default();
        self.texture = None;
        let circuit = self.code.files[self.code.active]
            .lab
            .as_ref()
            .and_then(|l| l.scene.assembly.as_ref())
            .map(|l| l.id);
        let mounts = &self.doc.views.modules.mounts;
        if mounts.iter().any(|m| Some(m.circuit) == circuit && m.kind=="hc-sr04") {
            self.camera.look([0.3,1.,0.22]);
        }else if mounts.iter().any(|m| Some(m.circuit) == circuit && m.kind == "line") {
            self.camera.look([-0.45, 1., 0.35]);
        }
        let selected = mounts
            .iter()
            .find(|m| Some(m.circuit) == circuit)
            .or_else(|| mounts.first())
            .map(id);
        self.code.placement = Placement {
            open: true,
            selected,
            scroll: true,
            ..Default::default()
        };
    }

    pub(in crate::editor) fn electronics_panel(&mut self, ui: &mut Ui) -> bool {
        let count = self.doc.views.modules.mounts.len();
        if !self.code.placement.open {
            let has_scene = self.code.files[self.code.active]
                .lab
                .as_ref()
                .is_some_and(|l| l.scene.has_board || !l.scene.parts.is_empty());
            if count != 0 || has_scene && (self.folder.is_none() || self.is_assembly()) {
                Frame::new().inner_margin(9).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(
                                RichText::new(if count == 0 {
                                    "Из схемы Arduino".into()
                                } else {
                                    format!("Электроника · {count}")
                                })
                                .color(ui.colors().accent)
                                .strong(),
                            )
                            .clicked()
                        {
                            if count == 0 {
                                if let Err(e) = self.place_circuit() {
                                    self.message = e.to_string();
                                }
                            } else {
                                self.begin_electronics_placement();
                            }
                        }
                        self.module_controls(ui);
                    });
                });
            }
            return false;
        }
        Frame::new().inner_margin(12).show(ui, |ui| {
            ui.horizontal(|ui| {
                title(ui, "Электроника");
                if ui.button("Готово").clicked() {
                    self.close_placement();
                }
            });
            if !self.code.placement.open {
                return;
            }
            ui.add_space(6.);
            ScrollArea::vertical().id_salt("assembly-sources").show(ui, |ui| {
                self.code.circuit_picker(ui);
                if ui
                    .button("Обновить из схемы")
                    .on_hover_text("Добавить новые и убрать удалённые устройства выбранной схемы. Сохранить размещение остальных.")
                    .clicked()
                {
                    if let Err(e) = self.place_circuit() {
                        self.code.placement.hint = e.to_string();
                    }
                    return;
                }
                ui.separator();
                let mounts = &self.doc.views.modules.mounts;
                let state = &mut self.code.placement;
                if !mounts.iter().any(|m| Some(id(m)) == state.selected) {
                    state.cancel_mate();
                    state.selected = mounts.first().map(id);
                    state.drag = None;
                }
                if state.form.is_none() {
                    ui.strong(format!("В сборке · {count}"));
                    ScrollArea::vertical()
                        .id_salt("mounts")
                        .max_height((ui.available_height() * 0.32).clamp(86., 226.))
                        .show(ui, |ui| {
                            for m in mounts {
                                let selected = state.selected == Some(id(m));
                                let text = if m.hidden {
                                    format!("{} · скрыт", m.name)
                                } else {
                                    m.name.clone()
                                };
                                let res = ui.selectable_label(selected, text);
                                if selected && state.scroll {
                                    res.scroll_to_me(None);
                                    state.scroll = false;
                                }
                                if res.on_hover_text(&m.name).clicked() {
                                    state.cancel_mate();
                                    state.selected = Some(id(m));
                                    state.drag = None;
                                }
                            }
                        });
                }
                let mut changed = None;
                if let Some(i) = mounts.iter().position(|m| Some(id(m)) == state.selected) {
                    let mut m = mounts[i].clone();
                    let model = &self.doc.views.modules.models[&m.model];
                    ui.separator();
                    ui.label(RichText::new(&m.name).strong().color(ui.colors().accent));
                    ui.small(&model.file);
                    if m.kind=="hc-sr04"{
                        ui.small("Излучатели смотрят вдоль +Y модуля. Сектор 15°, дальность 2–400 см.");
                        if ui.small_button("Со стороны излучателей").clicked(){
                            self.camera.look(m.pose().dir([0.,1.,0.]).map(|d| d as f32));
                            self.camera.fit();
                            self.texture=None;
                        }
                    }
                    if m.kind == "line" {
                        ui.small("Оптика на 10 мм вдоль +Y. Луч направлен по −Z, дальность до 15 мм.");
                        if ui.small_button("Показать оптику").clicked() {
                            let dir = m.pose().dir([0., 0., -1.]);
                            self.camera.look(dir.map(|d| d as f32));
                            self.camera.fit();
                            self.texture = None;
                        }
                    }
                    if let Some(e) = model.error() {
                        ui.colored_label(Color32::RED, e);
                    }
                    if m.motor() {
                        let scene = self.code.files.iter()
                            .filter_map(|s| s.lab.as_ref().map(|lab| &lab.scene))
                            .find(|scene| scene.assembly.as_ref().is_some_and(|link| link.id == m.circuit));
                        if let Some(doc) = state.shaft_controls(ui, &self.doc, &m, scene) {
                            let before = self.doc.revision;
                            self.change(doc);
                            if self.doc.revision == before {
                                self.code.placement.hint = self.message.clone();
                            }
                            return;
                        }
                        if state.form.is_some() {
                            return;
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut m.hidden, "Скрыть");
                        if ui.small_button("В начало").on_hover_text("Перенести в точку 0, 0, 0").clicked() {
                            m.xyz = [0.; 3];
                        }
                    });
                    ui.label("Плоскость перемещения");
                    ui.horizontal(|ui| {
                        for (i, t) in ["XY", "XZ", "YZ"].into_iter().enumerate() {
                            ui.selectable_value(&mut state.plane, i, t);
                        }
                    });
                    ui.checkbox(&mut state.snap, "Шаг 1 мм");
                    ui.add_space(4.);
                    Grid::new("place-xyz").spacing(vec2(7., 4.)).show(ui, |ui| {
                        ui.label("Ось");
                        ui.label("мм");
                        ui.label("градусы");
                        ui.end_row();
                        for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                            ui.strong(name);
                            let mut value = state.drag.as_ref().map_or(m.xyz[axis], |d| d.preview.xyz[axis]);
                            if ui
                                .add_sized([68., 24.], DragValue::new(&mut value).speed(0.25).range(-1e6..=1e6).max_decimals(3))
                                .changed()
                            {
                                m.xyz[axis] = value;
                            }
                            ui.add_sized(
                                [68., 24.],
                                DragValue::new(&mut m.degrees[axis])
                                    .speed(1.)
                                    .range(-3600.0..=3600.)
                                    .max_decimals(2),
                            );
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        for (i, name) in ["X +90°", "Y +90°", "Z +90°"].into_iter().enumerate() {
                            if ui.small_button(name).clicked() {
                                m.degrees[i] = (m.degrees[i] + 90.).rem_euclid(360.);
                            }
                        }
                    });
                    if m != mounts[i] {
                        changed = Some((i, m));
                    }
                }
                if let Some((i, m)) = changed {
                    let mut doc = self.doc.clone();
                    doc.views.modules.mounts[i] = m;
                    self.change(doc);
                }
                if !self.code.placement.hint.is_empty() {
                    ui.colored_label(ui.colors().warning, &self.code.placement.hint);
                }
            });
        });
        true
    }

    pub(in crate::editor) fn electronics_scene(&mut self, ui: &mut Ui, tools: bool) -> bool {
        if !self.code.placement.open {
            return false;
        }
        if tools || self.shell.hide_left || self.mode() != WorkspaceMode::Model {
            self.close_placement();
            return false;
        }
        let rack = &self.doc.views.modules;
        if !rack.ready(ui.ctx()) {
            ui.centered_and_justified(|ui| ui.label("Подготовка моделей…"));
            return true;
        }
        let st = &mut self.code.placement;
        let mut launch = false;
        let axis = 2 - st.plane;
        ui.add_space(7.);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(9.);
            if ui.button("Вписать").clicked() {
                self.camera = Default::default();
                st.frame = None;
                st.cache = None;
            }
            for (name, dir, plane) in [
                ("Сверху", [0., 0., 1.], 0),
                ("Спереди", [0., -1., 0.], 1),
                ("Справа", [1., 0., 0.], 2),
            ] {
                if ui.button(name).clicked() {
                    self.camera.look(dir);
                    st.plane = plane;
                    st.hint.clear();
                }
            }
            ui.separator();
            launch = ui.add(primary("Симуляция")).clicked();
            ui.small("Тяните устройство мышью · Фон — вращение · Правая кнопка — сдвиг · Колесо — масштаб");
        });
        if launch {
            self.navigate(WorkspaceMode::Sim);
            return true;
        }
        let (r, res) = ui.allocate_exact_size(
            ui.available_size().max(vec2(2., 2.)),
            Sense::click_and_drag(),
        );
        self.nav.scene_frame = Some((r, ui.ctx().pixels_per_point()));
        let index = |p| {
            st.cache
                .as_ref()?
                .pick(r, p)
                .filter(|i| *i < rack.mounts.len())
        };
        let hovered = res.hover_pos().and_then(index);
        let origin = ui
            .input(|s| s.pointer.press_origin())
            .or_else(|| res.interact_pointer_pos());
        if st.form.is_some()
            && res.clicked()
            && let Some(p) = origin
            && let Some(frame) = &st.cache
            && let Some(px) = frame.pixel(r, p)
            && let Some(m) = rack.mounts.iter().find(|m| Some(id(m)) == st.selected)
        {
            let (part, face) = frame.bodies[px];
            if let Some(body) = self.doc.parts.get(part as usize) {
                let mut form = drive::Form::for_part(&self.doc, part as usize, m);
                if body.shaft_face(face).is_ok() {
                    form.fit.face = Some(face);
                    form.keep = false;
                }
                st.form = Some(form);
                st.cache = None;
                ui.ctx().request_repaint();
            }
        } else if (res.clicked() || res.drag_started_by(PointerButton::Primary))
            && let Some(p) = origin
            && let Some(i) = index(p)
        {
            st.cancel_mate();
            let mount = &rack.mounts[i];
            st.selected = Some(id(mount));
            st.scroll = true;
            st.hint.clear();
            if !res.clicked()
                && let Some((lo, hi)) = st.frame
            {
                let size = [r.width(), r.height()];
                let cam = simulation::fitted(self.camera, size, (lo, hi));
                let proj = view::Projection::new(cam, size, lo, hi);
                if let Some(point) = on_plane(&proj, r, p, axis, mount.xyz[axis]) {
                    st.drag = Some(Drag {
                        start: mount.xyz,
                        point,
                        preview: mount.clone(),
                        revision: self.doc.revision,
                    });
                } else {
                    st.hint = "Плоскость видна с ребра. Смените вид или плоскость.".into();
                }
            }
        }
        if ui.input(|s| s.key_pressed(Key::Escape))
            || st
                .drag
                .as_ref()
                .is_some_and(|d| d.revision != self.doc.revision)
        {
            st.cancel_mate();
            st.drag = None;
            st.cache = None;
        }
        let selected = rack.mounts.iter().position(|m| Some(id(m)) == st.selected);
        let mut commit = None;
        if let Some(drag) = &mut st.drag {
            if let Some((lo, hi)) = st.frame
                && let Some(pos) = res.interact_pointer_pos()
            {
                let size = [r.width(), r.height()];
                let cam = simulation::fitted(self.camera, size, (lo, hi));
                let proj = view::Projection::new(cam, size, lo, hi);
                if let Some(pt) = on_plane(&proj, r, pos, axis, drag.start[axis]) {
                    for i in 0..3 {
                        if i == axis {
                            continue;
                        }
                        let v = drag.start[i] + pt[i] - drag.point[i];
                        drag.preview.xyz[i] = if st.snap { v.round() } else { v }.clamp(-1e6, 1e6);
                    }
                }
            }
            st.cache = None;
            if !ui.input(|i| i.pointer.primary_down()) {
                if let Some(i) = selected
                    && rack.mounts[i] != drag.preview
                {
                    commit = Some((i, drag.preview.clone()));
                }
                st.drag = None;
            }
        } else {
            let delta = res.drag_delta();
            if res.dragged_by(PointerButton::Secondary) || res.dragged_by(PointerButton::Middle) {
                let delta = delta / r.width().min(r.height());
                self.camera.pan[0] += delta.x;
                self.camera.pan[1] += delta.y;
            } else if res.dragged() {
                self.camera.rotate(delta.x, delta.y);
            }
            if res.hovered() {
                self.camera
                    .scale((ui.input(|s| s.smooth_scroll_delta.y) * 0.002).exp());
            }
        }
        let (size, cam) = simulation::assembly_frame(r, res.dragged(), self.camera);
        if st.cache.as_ref().is_none_or(|f| {
            f.camera != cam
                || f.size != size
                || f.revision != self.doc.revision
                || f.selection != selected
        }) {
            let mut preview;
            let doc = if let Some(trial) = &st.trial {
                preview = self.doc.clone();
                preview.views.modules.set_drive(trial.clone());
                &preview
            } else if let Some(d) = &st.drag
                && let Some(i) = selected
            {
                preview = self.doc.clone();
                preview.views.modules.mounts[i] = d.preview.clone();
                &preview
            } else {
                &self.doc
            };
            let (mut img, hits, offset, bounds) =
                simulation::draw(doc, cam, size, None, selected, st.frame);
            st.frame = Some(bounds);
            let owners = rack.piece_owners();
            let visible: Vec<_> = doc
                .parts
                .iter()
                .enumerate()
                .filter(|(i, p)| {
                    !doc.hidden.contains(i) && !doc.join_hidden.contains(&p.spec.model_id)
                })
                .map(|(i, _)| i)
                .collect();
            let pixels: Vec<_> = hits
                .iter()
                .map(|&(body, _)| {
                    owners
                        .get((body as usize).wrapping_sub(offset))
                        .map_or(u16::MAX, |i| *i as u16)
                })
                .collect();
            let bodies: Vec<_> = hits
                .into_iter()
                .map(|(body, face)| {
                    (
                        visible.get(body as usize).map_or(u32::MAX, |i| *i as u32),
                        face,
                    )
                })
                .collect();
            if let Some(form) = &st.form
                && let Some(body) = doc.parts.iter().position(|p| p.spec.model_id == form.part)
            {
                let w = size[0];
                for i in w..bodies.len() - w {
                    if bodies[i].0 as usize == body
                        && [i - 1, i + 1, i - w, i + w]
                            .iter()
                            .any(|j| bodies[*j].0 != bodies[i].0)
                    {
                        img.pixels[i] = Color32::from_rgb(0, 177, 142);
                    }
                }
            }
            if let Some(index) = selected {
                let w = size[0];
                for i in w..pixels.len() - w {
                    if pixels[i] as usize == index
                        && [i - 1, i + 1, i - w, i + w]
                            .iter()
                            .any(|j| pixels[*j] != pixels[i])
                    {
                        img.pixels[i] = ui.colors().accent;
                    }
                }
            }
            st.cache = Some(FrameCache {
                bodies,
                camera: cam,
                size,
                revision: self.doc.revision,
                selection: selected,
                texture: ui
                    .ctx()
                    .load_texture("placement-render", img, TextureOptions::LINEAR),
                pixels,
            });
        }
        let painter = ui.painter_at(r);
        painter.image(
            st.cache.as_ref().unwrap().texture.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            WHITE,
        );
        if let Some(i) = selected {
            let m = st.drag.as_ref().map_or(&rack.mounts[i], |d| &d.preview);
            let [x, y, z] = m.xyz;
            painter.text(
                r.left_bottom() + vec2(16., -14.),
                Align2::LEFT_BOTTOM,
                format!("{}    ·    X {x:.2}    Y {y:.2}    Z {z:.2} мм", m.name),
                FontId::proportional(14.),
                ui.colors().ink,
            );
        }
        if st.drag.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if st.form.is_some()
            && let Some(p) = res.hover_pos()
            && let Some(frame) = &st.cache
            && let Some(i) = frame.pixel(r, p)
            && (frame.bodies[i].0 as usize) < self.doc.parts.len()
        {
            res.on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(self.doc.name(frame.bodies[i].0 as usize));
        } else if let Some(i) = hovered {
            res.on_hover_cursor(CursorIcon::Grab)
                .on_hover_text(&rack.mounts[i].name);
        }
        if let Some((i, m)) = commit {
            let mut doc = self.doc.clone();
            doc.views.modules.mounts[i] = m;
            self.change(doc);
            ui.ctx().request_repaint();
        }
        true
    }
}
