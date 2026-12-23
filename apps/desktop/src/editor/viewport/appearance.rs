//! Document paint is keyed by model ID. Face overrides have a local witness
//! so that a reordered mesh cannot silently transfer a tint by triangle ID.
use super::*;
use crate::view::Finish;
use kernel::api::record::brep::Surface;
use solidcraft_engine::{Session, cmd, kernel};
type RGB = [u8; 3];
const SURFACES: [(&str, RGB); 7] = [
    ("Плоскость", [123, 170, 213]),
    ("Цилиндр", [81, 182, 147]),
    ("Конус", [255, 174, 76]),
    ("Сфера", [203, 117, 185]),
    ("Тор", [146, 124, 218]),
    ("Сплайн", [224, 102, 90]),
    ("Другая", [168, 170, 172]),
];
fn kind(s: &Surface) -> usize {
    match s {
        Surface::Plane { .. } | Surface::PlaneThrough { .. } => 0,
        Surface::Cylinder { .. } => 1,
        Surface::Cone { .. } => 2,
        Surface::Sphere { .. } | Surface::BallPatch { .. } => 3,
        Surface::Torus { .. } => 4,
        Surface::Spline { .. } | Surface::RationalSpline { .. } => 5,
        _ => 6,
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Look {
    name: String,
    rgba: [u8; 4],
}
impl Default for Look {
    fn default() -> Self {
        Self {
            name: "По умолчанию".into(),
            rgba: [177, 192, 214, 255],
        }
    }
}
impl Look {
    fn color(&self) -> Color32 {
        let [r, g, b, _] = self.rgba;
        Color32::from_rgb(r, g, b)
    }
    fn desc(&self) -> String {
        let [r, g, b, a] = self.rgba;
        format!(
            "{}  #{r:02X}{g:02X}{b:02X}  {}%",
            self.name,
            (u32::from(a) * 100 + 127) / 255
        )
    }
    fn displayed(&self, override_alpha: Option<u8>) -> String {
        match override_alpha {
            None => self.desc(),
            Some(a) => {
                let mut look = self.clone();
                look.rgba[3] = a;
                format!("{} · задано для тела", look.desc())
            }
        }
    }
    fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.chars().count() <= 96
            && !self.name.chars().any(char::is_control)
    }
}
fn library() -> Result<Vec<Look>> {
    cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
    let mut s = Box::new(Session::new(solidcraft_engine::doc::Document::new(
        "Покрытия",
    )));
    let data = s.execute("appearance.library", &serde_json::json!({}))?;
    let mut out = vec![];
    for v in data["appearances"]
        .as_array()
        .ok_or("Недоступен список покрытий")?
    {
        if v["available"] == false {
            continue;
        }
        let (Some(name), Some(color)) = (v["name"].as_str(), v["color"].as_str()) else {
            continue;
        };
        let Ok(rgb) = u32::from_str_radix(color.trim_start_matches('#'), 16) else {
            continue;
        };
        let a = (255. * v["opacity"].as_f64().unwrap_or(1.)).round() as u8;
        let look = Look {
            name: name.into(),
            rgba: [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, a],
        };
        if look.valid() && !out.contains(&look) {
            out.push(look);
        }
    }
    if out.is_empty() {
        return Err("Нет доступных цветов".into());
    }
    Ok(out)
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Mark {
    index: u32,
    local: [f64; 3],
    surface: usize,
    look: Look,
}
impl Mark {
    fn resolve(&self, p: &Part) -> Option<u32> {
        let geometry = p.pick_geometry().ok()?;
        let point = p.spec.component.pose.point(self.local);
        let rec = geometry.try_record().ok()?;
        let matches = |i: usize| {
            rec.faces
                .get(i)
                .is_some_and(|f| kind(&f.surface) == self.surface)
                && geometry
                    .face_normal_at(i, point.into())
                    .ok()
                    .flatten()
                    .is_some()
        };
        if matches(self.index as usize) {
            return Some(self.index);
        }
        let mut candidates = (0..rec.faces.len()).filter(|&i| matches(i));
        let id = candidates.next()?;
        candidates.next().is_none().then_some(id as u32)
    }
}
#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::editor) struct Coat {
    body: Option<Look>,
    faces: Vec<Mark>,
    no_edges: bool,
    triangles: bool,
    opacity: Option<u8>,
}
// A Part is immutable. Resolving a face witness against an exact B-rep on every
// camera tick costs far more than cloning the small map of resolved colors.
#[derive(Clone)]
pub(in crate::editor) struct ResolvedFinish(Coat, Mode, Finish);
impl Coat {
    fn cached(&self, part: &Part, mode: Mode) -> Finish {
        if self.faces.is_empty() && mode != Mode::Surfaces {
            return self.finish(part, mode);
        }
        let mut slot = part.finish_cache.borrow_mut();
        if let Some(ResolvedFinish(coat, previous, finish)) = slot.as_ref()
            && coat == self && *previous == mode {
            return finish.clone();
        }
        let finish = self.finish(part, mode);
        *slot = Some(ResolvedFinish(self.clone(), mode, finish.clone()));
        finish
    }
    fn resolve_look(&self, part: &Part, face: Option<u32>) -> Option<&Look> {
        face.and_then(|id| {
            self.faces
                .iter()
                .rev()
                .find(|m| m.resolve(part) == Some(id))
                .map(|m| &m.look)
        })
        .or(self.body.as_ref())
    }
    fn uses(&self, part: &Part, look: Option<&Look>) -> bool {
        // Count the same resolved face only once. The last applicable mark
        // wins, just as in finish(). A fully covered base is not displayed.
        let mut covered = std::collections::BTreeSet::new();
        for mark in self.faces.iter().rev() {
            if let Some(id) = mark.resolve(part)
                && covered.insert(id)
                && Some(&mark.look) == look
            {
                return true;
            }
        }
        self.body.as_ref() == look
            && (covered.is_empty()
                || part
                    .pick_geometry()
                    .is_ok_and(|b| covered.len() < b.face_count()))
    }
    pub(in crate::editor) fn assembly_finish(&self, part: &Part) -> Finish {
        self.finish(part, Mode::Normal)
    }
    fn finish(&self, p: &Part, mode: Mode) -> Finish {
        let mut f = Finish {
            base: self.body.as_ref().map(|l| l.rgba),
            no_edges: self.no_edges,
            triangles: self.triangles,
            opacity: self.opacity,
            ..Default::default()
        };
        match mode {
            Mode::Normal => {
                for m in &self.faces {
                    if let Some(i) = m.resolve(p) {
                        f.faces.insert(i, m.look.rgba);
                    }
                }
            }
            Mode::Components => {
                const COLORS: [RGB; 9] = [
                    [63, 144, 211],
                    [239, 154, 70],
                    [75, 179, 128],
                    [172, 131, 216],
                    [210, 109, 137],
                    [79, 185, 197],
                    [186, 193, 85],
                    [130, 153, 198],
                    [218, 123, 80],
                ];
                let [r, g, b] = COLORS[(p.spec.model_id.saturating_sub(1) % 9) as usize];
                f.base = Some([r, g, b, 255]);
            }
            Mode::Surfaces => {
                if let Ok(g) = p.pick_geometry()
                    && let Ok(rec) = g.try_record()
                {
                    for (i, face) in rec.faces.iter().enumerate() {
                        let [r, g, b] = SURFACES[kind(&face.surface)].1;
                        f.faces.insert(i as u32, [r, g, b, 255]);
                    }
                }
            }
        }
        f
    }
}
impl Views {
    pub(super) fn validate_finishes(&self) -> Result<()> {
        if self.finishes.len() > 100
            || self.finishes.iter().any(|(id, f)| {
                *id == 0
                    || f.faces.len() > 1024
                    || f.body.as_ref().is_some_and(|l| !l.valid())
                    || f.faces.iter().any(|m| {
                        m.surface >= SURFACES.len()
                            || !m.look.valid()
                            || m.local.iter().any(|v| !v.is_finite())
                    })
            })
        {
            return Err("Некорректное оформление тела".into());
        }
        Ok(())
    }
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Mode {
    #[default]
    Normal,
    Components,
    Surfaces,
}
#[derive(Default)]
pub(super) struct Panel {
    pub(super) open: bool,
    move_panel: bool,
    mode: Mode,
    face: bool,
    brush: bool,
    dropper: bool,
    color: Look,
    clip: Option<Look>,
    presets: Option<Vec<Look>>,
    favorites: Vec<Look>,
    query: String,
}
enum Paint {
    Assign(Option<Look>),
    Replace(Look, Look),
    Edges(bool),
    Triangles(bool),
    Opacity(Option<u8>),
    Reset,
}
impl Editor {
    pub(in crate::editor) fn scene_finishes(&self, capture: bool) -> Vec<Finish> {
        let mode = self.nav.paint.mode;
        let analyzed = self.nav.analysis.active_for(self);
        if self.doc.views.finishes.is_empty() && mode == Mode::Normal && !analyzed {
            return vec![];
        }
        self.doc
            .parts
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                if capture {
                    !self.doc.hidden.contains(i) && (!self.solo || self.doc.selected == Some(*i))
                } else {
                    self.in_scene(*i)
                }
            })
            .map(|(_, b)| {
                let mut finish = self
                    .doc
                    .views
                    .finishes
                    .get(&b.spec.model_id)
                    .unwrap_or(&Coat::default())
                    .cached(b, mode);
                if analyzed {
                    finish.analysis = self.nav.analysis.layer(self, b.spec.model_id);
                }
                finish
            })
            .collect()
    }
    fn active_look(&self, face: bool) -> Result<Look> {
        Ok(self.assigned_look(face)?.unwrap_or_default())
    }
    fn assigned_look(&self, face: bool) -> Result<Option<Look>> {
        let p = self
            .doc
            .selected
            .and_then(|i| self.doc.parts.get(i))
            .ok_or("Выберите тело")?;
        let id = if face {
            Some(self.current_hit().ok_or("Щёлкните грань")?.id)
        } else {
            None
        };
        Ok(self
            .doc
            .views
            .finishes
            .get(&p.spec.model_id)
            .and_then(|c| c.resolve_look(p, id))
            .cloned())
    }
    fn apply_paint(&mut self, change: Paint, face: bool) -> Result<()> {
        if self.model_tool.is_some()
            || self.pull.is_some()
            || self.draft.is_some()
            || self.parameter_panel.is_some()
            || self.step_list.is_some()
            || self.controls.current.is_some()
            || self.controls.mirror.is_some()
        {
            return Err("Сначала завершите текущее редактирование".into());
        }
        let mut doc = self.doc.clone();
        let mut selected = self.selected_bodies();
        let hit = if face && matches!(change, Paint::Assign(_)) {
            let h = self.current_hit().ok_or("Выберите грань в 3D-виде")?;
            selected = vec![h.body];
            Some(h)
        } else {
            None
        };
        if let Paint::Replace(from, to) = &change {
            let mut n = 0;
            for c in doc.views.finishes.values_mut() {
                for l in c
                    .body
                    .iter_mut()
                    .chain(c.faces.iter_mut().map(|m| &mut m.look))
                {
                    if l == from {
                        *l = to.clone();
                        n += 1;
                    }
                }
            }
            if n == 0 {
                return Err("В документе нет такого явно назначенного покрытия".into());
            }
        } else {
            if selected.is_empty() {
                return Err("Выберите видимые тела".into());
            }
            for i in selected {
                let b = &doc.parts[i];
                let key = b.spec.model_id;
                if key == 0 {
                    return Err("Сохраните и откройте модель для назначения идентификаторов".into());
                }
                let c = doc.views.finishes.entry(key).or_default();
                match &change {
                    Paint::Assign(value) => {
                        if let Some(h) = hit {
                            c.faces.retain(|m| m.resolve(b) != Some(h.id));
                            if let Some(look) = value {
                                let local = assembly::Pose::default()
                                    .relative(b.spec.component.pose)
                                    .point(h.point);
                                let g = b.pick_geometry()?;
                                let rec = g.try_record()?;
                                let surface = kind(
                                    &rec.faces
                                        .get(h.id as usize)
                                        .ok_or("Потеряна грань")?
                                        .surface,
                                );
                                let mark = Mark {
                                    index: h.id,
                                    local,
                                    surface,
                                    look: look.clone(),
                                };
                                if mark.resolve(b) != Some(h.id) {
                                    return Err("Не удалось привязать цвет к точке грани".into());
                                }
                                c.faces.push(mark);
                            }
                        } else {
                            c.body = value.clone();
                        }
                    }
                    Paint::Edges(on) => c.no_edges = !*on,
                    Paint::Triangles(on) => c.triangles = *on,
                    Paint::Opacity(op) => c.opacity = *op,
                    Paint::Reset => *c = Coat::default(),
                    Paint::Replace(..) => unreachable!(),
                }
                if *c == Coat::default() {
                    doc.views.finishes.remove(&key);
                }
            }
        }
        doc.views.validate_finishes()?;
        if self.doc.views.finishes != doc.views.finishes {
            let (last, group, solo) = (self.nav.hit, self.nav.picks.clone(), self.solo);
            self.change(doc);
            self.nav.hit = last;
            self.nav.picks = group;
            self.solo = solo;
        }
        Ok(())
    }
    fn same_look(&mut self, face: bool) {
        let look = match self.assigned_look(face) {
            Ok(look) => look,
            Err(error) => {
                self.message = error.to_string();
                return;
            }
        };
        let ids = self
            .doc
            .parts
            .iter()
            .enumerate()
            .filter(|(i, b)| {
                !self.doc.hidden.contains(i)
                    && (!self.solo || Some(*i) == self.doc.selected)
                    && self
                        .doc
                        .views
                        .finishes
                        .get(&b.spec.model_id)
                        .map_or(look.is_none(), |c| c.uses(b, look.as_ref()))
            })
            .map(|(i, _)| i)
            .collect();
        self.pick_group(ids);
    }
    pub(super) fn similar_look_button(&mut self, ui: &mut Ui) {
        let face = self.current_hit().is_some();
        let enabled = !self.selected_bodies().is_empty()
            && !self.selected_surface().is_some_and(|h| h.is_cut());
        let title = if face {
            "По покрытию грани"
        } else {
            "По покрытию тела"
        };
        if ui
            .add_enabled(enabled, Button::new(title))
            .on_hover_text("Выбрать видимые тела, на которых встречается это покрытие")
            .clicked()
        {
            self.same_look(face);
            ui.close_menu();
        }
    }
    pub(in crate::editor) fn paint_click(&mut self) {
        if !self.nav.paint.open {
            return;
        }
        let face = self.nav.paint.face;
        if self.nav.paint.dropper {
            self.nav.paint.dropper = false;
            match self.active_look(face) {
                Ok(c) => {
                    self.nav.paint.color = c;
                    self.message = "Цвет выбран".into();
                }
                Err(e) => self.message = e.to_string(),
            }
        } else if self.nav.paint.brush {
            let paint = self.nav.paint.color.clone();
            self.message = match self.apply_paint(Paint::Assign(Some(paint)), face) {
                Ok(()) => "Оформление применено".into(),
                Err(e) => e.to_string(),
            };
        }
    }
    pub(super) fn color_mode(&self) -> u8 {
        self.nav.paint.mode as u8
    }
    pub(super) fn paint_window(&mut self, ctx: &Context) {
        if self.nav.paint.open
            && !ctx.wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.nav.paint.brush = false;
            self.nav.paint.dropper = false;
        }
        let mut panel = std::mem::take(&mut self.nav.paint);
        if panel.open {
            let mut open = true;
            Window::new("Внешний вид и цвет")
                .open(&mut open)
                .movable(panel.move_panel)
                .default_width(394.)
                .default_pos(pos2(14., 180.))
                .vscroll(true)
                .show(ctx, |ui| panel.ui(self, ui));
            if !open {
                panel.open = false;
                panel.brush = false;
                panel.dropper = false;
            }
        }
        self.nav.paint = panel;
    }
}
impl Panel {
    fn ui(&mut self, e: &mut Editor, ui: &mut Ui) {
        let old = self.mode;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.mode, Mode::Normal, "Оформление");
            ui.selectable_value(&mut self.mode, Mode::Components, "Цвета компонентов");
            ui.selectable_value(&mut self.mode, Mode::Surfaces, "Типы поверхностей");
        });
        if old != self.mode {
            e.texture = None;
        }
        if self.mode == Mode::Surfaces {
            ui.horizontal_wrapped(|ui| {
                for (name, [r, g, b]) in SURFACES {
                    ui.colored_label(Color32::from_rgb(r, g, b), name);
                }
            });
        }
        if self.mode != Mode::Normal {
            ui.small("Цвета анализа временно перекрывают назначенные покрытия.");
        }
        ui.separator();
        let mut action = None;
        let mut same = false;
        let selected = e.selected_bodies();
        let face = e.current_hit().map(|h| h.id);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.face, false, format!("Тела · {}", selected.len()));
            ui.selectable_value(
                &mut self.face,
                true,
                face.map_or("Грань".into(), |id| format!("Грань {}", id + 1)),
            );
            ui.checkbox(&mut self.move_panel, "Перемещать окно")
                .on_hover_text("Разрешить перемещение панели за заголовок");
        });
        let current = e.active_look(self.face).ok();
        if let Some(i) = e.doc.selected
            && let Some(part) = e.doc.parts.get(i)
        {
            let coat = e
                .doc
                .views
                .finishes
                .get(&part.spec.model_id)
                .cloned()
                .unwrap_or_default();
            if let Some(l) = &current {
                let target = if self.face
                    && coat
                        .faces
                        .iter()
                        .any(|m| m.resolve(part) == face && face.is_some())
                {
                    "Грань"
                } else if coat.body.is_some() {
                    "Тело"
                } else {
                    "Базовый вид"
                };
                ui.label(format!("{target} · {}", l.displayed(coat.opacity)));
            } else {
                ui.small("Щёлкните грань на модели.");
            }
            ui.horizontal_wrapped(|ui| {
                let mut edges = !coat.no_edges;
                let mut triangles = coat.triangles;
                if ui.checkbox(&mut edges, "Линии рёбер").changed() {
                    action = Some(Paint::Edges(edges));
                }
                if ui.checkbox(&mut triangles, "Треугольники").changed() {
                    action = Some(Paint::Triangles(triangles));
                }
                ui.menu_button("Непрозрачность", |ui| {
                    for value in [None, Some(100), Some(75), Some(50), Some(25), Some(10)] {
                        let op = value.map(|v| (v as f32 * 2.55).round() as u8);
                        if ui
                            .selectable_label(
                                coat.opacity == op,
                                value.map_or("По покрытию".into(), |v| format!("{v} %")),
                            )
                            .clicked()
                        {
                            action = Some(Paint::Opacity(op));
                            ui.close_menu();
                        }
                    }
                });
            });
            ui.collapsing("Откуда берётся цвет", |ui| {
                let legend = |v: Option<&Look>| v.map_or("наследуется".into(), Look::desc);
                if let Some(id) = face {
                    ui.label(format!(
                        "Грань · {}",
                        legend(
                            coat.faces
                                .iter()
                                .find(|m| m.resolve(part) == Some(id))
                                .map(|m| &m.look)
                        )
                    ));
                }
                ui.label(format!("Тело · {}", legend(coat.body.as_ref())));
                ui.label(format!("Основа · {}", Look::default().desc()));
            });
        }
        ui.separator();
        if self.presets.is_none() {
            self.presets = Some(library().unwrap_or_else(|err| {
                e.message = err.to_string();
                Vec::new()
            }));
        }
        ui.collapsing("Библиотека покрытий",|ui|{
            ui.small("Цвет и непрозрачность из библиотеки SolidCraft. Без текстур и оптических эффектов.");
            ui.add(TextEdit::singleline(&mut self.query).hint_text("Поиск по названию"));
            let query=self.query.trim().to_lowercase();
            ScrollArea::vertical().id_salt("look-presets").max_height(131.).show(ui,|ui|{
                for l in self.favorites.iter().chain(self.presets.iter().flatten().filter(|l|!self.favorites.contains(l))){
                    if !l.name.to_lowercase().contains(&query){continue;}
                    ui.horizontal(|ui|{
                        let (r,_)=ui.allocate_exact_size(vec2(24.,16.),Sense::hover());
                        ui.painter().rect_filled(r,2.,l.color());
                        if ui.selectable_label(*l==self.color,&l.name).clicked(){self.color=l.clone();}
                    });
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            let mut rgb = [self.color.rgba[0], self.color.rgba[1], self.color.rgba[2]];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                self.color.rgba[..3].copy_from_slice(&rgb);
                self.color.name = "Свой цвет".into();
            }
            ui.add(
                TextEdit::singleline(&mut self.color.name)
                    .char_limit(96)
                    .desired_width(138.),
            );
            if let Some(i) = self.favorites.iter().position(|f| *f == self.color) {
                if ui.button("Убрать из избранного").clicked() {
                    self.favorites.remove(i);
                }
            } else if ui
                .button("В избранное")
                .on_hover_text("В начало библиотеки на время сеанса")
                .clicked()
                && self.color.valid()
            {
                self.favorites.insert(0, self.color.clone());
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Синий").clicked() {
                self.color = Look {
                    name: "Синий".into(),
                    rgba: [32, 123, 218, 255],
                };
            }
            if ui.button("Медь").clicked() {
                self.color = Look {
                    name: "Медь".into(),
                    rgba: [196, 101, 56, 255],
                };
            }
            if ui.button("Мята").clicked() {
                self.color = Look {
                    name: "Мята".into(),
                    rgba: [61, 185, 158, 255],
                };
            }
            let mut percent = (u32::from(self.color.rgba[3]) * 100 + 127) / 255;
            ui.label("Непрозрачность");
            if ui
                .add(DragValue::new(&mut percent).range(0..=100).suffix(" %"))
                .changed()
            {
                self.color.rgba[3] = ((percent * 255 + 50) / 100) as u8;
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Назначить").clicked() {
                action = Some(Paint::Assign(Some(self.color.clone())));
            }
            if ui.button("Сбросить цвет").clicked() {
                action = Some(Paint::Assign(None));
            }
            if ui.toggle_value(&mut self.brush, "Кисть").changed() {
                self.dropper = false;
            }
            if ui.toggle_value(&mut self.dropper, "Пипетка").changed() {
                self.brush = false;
            }
        });
        if self.brush || self.dropper {
            ui.small("Щёлкните по модели. Esc завершает работу инструмента.");
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(current.is_some(), Button::new("Копировать"))
                .clicked()
            {
                self.clip = current.clone();
            }
            if ui
                .add_enabled(self.clip.is_some(), Button::new("Вставить"))
                .clicked()
            {
                action = Some(Paint::Assign(self.clip.clone()));
            }
            if ui
                .add_enabled(
                    current.is_some() && !selected.is_empty(),
                    Button::new("Выбрать похожие"),
                )
                .on_hover_text(
                    "Видимые тела с таким же покрытием на теле или хотя бы на одной грани",
                )
                .clicked()
            {
                same = true;
            }
        });
        ui.collapsing("Покрытия документа и замена", |ui| {
            let mut looks = Vec::new();
            for c in e.doc.views.finishes.values() {
                for l in c.body.iter().chain(c.faces.iter().map(|m| &m.look)) {
                    if !looks.contains(l) {
                        looks.push(l.clone());
                    }
                }
            }
            if looks.is_empty() {
                ui.small("Нет назначенных покрытий");
            }
            for l in looks {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(l.desc()).clicked() {
                        self.color = l.clone();
                    }
                    if ui
                        .button("Заменить все")
                        .on_hover_text("Во всём документе заменить это покрытие выбранным")
                        .clicked()
                    {
                        action = Some(Paint::Replace(l, self.color.clone()));
                    }
                });
            }
            if ui.button("Снять всё оформление выбранных тел").clicked()
            {
                action = Some(Paint::Reset);
            }
        });
        if same {
            e.same_look(self.face);
        }
        if let Some(a) = action {
            e.message = match e.apply_paint(a, self.face) {
                Ok(()) => "Оформление обновлено".into(),
                Err(e) => e.to_string(),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> Editor {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.doc = File::load(&home::sample_path("interference.sldrcad")).unwrap();
        e.doc.selected = Some(0);
        e
    }
    fn red() -> Look {
        Look {
            name: "Красный".into(),
            rgba: [227, 41, 12, 255],
        }
    }
    #[test]
    fn paint_panel_shows_rendered_alpha_without_changing_the_preset() {
        let c = red();
        assert!(c.displayed(Some(64)).contains("25%"));
        assert!(c.displayed(Some(128)).contains("50%"));
        assert!(c.displayed(None).contains("100%"));
        assert!(!Panel::default().move_panel);
    }
    #[test]
    fn native_starter_palette_available() -> Result<()> {
        let list = library()?;
        assert!(list.len() > 8);
        assert!(list.iter().all(|l| l.valid()));
        assert!(list.iter().any(|l| l.rgba[0] > l.rgba[1]));
        Ok(())
    }
    #[test]
    fn color_by_id_multiselect_replace_roundtrip_undo() -> Result<()> {
        let mut e = setup();
        let k = e.doc.parts[0].spec.model_id;
        e.apply_paint(Paint::Assign(Some(red())), false)?;
        e.same_look(false);
        assert_eq!(e.selected_bodies(), vec![0]);
        let mut d = e.doc.clone();
        d.reorder_parts(&[1, 0])?;
        d.solve()?;
        e.change(d);
        e.doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/21");
        assert_eq!(e.doc.parts[1].spec.model_id, k);
        assert_eq!(e.scene_finishes(false)[1].base, Some(red().rgba));
        assert!(e.scene_finishes(true)[0].base.is_none());
        e.pick_group(vec![0, 1]);
        e.apply_paint(Paint::Assign(Some(red())), false)?;
        e.apply_paint(Paint::Replace(red(), Look::default()), false)?;
        assert!(
            e.scene_finishes(true)
                .iter()
                .all(|f| f.base == Some(Look::default().rgba))
        );
        e.travel(false);
        assert!(
            e.scene_finishes(true)
                .iter()
                .all(|f| f.base == Some(red().rgba))
        );
        e.travel(true);
        assert!(
            e.scene_finishes(true)
                .iter()
                .all(|f| f.base == Some(Look::default().rgba))
        );
        e.pick_group(vec![0, 1]);
        let before = e.doc.bytes()?;
        assert!(
            e.apply_paint(
                Paint::Assign(Some(Look {
                    name: " ".into(),
                    ..red()
                })),
                false
            )
            .is_err()
        );
        assert_eq!(e.doc.bytes()?, before);
        Ok(())
    }
    #[test]
    fn same_look_counts_each_visible_body_using_a_resolved_face_or_uncovered_base() -> Result<()> {
        let mut e = setup();
        e.doc = File::load(&home::sample_path("view3d-nested.sldrcad"))?;
        let pick = |e: &mut Editor, origin: [f64; 3], direction: [f64; 3]| -> Result<()> {
            let b = e.doc.parts[2].pick_geometry()?;
            let h = b
                .face_hits_by_ray(origin, direction)?
                .into_iter()
                .min_by(|a, b| a.distance.total_cmp(&b.distance))
                .unwrap();
            let hit = Hit::surface(2, b, h.face, h.point, h.distance);
            e.nav.picks = None;
            e.select_hit(hit);
            Ok(())
        };
        e.pick_group(vec![1]);
        e.apply_paint(Paint::Assign(Some(red())), false)?;
        pick(&mut e, [32., 10., 45.], [-1., 0., 0.])?;
        e.apply_paint(Paint::Assign(Some(red())), true)?;
        if let Some(dir) = std::env::var_os("PICK_EXAMPLE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("Покрытия.sldrcad"),
                e.doc.bytes()?,
            )?;
        }
        let n = e.undo.len();
        e.same_look(true);
        assert_eq!(e.selected_bodies(), [1, 2]);
        e.pick_group(vec![1]);
        e.same_look(false);
        assert_eq!(e.selected_bodies(), [1, 2]);
        e.pick_group(vec![0]);
        e.same_look(false);
        assert_eq!(e.selected_bodies(), [0, 2]);
        assert_eq!(e.undo.len(), n);
        e.doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        for (z, dz) in [(31., 1.), (60., -1.)] {
            pick(&mut e, [20., 10., z], [0., 0., dz])?;
            e.apply_paint(Paint::Assign(Some(red())), true)?;
        }
        e.pick_group(vec![0]);
        e.same_look(false);
        assert_eq!(e.selected_bodies(), [0]);
        e.pick_group(vec![1]);
        e.same_look(false);
        assert_eq!(e.selected_bodies(), [1, 2]);
        e.doc.hidden.push(2);
        e.same_look(false);
        assert_eq!(e.selected_bodies(), [1]);
        e.doc.hidden.clear();
        e.pick_group(vec![0]);
        e.apply_paint(
            Paint::Assign(Some(Look {
                name: "Другой материал".into(),
                ..red()
            })),
            false,
        )?;
        e.same_look(false);
        assert_eq!(e.selected_bodies(), [0]);
        Ok(())
    }
    #[test]
    fn face_override_remains_local_and_reset_reveals_body() -> Result<()> {
        let mut e = setup();
        e.doc.parts.truncate(1);
        let r = Rect::from_min_size(Pos2::ZERO, vec2(520., 400.));
        let h = e.hits_at(r, r.center())?[0];
        e.select_hit(h);
        e.apply_paint(Paint::Assign(Some(red())), false)?;
        let blue = Look {
            name: "Синий".into(),
            rgba: [0, 0, 255, 255],
        };
        e.apply_paint(Paint::Assign(Some(blue.clone())), true)?;
        assert_eq!(e.active_look(true)?, blue);
        let mut s = e.doc.parts[0].spec.clone();
        s.component.pose.t[2] += 30.;
        e.doc.parts[0] = Rc::new(s.make()?);
        assert_eq!(e.scene_finishes(true)[0].faces[&h.id], blue.rgba);
        e.apply_paint(Paint::Assign(None), true)?;
        assert_eq!(e.active_look(true)?, red());
        assert!(e.scene_finishes(true)[0].faces.is_empty());
        e.nav.paint.mode = Mode::Surfaces;
        assert!(e.scene_finishes(false)[0].faces.len() >= 6);
        e.nav.paint.mode = Mode::Normal;
        assert_eq!(e.scene_finishes(true)[0].base, Some(red().rgba));
        Ok(())
    }
    #[test]
    fn png_inherits_finish_and_analysis_mode() -> Result<()> {
        let mut e = setup();
        e.doc.parts.truncate(1);
        e.apply_paint(Paint::Assign(Some(red())), false)?;
        let capture = capture::Capture::default();
        let pixels = capture.render(&e, [280, 220])?.pixels;
        // A cube in isometric view puts a vertex at the frame centre.
        // Check the entire frame, including the edge overlay.
        let expected = view::scene_finished(
            &[(&e.doc.parts[0].mesh, false)],
            Camera {
                zoom: e.camera.zoom * 1.14,
                ..e.camera
            },
            [280, 220],
            None,
            None,
            None,
            &[Finish {
                base: Some(red().rgba),
                ..Default::default()
            }],
        )
        .0;
        assert!(pixels.iter().filter(|c| c.r() > c.b()).count() > 3000);
        assert!(
            pixels
                .iter()
                .zip(&expected.pixels)
                .all(|(&c, &p)| c == Color32::WHITE.blend(p))
        );
        e.nav.paint.mode = Mode::Components;
        let analysis = capture.render(&e, [280, 220])?.pixels;
        assert!(pixels.iter().zip(&analysis).filter(|(a, b)| a != b).count() > 3000);
        e.nav.paint.mode = Mode::Normal;
        assert_eq!(pixels, capture.render(&e, [280, 220])?.pixels);
        Ok(())
    }
    #[test]
    fn appearance_raster_keeps_depth_picks_and_translucent_backdrop() {
        let e = setup();
        let parts = [(&e.doc.parts[0].mesh, false)];
        let cam = Camera {
            ground: Ground::Off,
            style: Style::Shaded,
            ..Default::default()
        };
        let run = |f: Finish| view::scene_finished(&parts, cam, [280, 220], None, None, None, &[f]);
        let (a, hits) = run(Finish::default());
        let (b, h) = run(Finish {
            base: Some(red().rgba),
            opacity: Some(128),
            ..Default::default()
        });
        assert_eq!(hits, h);
        let i = 110 * 280 + 140;
        assert_ne!(hits[i].0, u32::MAX);
        assert_eq!(b.pixels[i].a(), 128);
        assert!(b.pixels[i].r() > b.pixels[i].b());
        assert_eq!(a.pixels[i].a(), 255);
        let (c, _) = run(Finish {
            triangles: true,
            ..Default::default()
        });
        assert!(
            a.pixels
                .iter()
                .zip(&c.pixels)
                .filter(|(u, v)| u != v)
                .count()
                > 60
        );
    }
}

impl Editor {
    pub(in crate::editor) fn view_colors(&mut self, faces:bool){
        let mode=if faces{Mode::Surfaces}else{Mode::Components};
        let current=&mut self.nav.paint.mode;
        *current=if *current==mode{Mode::Normal}else{mode};
        self.texture=None;
    }
}

impl Document{
    pub(in crate::editor) fn body_look(&self, id: u64) -> Option<(String, [u8; 4])> {
        let look = self.views.finishes.get(&id)?.body.as_ref()?;
        Some((look.name.clone(), look.rgba))
    }
    pub(in crate::editor) fn set_body_look(&mut self, id: u64, value: Option<(String, [u8; 4])>) {
        if let Some((name, rgba)) = value {
            self.views.finishes.entry(id).or_default().body = Some(Look { name, rgba });
        } else if let Some(coat) = self.views.finishes.get_mut(&id) {
            coat.body = None;
            if *coat == Coat::default() {
                self.views.finishes.remove(&id);
            }
        }
    }
    pub(in crate::editor) fn solid_finish(&mut self,id:u64,color:[u8;3]){
        self.views.finishes.entry(id).or_default().body=Some(Look{name:"Окраска".into(),rgba:[color[0],color[1],color[2],255]});
    }
}

#[cfg(test)]
impl Document{
    pub(in crate::editor) fn demo_metal(&mut self,idx:usize,include:impl Fn([f64;3])->bool)->Result<()>{
        let part=&self.parts[idx];
        let coat=self.views.finishes.entry(part.spec.model_id).or_default();
        let data=part.pick_geometry()?.try_record()?;
        for (i,f) in data.faces.iter().enumerate(){
            let Some((tri,_))=part.mesh.triangles.iter().zip(&part.mesh.tri_face).find(|(_,id)|**id==i as u32)else{continue;};
            let v=tri.map(|k|part.mesh.positions[k as usize]);
            let p=[v.iter().map(|q|q.x).sum::<f64>()/3.,v.iter().map(|q|q.y).sum::<f64>()/3.,v.iter().map(|q|q.z).sum::<f64>()/3.];
            if include(p){
                let q=if matches!(&f.surface,Surface::Cylinder{..}){[v[0].x,v[0].y,v[0].z]}else{p};
                coat.faces.push(Mark{index:i as u32,local:q,surface:kind(&f.surface),look:Look{name:"Металл".into(),rgba:[159,178,204,255]}});
            }
        }
        Ok(())
    }
}
