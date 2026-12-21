//! Surface analysis is scoped to the current document revision and visible bodies.
mod status;
use super::*;
use crate::view::analysis::{Layer, Visibility};
use eframe::egui;
use serde_json::json;
use solidcraft_engine::SurfaceAnalysis as Mode;
use std::{collections::BTreeMap, sync::Arc};

const MODES: &[(&str, &str, &str)] = &[
    (
        "inspect.zebra",
        "Зебра",
        "Отражённые полосы помогают оценить плавность переходов между гранями.",
    ),
    (
        "inspect.draft",
        "Уклоны",
        "Зелёный — положительный уклон, красный — отрицательный, жёлтый — в пределах допуска.",
    ),
    (
        "inspect.overhang",
        "Нависающие поверхности",
        "Красным показаны превышения угла над плоскостью печати.",
    ),
    (
        "inspect.environment_map",
        "Карта отражений",
        "На поверхности отражаются небо, горизонт и студийный свет.",
    ),
    (
        "inspect.accessibility",
        "Доступ с направления",
        "Зелёный — видимая для инструмента область, красный — перекрытая или обратная сторона. Оценка по сетке, без учёта диаметра инструмента.",
    ),
    (
        "inspect.curvature_map",
        "Кривизна",
        "От синего для плоскости до красного при достижении предельной кривизны. Измерение в вершинах сетки.",
    ),
    (
        "inspect.thickness",
        "Толщина стенки",
        "Ниже минимума — чёрная штриховка, выше максимума — белая. Внутри интервала от красного к синему. Без данных остаётся цвет тела.",
    ),
    (
        "inspect.curvature_comb",
        "Гребёнка",
        "Бирюзовые отрезки показывают кривизну, оранжевая линия соединяет их концы.",
    ),
    (
        "inspect.isocurve",
        "Изолинии",
        "Оранжевые линии вдоль U, бирюзовые вдоль V. Линии ограничены контурами грани.",
    ),
    (
        "inspect.control_net",
        "Контрольная сетка",
        "Управляющие точки и рёбра сплайновой поверхности. Аналитические грани могут не иметь сетки.",
    ),
    (
        "inspect.continuity",
        "Стыки граней",
        "Проверка непрерывности вдоль общих рёбер граней тела. Зазор, угол между нормалями и скачок кривизны.",
    ),
];
#[derive(Default)]
struct Lines {
    traces: Vec<(bool, Vec<[f32; 3]>)>,
    markers: Vec<[f32; 3]>,
    vertices: usize,
}
impl Lines {
    fn push(&mut self, second: bool, path: impl IntoIterator<Item = [f32; 3]>) -> Result<()> {
        let path: Vec<_> = path.into_iter().collect();
        self.vertices += path.len();
        if self.vertices > 200_000 || path.iter().flatten().any(|v| !v.is_finite()) {
            return Err("Слишком много точек. Уменьшите число линий".into());
        }
        if path.len() > 1 {
            self.traces.push((second, path));
        }
        Ok(())
    }
    fn new(session: &solidcraft_engine::Session, cmd: &str) -> Result<Self> {
        let mut lines = Self::default();
        let xyz =
            |v: solidcraft_engine::kernel::api::record::Vec3| [v.x as f32, v.y as f32, v.z as f32];
        match cmd {
            "inspect.isocurve" => {
                for face in
                    session.isocurve_lines(solidcraft_engine::doc::display_quality::current())
                {
                    for iso in face.iter() {
                        lines.push(iso.along_u, iso.points.iter().copied().map(xyz))?;
                    }
                }
            }
            "inspect.control_net" => {
                for net in session.control_net_overlay() {
                    for segment in net.segments {
                        lines.push(false, segment.map(xyz))?;
                    }
                    lines.markers.extend(net.points.into_iter().map(xyz));
                }
            }
            "inspect.curvature_comb" => {
                for comb in &session.comb.as_ref().ok_or("Нет данных гребёнки")?.teeth
                {
                    for &tooth in comb {
                        lines.push(false, tooth.map(xyz))?;
                    }
                    lines.push(true, comb.iter().map(|t| xyz(t[1])))?;
                }
            }
            _ => return Err("Нет выбранного анализа".into()),
        }
        if lines.traces.is_empty() && lines.markers.is_empty() {
            return Err("На выбранной грани нет линий".into());
        }
        Ok(lines)
    }
}
impl Editor {
    pub(in crate::editor) fn paint_analysis(&self, painter: &Painter, r: Rect) {
        if let Some(panel) = &self.model_tool
            && let Some(proj) = self.scene_projection(r)
        {
            panel.paint_loft(painter, r, &proj, self.doc.revision);
        }
        let panel = &self.nav.analysis;
        if panel.applied.is_none() && panel.net.is_none() {
            return;
        }
        let visible = ids(self);
        for a in panel.applied.iter().chain(&panel.net) {
            if a.revision != self.doc.revision || visible != a.ids {
                continue;
            }
            let Some(proj) = self.scene_projection(r) else {
                return;
            };
            let xy = |p| {
                let [x, y, _] = proj.point(p);
                r.min + vec2(x, y)
            };
            let p = painter.with_clip_rect(r.intersect(painter.clip_rect()));
            for seam in &a.seams {
                seam.paint(&p, xy, false);
            }
            if let Some(seam) = panel.options.focus.and_then(|i| a.seams.get(i)) {
                seam.paint(&p, xy, true);
            }
            let Some(lines) = a.lines.as_ref() else {
                continue;
            };
            for (secondary, path) in &lines.traces {
                let stroke = if *secondary {
                    Stroke::new(1.7, Color32::from_rgb(242, 86, 26))
                } else {
                    Stroke::new(1.4, Color32::from_rgb(0, 127, 148))
                };
                p.add(Shape::line(path.iter().copied().map(xy).collect(), stroke));
            }
            for &q in &lines.markers {
                p.circle_filled(xy(q), 3., Color32::from_rgb(186, 47, 105));
            }
        }
    }
}

struct Active {
    seams: Vec<status::Seam>,
    revision: u64,
    index: usize,
    ids: Vec<u64>,
    layers: BTreeMap<u64, Layer>,
    report: String,
    lines: Option<Lines>,
}
pub(super) struct Panel {
    pub(super) open: bool,
    index: usize,
    direction: usize,
    stripes: u32,
    count: u32,
    density: u32,
    length: f64,
    angle: f64,
    limit: f64,
    tolerance: f64,
    radius: f64,
    min: f64,
    max: f64,
    upper: bool,
    focus: bool,
    applied: Option<Active>,
    net: Option<Active>,
    effects: Vec<solidcraft_engine::status_items::StatusId>,
    options: status::Options,
    error: String,
    movable: bool,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            open: false,
            index: 0,
            direction: 2,
            stripes: 12,
            count: 4,
            density: 40,
            length: 1.,
            angle: 1.,
            limit: 45.,
            tolerance: 0.,
            radius: 5.,
            min: 1.,
            max: 5.,
            upper: false,
            focus: false,
            applied: None,
            net: None,
            effects: vec![],
            options: Default::default(),
            error: String::new(),
            movable: false,
        }
    }
}
fn ids(e: &Editor) -> Vec<u64> {
    e.doc
        .parts
        .iter()
        .enumerate()
        .filter(|(i, _)| e.in_scene(*i))
        .map(|(_, b)| b.spec.model_id)
        .collect()
}
fn field(
    part: &Part,
    mode: Mode,
    map: Option<&solidcraft_engine::ThicknessMap>,
) -> Result<Arc<[f32]>> {
    if !matches!(mode, Mode::Curvature { .. } | Mode::Thickness { .. }) {
        return Ok(Arc::from([]));
    }
    let mesh = &part.mesh;
    let mut faces = vec![u32::MAX; mesh.positions.len()];
    for (tri, &id) in mesh.triangles.iter().zip(&mesh.tri_face) {
        for &idx in tri {
            faces[idx as usize] = id;
        }
    }
    let mut values = vec![f32::NAN; mesh.positions.len()];
    let b = part.pick_geometry()?;
    if let Some(m) = map {
        // The native and viewport tessellations can differ. Match samples on
        // their original bounded face; never take a value through a thin wall.
        let mut samples = BTreeMap::<u32, Vec<([f64; 3], f32)>>::new();
        for ((p, &face), &v) in m.mesh.positions.iter().zip(&m.face).zip(m.values.iter()) {
            if v.is_finite() {
                samples.entry(face).or_default().push(([p.x, p.y, p.z], -v))
            }
        }
        let mut budget = 30_000_000usize;
        for (i, p) in mesh.positions.iter().enumerate() {
            let Some(points) = samples.get(&faces[i]) else {
                continue;
            };
            budget = budget.checked_sub(points.len()).ok_or(
                "Слишком сложная поверхность. Изолируйте деталь или уменьшите детализацию",
            )?;
            let mut best = f64::INFINITY;
            for &([x, y, z], value) in points {
                let d = (p.x - x).powi(2) + (p.y - y).powi(2) + (p.z - z).powi(2);
                if d < best {
                    best = d;
                    values[i] = value;
                }
            }
        }
    } else if matches!(mode, Mode::Curvature { .. }) {
        for (i, p) in mesh.positions.iter().enumerate() {
            if faces[i] == u32::MAX {
                continue;
            }
            if let Some([a, b]) =
                b.face_principal_curvatures_at(faces[i] as usize, [p.x, p.y, p.z].into())?
            {
                values[i] = a.abs().max(b.abs()) as f32;
            }
        }
    }
    Ok(values.into())
}
fn parse_mm(s: &str) -> Option<f64> {
    s.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn millimetres(value: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(value)
        .range(0.001..=1e6)
        .speed(0.001)
        .min_decimals(3)
        .max_decimals(6)
        .custom_parser(parse_mm)
}

impl Panel {
    pub(super) fn active_for(&self, e: &Editor) -> bool {
        self.applied
            .as_ref()
            .is_some_and(|a| a.revision == e.doc.revision && ids(e) == a.ids)
    }
    pub(super) fn layer(&self, e: &Editor, id: u64) -> Option<Layer> {
        let a = self.applied.as_ref()?;
        if a.revision != e.doc.revision {
            return None;
        }
        a.layers.get(&id).cloned()
    }
    fn compute(&self, e: &Editor) -> Result<Active> {
        let mut d = e.doc.clone();
        let mut index = 0;
        d.parts.retain(|_| {
            let visible = e.in_scene(index);
            index += 1;
            visible
        });
        if d.parts.is_empty() {
            return Err("Покажите хотя бы одно тело".into());
        }
        let (command, _, _) = MODES[self.index];
        if self.index == 10 {
            return self.options.compute(e, d);
        }
        if self.index >= 7 {
            let hit = e.current_hit().ok_or("Выберите грань в окне 3D")?;
            let wanted = e.doc.parts[hit.body].spec.model_id;
            d.parts.retain(|p| p.spec.model_id == wanted);
            let mut session = workbench::session(&d)?;
            let mut params = json!({"faces":[hit.point]});
            if self.index != 9 {
                params["count"] = json!(self.count);
            }
            if self.index == 7 {
                params["density"] = json!(self.density);
                params["length"] = json!(self.length);
            }
            session.execute(command, &params).map_err(|why| {
                if self.index == 9 && why.to_string().contains("no control net") {
                    "У выбранной грани нет контрольной сетки. Выберите сплайновую поверхность."
                        .to_owned()
                } else if self.index == 9 {
                    format!("Не удалось получить сетку выбранной грани. {why}")
                } else {
                    why.to_string()
                }
            })?;
            let state = session.execute("inspect.analysis", &json!({}))?;
            // Control nets have their own overlay in SolidCraft.
            if command != "inspect.control_net" && state["active"] != command {
                return Err("Ядро не подтвердило анализ выбранной грани".into());
            }
            let lines = Lines::new(&session, command)?;
            let report = format!(
                "Тело B{wanted} · грань {} · линий {} · маркеров {}",
                hit.id + 1,
                lines.traces.len(),
                lines.markers.len()
            );
            return Ok(Active {
                seams: vec![],
                index: self.index,
                revision: e.doc.revision,
                ids: ids(e),
                layers: BTreeMap::new(),
                report,
                lines: Some(lines),
            });
        }
        let sign = if self.direction < 3 { 1. } else { -1. };
        let axis = self.direction % 3;
        let mut dir = [0.; 3];
        dir[axis] = sign;
        let params = match command {
            "inspect.zebra" => json!({"stripes":self.stripes}),
            "inspect.draft" => json!({"pull":dir,"angle":self.angle}),
            "inspect.overhang" => {
                json!({"direction":dir,"angle":self.limit,"angle_tolerance_deg":self.tolerance})
            }
            "inspect.accessibility" => json!({"direction":dir}),
            "inspect.curvature_map" => json!({"radius":self.radius}),
            "inspect.thickness" => {
                let mut v = json!({"min":self.min,"method":"ray","focus":self.focus});
                if self.upper {
                    if self.max <= self.min {
                        return Err("Максимум должен быть больше минимума".into());
                    }
                    v["max"] = json!(self.max)
                }
                v
            }
            _ => json!({}),
        };
        let count = d
            .parts
            .iter()
            .map(|p| p.mesh.positions.len())
            .sum::<usize>();
        if matches!(self.index, 5 | 6) && count > 60_000 {
            return Err("Для точного анализа изолируйте деталь. Предел 60 000 вершин".into());
        }
        let mut session = workbench::session(&d)?;
        session.execute(command, &params)?;
        let mode = session
            .analysis
            .ok_or("Не удалось включить анализ поверхности")?;
        let state = session.execute("inspect.analysis", &json!({}))?;
        if state["active"] != command {
            return Err("Ядро не подтвердило режим анализа".into());
        }
        let visibility = matches!(mode, Mode::Access { .. }).then(|| {
            Arc::new(Visibility::new(
                d.parts.iter().map(|b| &b.mesh),
                axis,
                sign as f32,
            ))
        });
        let floor = d
            .parts
            .iter()
            .flat_map(|b| &b.mesh.positions)
            .map(|p| ([p.x, p.y, p.z][axis] * sign) as f32)
            .fold(f32::INFINITY, f32::min)
            + 1e-5;
        let mut layers = BTreeMap::new();
        let world = session.world_state()?;
        let mut total = 0;
        let mut low = f32::INFINITY;
        let mut high = f32::NEG_INFINITY;
        let (mut thin, mut thick) = (0, 0);
        for part in &d.parts {
            let id = part.spec.model_id;
            let map = if matches!(mode, Mode::Thickness { .. }) {
                let body = world
                    .body(&format!("B{id}"))
                    .ok_or("Не найдено тело анализа")?;
                Some(session.thickness_map(body).ok_or("Нет измерений толщины")?)
            } else {
                None
            };
            let field = field(part, mode, map.as_deref())?;
            for &v in field.iter().filter(|v| v.is_finite()) {
                total += 1;
                if let Mode::Thickness { min, max, .. } = mode {
                    use crate::view::analysis::below;
                    thin += usize::from(below(v, min as f32));
                    thick += usize::from(max.is_some_and(|m| below(m as f32, v)));
                }
                low = low.min(v);
                high = high.max(v);
            }
            layers.insert(
                id,
                Layer {
                    mode,
                    field,
                    floor,
                    visibility: visibility.clone(),
                },
            );
        }
        let mut report = format!("Тел в анализе · {}", layers.len());
        let settings = match self.index {
            0 => format!("Полосы · {}", self.stripes),
            1 => format!("Направление {:?} · угол {}°", dir, self.angle),
            2 => format!(
                "Направление {:?} · угол {}° · допуск {}°",
                dir, self.limit, self.tolerance
            ),
            4 => format!("Направление {:?}", dir),
            5 => format!("Радиус {} мм", self.radius),
            6 => format!(
                "Минимум {} мм · максимум {}",
                self.min,
                if self.upper {
                    format!("{} мм", self.max)
                } else {
                    "нет".into()
                }
            ),
            _ => String::new(),
        };
        if !settings.is_empty() {
            report.push('\n');
            report.push_str(&settings);
        }
        if matches!(mode, Mode::Thickness { .. } | Mode::Curvature { .. }) {
            if total == 0 {
                return Err("Нет измеримых участков поверхности".into());
            }
            let unit = if self.index == 6 { "мм" } else { "1/мм" };
            report.push_str(&format!(
                "\nОт {low:.4} до {high:.4} {unit} · вершин с данными {total} из {count}"
            ));
        }
        if self.index == 6 {
            report.push_str(&format!(
                "\nВершин ниже минимума · {thin}\nВершин выше максимума · {thick}"
            ))
        }
        Ok(Active {
            seams: vec![],
            index: self.index,
            revision: e.doc.revision,
            ids: ids(e),
            layers,
            lines: None,
            report,
        })
    }
    fn stop(&mut self, e: &mut Editor) {
        self.applied = None;
        self.error.clear();
        e.texture = None;
    }
    pub(super) fn show(&mut self, ctx: &Context, e: &mut Editor) {
        self.sync_effects(e);
        if !self.open {
            return;
        }
        let mut open = true;
        Window::new("Анализ поверхностей")
            .movable(self.movable)
            .default_width(345.)
            .default_height(420.)
            .vscroll(true)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.checkbox(&mut self.movable, "Перемещать окно");
                ui.horizontal_wrapped(|ui| {
                    for (i, &(_, title, _)) in MODES.iter().enumerate() {
                        if ui.selectable_value(&mut self.index, i, title).changed() {
                            self.error.clear();
                        }
                    }
                });
                ui.separator();
                ui.label(MODES[self.index].2);
                if matches!(self.index, 1 | 2 | 4) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Направление");
                        for (i, n) in ["X", "Y", "Z", "−X", "−Y", "−Z"].into_iter().enumerate()
                        {
                            ui.selectable_value(&mut self.direction, i, n);
                        }
                    });
                }
                if (7..=9).contains(&self.index) {
                    if let Some(h) = e.current_hit() {
                        if self.error == "Выберите грань в окне 3D" {
                            self.error.clear();
                        }
                        ui.label(format!(
                            "Выбрана грань {} на теле B{}",
                            h.id + 1,
                            e.doc.parts[h.body].spec.model_id
                        ));
                    } else {
                        ui.label("Щёлкните грань в окне 3D.");
                    }
                }
                match self.index {
                    10 => self.options.controls(ui),
                    7 | 8 => {
                        ui.add(egui::Slider::new(&mut self.count, 1..=20).text("Линий на ось"));
                        if self.index == 7 {
                            ui.add(egui::Slider::new(&mut self.density, 5..=100).text("Зубьев"));
                            ui.add(
                                egui::Slider::new(&mut self.length, 0.01..=5.).text("Множитель"),
                            );
                        }
                    }
                    0 => {
                        ui.add(egui::Slider::new(&mut self.stripes, 1..=200).text("Полосы"));
                    }
                    1 => {
                        ui.add(egui::Slider::new(&mut self.angle, 0.0..=89.99).text("Угол, °"));
                    }
                    2 => {
                        ui.add(egui::Slider::new(&mut self.limit, 0.0..=90.0).text("Угол, °"));
                        ui.add(
                            egui::Slider::new(&mut self.tolerance, 0.0..=90.0).text("Допуск, °"),
                        );
                    }
                    5 => {
                        ui.add(millimetres(&mut self.radius).prefix("Радиус, мм  "));
                    }
                    6 => {
                        ui.add(millimetres(&mut self.min).prefix("Минимум, мм  "));
                        if ui.checkbox(&mut self.upper, "Ограничить сверху").changed() && self.upper
                        {
                            self.max = self.max.max(2. * self.min)
                        }
                        if self.upper {
                            ui.add(millimetres(&mut self.max).prefix("Максимум, мм  "));
                        }
                        ui.checkbox(&mut self.focus, "Только выход за границы");
                    }
                    _ => {}
                }
                ui.horizontal(|ui| {
                    if ui.button("Показать").clicked() {
                        match self.compute(e) {
                            Ok(active) => {
                                if self.index == 9 {
                                    self.net = Some(active);
                                } else {
                                    self.options.focus = None;
                                    self.applied = Some(active);
                                }
                                self.sync_effects(e);
                                self.error.clear();
                                e.texture = None;
                            }
                            Err(err) => self.error = err.to_string(),
                        }
                    }
                    if ui.button("Отключить").clicked() {
                        if self.index == 9 {
                            self.net = None;
                            self.error.clear();
                        } else {
                            self.stop(e)
                        }
                        self.sync_effects(e);
                    }
                });
                if !self.error.is_empty() {
                    ui.colored_label(Color32::DARK_RED, &self.error);
                }
                for a in self.net.iter().chain(&self.applied) {
                    ui.strong(format!("Включено · {}", MODES[a.index].1));
                    ui.label(&a.report);
                    if !a.seams.is_empty() {
                        self.options.results(ui, &a.seams);
                    }
                }
            });
        self.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn editor() -> Editor {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.doc = File::load(&home::sample_path("view3d-pipe-result.sldrcad")).unwrap();
        e
    }
    #[test]
    fn native_modes_keep_selection_depth_and_document() {
        let mut e = editor();
        let initial = e.doc.bytes().unwrap();
        let parts = [(&e.doc.parts[0].mesh, true)];
        for index in 0..7 {
            let mut panel = Panel {
                index,
                ..Default::default()
            };
            let active = panel
                .compute(&e)
                .unwrap_or_else(|err| panic!("{} {err}", MODES[index].0));
            println!(
                "{} {}",
                MODES[index].0,
                active.report.lines().take(2).collect::<Vec<_>>().join(" ")
            );
            match index {
                5 => assert!(active.report.contains("0.5000 1/мм")),
                6 => assert!(active.report.contains("1.0000 до 20.0000 мм")),
                _ => {}
            }
            panel.applied = Some(active);
            e.nav.analysis = panel;
            assert!(e.nav.analysis.active_for(&e));
            let finish = e.scene_finishes(false);
            assert!(finish[0].analysis.is_some());
            for n in [100, 150, 200] {
                let mut cam = e.camera;
                if index == 2 {
                    // Look up at the bottom ring so the tested face is visible.
                    cam.tilt = 2.8;
                }
                if n == 200 {
                    cam.lens = Lens::Perspective;
                }
                let render = |f: &[view::Finish]| {
                    view::scene_finished(&parts, cam, [2 * n, n], None, None, None, f)
                };
                let (base, hits) = render(&[]);
                let (painted, more) = render(&finish);
                assert!(hits == more);
                if index != 2 {
                    assert!(painted.pixels != base.pixels, "{} {n}", MODES[index].0);
                } else {
                    // With the only downward surface on the build plate nothing is highlighted.
                    assert!(painted.pixels == base.pixels);
                    let mut above = finish.clone();
                    above[0].analysis.as_mut().unwrap().floor = -1.;
                    assert!(render(&above).0.pixels != base.pixels);
                }
            }
            assert!(e.doc.bytes().unwrap() == initial);
        }
        let mut panel = std::mem::take(&mut e.nav.analysis);
        panel.stop(&mut e);
        assert!(panel.applied.is_none());
    }
    #[test]
    fn exact_limit_is_not_a_defect() -> Result<()> {
        let mut e = editor();
        let mut panel = Panel {
            index: 6,
            focus: true,
            upper: true,
            max: 20.,
            ..Default::default()
        };
        let parts = [(&e.doc.parts[0].mesh, true)];
        let cam = e.camera;
        let render = |finish: &[view::Finish]| {
            view::scene_finished(&parts, cam, [480, 340], None, None, None, finish).0
        };
        let base = render(&[]);
        for (min, max, error) in [(1., 20., false), (1.001, 20., true), (1., 19.999, true)] {
            panel.min = min;
            panel.max = max;
            let a = panel.compute(&e)?;
            assert_eq!(a.report.contains("ниже минимума · 0"), min <= 1.);
            assert_eq!(a.report.contains("выше максимума · 0"), max >= 20.);
            panel.applied = Some(a);
            e.nav.analysis = panel;
            assert_eq!(
                render(&e.scene_finishes(false)).pixels != base.pixels,
                error
            );
            panel = std::mem::take(&mut e.nav.analysis);
        }
        Ok(())
    }
    #[test]
    fn overlay_uses_selected_face_without_editing_model() -> Result<()> {
        let mut e = editor();
        let r = Rect::from_min_size(Pos2::ZERO, vec2(740., 550.));
        let mut panel = Panel {
            index: 7,
            ..Default::default()
        };
        assert!(panel.compute(&e).is_err());
        let h = e.hits_at(r, r.center())?[0];
        e.select_hit(h);
        let before = e.doc.bytes()?;
        for index in 7..=8 {
            panel.index = index;
            let a = panel.compute(&e)?;
            let l = a.lines.as_ref().unwrap();
            assert!(l.traces.iter().any(|(different, _)| *different));
            assert!(l.traces.iter().any(|(different, _)| !*different));
            assert!(l.vertices > 40);
            assert!(a.layers.is_empty());
        }
        panel.index = 9;
        assert!(panel.compute(&e).is_err());
        assert_eq!(before, e.doc.bytes()?);
        e.doc = File::load(&home::sample_path("view3d-loft-result.sldrcad"))?;
        let h = e.hits_at(r, r.center())?[0];
        e.select_hit(h);
        let a = panel.compute(&e)?;
        let l = a.lines.as_ref().unwrap();
        assert!(!l.markers.is_empty() && !l.traces.is_empty());
        Ok(())
    }
    #[test]
    fn millimetre_input_preserves_precision() {
        for input in ["1.001", " 1,001 "] {
            assert_eq!(parse_mm(input), Some(1.001));
        }
        for input in ["NaN", "inf", "1.2,3"] {
            assert_eq!(parse_mm(input), None);
        }
    }
    #[test]
    fn rejects_empty_invalid_and_outdated_settings() {
        let mut e = editor();
        let mut panel = Panel {
            index: 6,
            upper: true,
            max: 0.1,
            ..Default::default()
        };
        assert!(panel.compute(&e).is_err());
        panel.index = 0;
        panel.stripes = 201;
        assert!(panel.compute(&e).is_err());
        panel.stripes = 24;
        panel.applied = Some(panel.compute(&e).unwrap());
        e.doc.hidden.push(0);
        assert!(!panel.active_for(&e));
        assert!(panel.compute(&e).is_err());
    }
}

impl Panel{
    pub(super) fn activate(&mut self,key:&str,e:&mut Editor){
        if let Some(i)=MODES.iter().position(|v|v.0==key){self.index=i;}
        self.open=true;
        if let Ok(result)=self.compute(e){self.applied=Some(result);e.texture=None;}
    }
}
