use super::*;

pub(super) fn query(k: &str) -> bool {
    matches!(
        k,
        "snap"
            | "chain"
            | "solve"
            | "inspect"
            | "references"
            | "glyphs"
            | "loose_ends"
            | "drawing_bounds"
    )
}
pub(super) fn external(k: &str) -> bool {
    matches!(
        k,
        "project"
            | "include_3d"
            | "intersect"
            | "project_to_surface"
            | "intersection_curve"
            | "constraint.pierce"
            | "isoparametric_curve"
            | "fit_curves_to_section"
            | "spun_profile"
            | "replace"
    )
}
#[derive(Default, Serialize, Deserialize, Clone)]
pub(super) struct Forms {
    x: String,
    y: String,
    pub(super) range: Pt,
    delta: Pt,
    scale: Pt,
    angle: f64,
    degree: usize,
    knots: String,
    weights: String,
    tol: f64,
    pub(super) alt: bool,
    enabled: bool,
    axis: usize,
    pub(super) reference: usize,
    pub(super) xyz: [f64; 3],
    curve: String,
    link: String,
    options: [bool; 8],
    color: [u8; 3],
    pub(super) orbit: bool,
    pub(super) rotation: Pt,
    pub(super) zoom: f32,
    #[serde(skip)]
    depth_index: usize,
    #[serde(skip)]
    depth_cursor: Option<Pos2>,
}
fn list(s: &str) -> Result<Vec<f64>> {
    s.split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|v| !v.is_empty())
        .map(|v| {
            v.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| "Ожидается список чисел через пробел".into())
        })
        .collect()
}
const OPTIONS: [(&str, &str); 8] = [
    ("show_profile", "Выделять профиль"),
    ("show_points", "Точки"),
    ("show_dimensions", "Размеры"),
    ("show_constraints", "Ограничения"),
    ("show_projected", "Проекции"),
    ("show_construction", "Вспомогательные"),
    ("grid", "Сетка"),
    ("snap", "Привязки"),
];
impl Studio2 {
    pub(in crate::editor) fn grid_visible(&self) -> bool {
        !self.scene.view.hide_grid
    }
    pub(super) fn query(&mut self, b: &Book, k: &str, v: &V) -> Result<()> {
        self.refresh(b)?;
        let answer = execute(self.session.as_mut().ok_or("Нет сеанса")?, k, v)?;
        if k == "chain" {
            let ids: Vec<String> = serde_json::from_value(answer["curves"].clone())?;
            self.report = format!("Выбрано кривых  {}", ids.len());
            self.picks = ids;
        } else {
            self.report = serde_json::to_string_pretty(&answer)?
        }
        Ok(())
    }
    pub(super) fn init_form(&mut self, k: &str) {
        let f = &mut self.forms;
        f.alt = false;
        f.enabled = k != "auto_project" || AUTO_FACE.load(std::sync::atomic::Ordering::Relaxed);
        f.delta = [0.; 2];
        f.angle = 0.;
        f.scale = [1.; 2];
        f.degree = 3;
        f.tol = if k == "snap" { 1. } else { 0.01 };
        if f.x.is_empty() {
            f.x = "t".into();
            f.y = "0.02*t*t".into();
            f.range = [-20., 20.];
        }
        let v = &self.scene.view;
        f.color = v.color.unwrap_or([33, 100, 170]);
        f.options = [
            !v.hide_profile,
            !v.hide_points,
            !v.hide_dimensions,
            !v.hide_constraints,
            !v.hide_projected,
            !v.hide_construction,
            !v.hide_grid,
            !v.no_snap,
        ];
        if f.link.is_empty() || !self.scene.refs.iter().any(|r| r.0 == f.link) {
            f.link = self
                .scene
                .refs
                .first()
                .map(|r| r.0.clone())
                .unwrap_or_default()
        }
    }
    pub(super) fn form_args(&self, k: &str) -> Result<V> {
        let f = &self.forms;
        let ids = &self.picks;
        let first = || ids.first().ok_or("Выберите объект");
        let source = json!({"sketch":"Source","curve":f.curve.trim()});
        let reference = match f.reference {
            1 => json!({"body":"Base","face":f.xyz}),
            2 => json!({"body":"Base","edge":f.xyz}),
            3 => json!({"body":"Base","vertex":f.xyz}),
            4 => source.clone(),
            5 => json!({"sketch":"Source","point":f.curve.trim()}),
            6 => json!("origin"),
            _ => json!({"body":"Base"}),
        };
        Ok(match k {
            "equation_curve" | "equation_curve.edit" => {
                let mut v = json!({"x":f.x,"y":f.y,"start":f.range[0],"end":f.range[1]});
                if k.ends_with(".edit") {
                    v["curve"] = json!(first()?)
                }
                v
            }
            "edit_text" => json!({"entity":first()?,"text":self.text}),
            "spline.fit_tolerance" => json!({"points":self.xy,"tolerance":f.tol,"periodic":f.alt}),
            "spline.control_knots" => {
                let n = self.xy.len();
                let d = f.degree;
                if n <= d {
                    return Err("Число точек должно превышать степень".into());
                }
                let knots = if f.knots.trim().is_empty() {
                    (0..=n + d)
                        .map(|i| i.saturating_sub(d).min(n - d) as f64 / (n - d) as f64)
                        .collect()
                } else {
                    list(&f.knots)?
                };
                let mut v = json!({"points":self.xy,"degree":d,"knots":knots});
                if !f.weights.trim().is_empty() {
                    v["weights"] = json!(list(&f.weights)?)
                }
                v
            }
            "transform" => {
                json!({"entities":ids,"scale_x":f.scale[0],"scale_y":f.scale[1],"center":self.at,"angle":f.angle,"translate":f.delta})
            }
            "group.properties" => {
                json!({"group":first()?,"scale":if f.alt{"free"}else{"fixed"},"name":self.text,"show_constraints":f.enabled})
            }
            "unlink_curve_group" => {
                json!({"curve":first()?,"kind":if f.alt{"parallel"}else{"equal"}})
            }
            "constrainer" => json!({"entities":ids}),
            "detach_point" => {
                json!({"curve":first()?,"point":ids.get(1).ok_or("Выберите кривую, затем точку")?,"offset":f.delta})
            }
            "move_point" => json!({"point":first()?,"to":self.at}),
            "move_points" => {
                first()?;
                let mut moves = vec![];
                for id in ids {
                    let p = self
                        .scene
                        .points
                        .iter()
                        .find(|p| &p.0 == id)
                        .ok_or("Выберите только точки")?
                        .1;
                    moves.push(json!({"point":id,"to":[p[0]+f.delta[0],p[1]+f.delta[1]]}));
                }
                json!({"moves":moves})
            }
            "dimension_text" => json!({"dimension":first()?,"reset":true}),
            "options" => {
                let mut v = json!({});
                for ((key, _), value) in OPTIONS.iter().zip(f.options) {
                    v[*key] = json!(value)
                }
                v
            }
            "set_color" => json!({"color":f.enabled.then_some(f.color)}),
            "auto_project" => json!({"value":f.enabled}),
            "chain" => json!({"curve":first()?}),
            "snap" => json!({"at":self.at,"radius":f.tol}),
            "drawing_bounds" => {
                let path = std::path::Path::new(self.filename.trim());
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !matches!(ext.as_str(), "dxf" | "svg")
                    || !path.is_file()
                    || path.metadata()?.len() > 8_000_000
                {
                    return Err("Нужен SVG или DXF до 8 МБ".into());
                }
                json!({"text":std::fs::read_to_string(path)?,"format":ext})
            }
            "references" | "solve" | "glyphs" | "update_references" => json!({}),
            "project" | "intersect" | "include_3d" => {
                json!({"refs":[reference],"construction":self.guide})
            }
            "project_to_surface" => {
                json!({"curves":[source],"body":"Base","face":f.xyz,"direction":if f.alt{"curve"}else{"sketch"}})
            }
            "intersection_curve" => json!({"a":{"body":"Base"},"b":source}),
            "constraint.pierce" => json!({"point":first()?,"curve":source}),
            "isoparametric_curve" => {
                json!({"body":"Base","face":f.xyz,"direction":if f.alt{"v"}else{"u"}})
            }
            "fit_curves_to_section" => json!({"body":"Base"}),
            "spun_profile" => json!({"body":"Base","axis":(["X","Y","Z"][f.axis])}),
            "replace" => json!({"from":"Source","keep_ids":f.alt}),
            "break_link" | "freeze_link" | "resume_link" | "remove_link" => json!({"link":f.link}),
            "link_visibility" => json!({"link":f.link,"visible":f.enabled}),
            "repair_link" => json!({"link":f.link,"ref":reference}),
            _ => return Err("Выберите инструмент".into()),
        })
    }
    pub(super) fn form_ui(&mut self, ui: &mut Ui, k: &str) {
        let f = &mut self.forms;
        if matches!(
            k,
            "break_link"
                | "freeze_link"
                | "resume_link"
                | "remove_link"
                | "link_visibility"
                | "repair_link"
        ) {
            ComboBox::from_id_salt("links")
                .selected_text(if f.link.is_empty() {
                    "Нет ссылки"
                } else {
                    &f.link
                })
                .show_ui(ui, |ui| {
                    for (id, s) in &self.scene.refs {
                        ui.selectable_value(&mut f.link, id.clone(), s);
                    }
                });
        }
        let reference = matches!(k, "project" | "intersect" | "include_3d" | "repair_link");
        if reference {
            let labels = [
                "Тело Base",
                "Грань",
                "Ребро",
                "Вершина",
                "Кривая Source",
                "Точка Source",
                "Начало координат",
            ];
            ComboBox::from_id_salt("ref")
                .selected_text(labels[f.reference])
                .show_ui(ui, |ui| {
                    for (i, s) in labels.iter().enumerate() {
                        if k != "intersect" || matches!(i, 0..=2 | 4) {
                            ui.selectable_value(&mut f.reference, i, *s);
                        }
                    }
                });
        }
        if reference && matches!(f.reference, 1..=3)
            || matches!(k, "project_to_surface" | "isoparametric_curve")
        {
            ui.label("Точка на теле Base, мм");
            for (name, v) in ["X  ", "Y  ", "Z  "].iter().zip(&mut f.xyz) {
                ui.add(DragValue::new(v).prefix(*name).speed(0.1));
            }
        }
        if reference && matches!(f.reference, 4 | 5)
            || matches!(
                k,
                "project_to_surface" | "constraint.pierce" | "intersection_curve"
            )
        {
            ui.label("Код объекта в Source");
            ui.text_edit_singleline(&mut f.curve);
        }
        match k {
            "equation_curve" | "equation_curve.edit" => {
                ui.label("U(t)");
                ui.text_edit_singleline(&mut f.x);
                ui.label("V(t)");
                ui.text_edit_singleline(&mut f.y);
                coords(ui, &mut f.range, ["От", "До"]);
            }
            "edit_text" | "group.properties" => {
                if k == "group.properties" {
                    ui.checkbox(&mut f.alt, "Свободный масштаб");
                    ui.checkbox(&mut f.enabled, "Показывать связи");
                    ui.label("Название");
                }
                ui.text_edit_multiline(&mut self.text);
            }
            "spline.control_knots" => {
                ui.add(
                    DragValue::new(&mut f.degree)
                        .range(1..=9)
                        .prefix("Степень "),
                );
                ui.label("Узлы через пробел. Пусто — равномерные с зажатыми концами.");
                ui.text_edit_multiline(&mut f.knots);
                ui.label("Веса для степени 2");
                ui.text_edit_singleline(&mut f.weights);
            }
            "spline.fit_tolerance" => {
                ui.add(
                    DragValue::new(&mut f.tol)
                        .range(0.0001..=10.)
                        .speed(0.001)
                        .prefix("Допуск ")
                        .suffix(" мм"),
                );
                ui.checkbox(&mut f.alt, "Периодический");
            }
            "transform" => {
                ui.label("Центр");
                coords(ui, &mut self.at, ["U", "V"]);
                ui.label("Масштаб");
                coords(ui, &mut f.scale, ["U", "V"]);
                ui.add(DragValue::new(&mut f.angle).prefix("Угол ").suffix("°"));
            }
            "move_point" | "snap" => {
                coords(ui, &mut self.at, ["U", "V"]);
                if k == "snap" {
                    ui.add(
                        DragValue::new(&mut f.tol)
                            .range(0.001..=1000.)
                            .prefix("Радиус ")
                            .suffix(" мм"),
                    );
                }
            }
            "detach_point" => {
                ui.label("Выберите кривую, затем её точку");
            }
            "unlink_curve_group" => {
                ui.checkbox(&mut f.alt, "Параллельность вместо равенства");
            }
            "options" => {
                for ((_, s), v) in OPTIONS.iter().zip(&mut f.options) {
                    ui.checkbox(v, *s);
                }
            }
            "set_color" => {
                ui.checkbox(&mut f.enabled, "Собственный цвет");
                ui.color_edit_button_srgb(&mut f.color);
            }
            "auto_project" => {
                ui.checkbox(
                    &mut f.enabled,
                    "Проецировать границы при создании на грани до выхода из программы",
                );
            }
            "link_visibility" => {
                ui.checkbox(&mut f.enabled, "Показать");
            }
            "project_to_surface" => {
                ui.checkbox(&mut f.alt, "По нормали Source");
            }
            "isoparametric_curve" => {
                ui.checkbox(&mut f.alt, "Направление V вместо U");
            }
            "drawing_bounds" => {
                ui.label("Путь к SVG или DXF");
                ui.text_edit_singleline(&mut self.filename);
            }
            "spun_profile" => {
                ui.horizontal(|ui| {
                    for (i, name) in ["X", "Y", "Z"].iter().enumerate() {
                        ui.selectable_value(&mut f.axis, i, *name);
                    }
                });
            }
            "replace" => {
                ui.label("Текущая геометрия будет заменена содержимым Source");
                ui.checkbox(&mut f.alt, "Сохранить коды Source");
            }
            _ => {}
        }
        if matches!(k, "move_points" | "detach_point" | "transform") {
            coords(ui, &mut f.delta, ["ΔU", "ΔV"]);
        }
    }
    pub(super) fn orbit(&mut self, ui: &mut Ui) {
        let f = &mut self.forms;
        if !f.orbit {
            return;
        }
        let mut selected = None;
        eframe::egui::Window::new("3D · Обзор эскиза")
            .open(&mut f.orbit)
            .default_size(vec2(530., 410.))
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Изометрия").clicked() || f.zoom == 0. {
                        f.rotation = [-0.785398, 0.61548];
                        f.zoom = 1.;
                    }
                    if ui.button("Сверху").clicked() {
                        f.rotation = [0., std::f64::consts::FRAC_PI_2];
                        f.zoom = 1.;
                    }
                    ui.label("Тянуть — вращать, колесо — масштаб");
                });
                let (res, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
                if res.dragged() {
                    let delta = res.drag_delta() * 0.01;
                    f.rotation[0] += delta.x as f64;
                    f.rotation[1] += delta.y as f64;
                }
                if res.hovered() {
                    f.zoom = (f.zoom * ui.input(|i| (i.smooth_scroll_delta.y * 0.004).exp()))
                        .clamp(0.05, 100.);
                }
                let cam = camera::Camera::new(f.rotation);
                let rotate = |x, y, z| cam.project([x, y, z]);
                let Some(session) = &self.session else { return };
                let state = session.model.state();
                let Some(ss) = session.active_sketch.and_then(|id| state.sketch(id)) else {
                    return;
                };
                let paths: Vec<_> = self
                    .scene
                    .lines
                    .iter()
                    .map(|l| {
                        let path: Vec<_> =
                            if let Some(w) = ss.sketch.wires.iter().find(|w| w.id == l.id) {
                                w.pts.iter().map(|a| rotate(a.x, a.y, a.z)).collect()
                            } else {
                                l.path.iter().map(|a| rotate(a[0], a[1], 0.)).collect()
                            };
                        (l, path)
                    })
                    .collect();
                let mut bounds = Rect::NOTHING;
                for (_, pts) in &paths {
                    for a in pts {
                        bounds.extend_with(a.to_pos2());
                    }
                }
                for &point in self.scene.xyz.values() {
                    bounds.extend_with(cam.project(point).to_pos2());
                }
                if !bounds.is_finite() || bounds.size().max_elem() < 0.01 {
                    bounds = Rect::from_center_size(
                        if bounds.is_finite() {
                            bounds.center()
                        } else {
                            Pos2::ZERO
                        },
                        vec2(100., 100.),
                    );
                }
                let size = res.rect.size();
                let z = f.zoom
                    * 0.84
                    * (size.x / bounds.width().max(0.01)).min(size.y / bounds.height().max(0.01));
                let center = res.rect.center();
                let mut best = 8.;
                let pixel = |q| center + (cam.project(q) - bounds.center().to_vec2()) * z;
                let drawing = spatial(&self.tool) && needed(&self.tool) > 0;
                let mut cursor = None;
                if drawing {
                    let plane = self.workplane;
                    let coord =
                        |x, y| [[x, y, self.level], [x, self.level, y], [self.level, x, y]][plane];
                    let step = 10f64.powf((42. / z as f64).log10().round());
                    if let Some(c) = cam.intersect(bounds.center().to_vec2(), plane, self.level) {
                        let [x, y] = [[c[0], c[1]], [c[0], c[2]], [c[1], c[2]]][plane]
                            .map(|v| (v / step).round() * step);
                        for i in -10..=10 {
                            let draw = |a, b| {
                                p.line_segment(
                                    [pixel(a), pixel(b)],
                                    Stroke::new(0.65, Color32::from_gray(200)),
                                )
                            };
                            let r = i as f64 * step;
                            draw(coord(x + r, y - 10. * step), coord(x + r, y + 10. * step));
                            draw(coord(x - 10. * step, y + r), coord(x + 10. * step, y + r));
                        }
                    }
                }
                if let Some(mouse) = res.hover_pos() {
                    let at = bounds.center().to_vec2() + (mouse - center) / z;
                    if f.depth_cursor.is_none_or(|old| mouse.distance(old) > 4.) {
                        f.depth_index = 0;
                        f.depth_cursor = Some(mouse);
                    }
                    if ui.input(|k| k.key_pressed(Key::Tab)) {
                        f.depth_index = f.depth_index.wrapping_add(1);
                    }
                    let use_snap = !drawing
                        || (self.magnet
                            && !self.scene.view.no_snap
                            && self.palette.filters[0]
                            && !ui.input(|k| k.modifiers.alt));
                    let hits = if use_snap {
                        cam.candidates(&self.scene, at, self.palette.radius as f32 / z)
                    } else {
                        vec![]
                    };
                    let hit = hits.get(f.depth_index % hits.len().max(1));
                    let point = hit.map(|q| q.1).or_else(|| {
                        drawing
                            .then(|| cam.intersect(at, self.workplane, self.level))
                            .flatten()
                    });
                    if let Some(w) = point {
                        cursor = Some(pixel(w));
                        let title = hit.map_or_else(
                            || ["XY", "XZ", "YZ"][self.workplane].to_string(),
                            |(id, _)| {
                                format!(
                                    "{id} · Tab {}/{}",
                                    f.depth_index % hits.len() + 1,
                                    hits.len()
                                )
                            },
                        );
                        p.text(
                            res.rect.left_top() + vec2(8., 6.),
                            Align2::LEFT_TOP,
                            format!("{title}   X {:.3}   Y {:.3}   Z {:.3}", w[0], w[1], w[2]),
                            FontId::proportional(14.),
                            ui.colors().ink,
                        );
                        if res.clicked() {
                            if drawing {
                                self.orbit_point = Some(w)
                            } else if let Some((id, _)) = hit {
                                selected = Some((*id).to_owned());
                                best = 0.;
                            }
                        }
                    } else if drawing {
                        p.text(
                            res.rect.left_top() + vec2(8., 6.),
                            Align2::LEFT_TOP,
                            "Плоскость видна с ребра. Поверните вид.",
                            FontId::proportional(14.),
                            ui.colors().error,
                        );
                    }
                }
                for (trace, pts) in paths {
                    let id = &trace.id;
                    let line: Vec<_> = pts
                        .iter()
                        .map(|a| center + (*a - bounds.center().to_vec2()) * z)
                        .collect();
                    if let Some(mouse) = res
                        .interact_pointer_pos()
                        .filter(|_| res.clicked() && !drawing)
                    {
                        for w in line.windows(2) {
                            let d = w[1] - w[0];
                            let t =
                                ((mouse - w[0]).dot(d) / d.length_sq().max(1e-12)).clamp(0., 1.);
                            let r = mouse.distance(w[0] + t * d);
                            if r < best {
                                best = r;
                                selected = Some(id.clone());
                            }
                        }
                    }
                    let col = if self.picks.contains(id) {
                        Color32::ORANGE
                    } else {
                        ui.colors().accent
                    };
                    if line.len() == 1 {
                        p.circle_filled(line[0], 3., col);
                    } else if trace.axis || trace.guide || trace.infinite {
                        display::auxiliary(&p, &line, trace.axis, trace.infinite, col);
                    } else {
                        p.add(Shape::line(line, Stroke::new(2., col)));
                    }
                }
                for (id, &w) in &self.scene.xyz {
                    if !self.scene.hidden.contains(id) {
                        p.circle_filled(
                            pixel(w),
                            3.,
                            if self.picks.contains(id) {
                                Color32::ORANGE
                            } else {
                                ui.colors().accent
                            },
                        );
                    }
                }
                if drawing {
                    let mut path: Vec<_> = self
                        .xy
                        .iter()
                        .zip(&self.z_values)
                        .map(|(q, &h)| pixel([q[0], q[1], h]))
                        .collect();
                    path.extend(cursor);
                    if path.len() > 1 {
                        p.extend(Shape::dashed_line(&path, Stroke::new(1.5, ui.colors().accent), 6., 4.));
                    }
                }
                if let Some(pt) = cursor {
                    p.circle_stroke(pt, 6., Stroke::new(2., ui.colors().accent));
                }
                let origin = res.rect.left_bottom() + vec2(48., -48.);
                for (dir, name, col) in [
                    (rotate(1., 0., 0.), "X", Color32::RED),
                    (rotate(0., 1., 0.), "Y", ui.colors().accent),
                    (rotate(0., 0., 1.), "Z", ui.colors().accent),
                ] {
                    p.line_segment([origin, origin + dir * 27.], Stroke::new(2., col));
                    p.text(
                        origin + dir * 36.,
                        Align2::CENTER_CENTER,
                        name,
                        FontId::proportional(12.),
                        col,
                    );
                }
            });
        if let Some(id) = selected {
            self.toggle(id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn studio() -> (Studio2, Book) {
        let mut a = Studio2::new(Tool::Poly);
        let b = Book::default();
        a.refresh(&b).unwrap();
        (a, b)
    }
    fn commit(a: &mut Studio2, b: &mut Book) {
        let n = b.ops.len();
        a.apply(b);
        assert!(b.ops.len() > n, "{} {}", a.tool, a.report);
        b.validate().unwrap();
    }
    #[test]
    fn parametric_forms() {
        let (mut a, mut b) = studio();
        a.choose("equation_curve");
        commit(&mut a, &mut b);
        a.picks = vec![a.scene.lines[0].id.clone()];
        a.choose("equation_curve.edit");
        a.forms.y = "0.03*t*t".into();
        commit(&mut a, &mut b);
        for k in ["spline.control_knots", "spline.fit_tolerance"] {
            a.choose(k);
            a.xy = vec![[1., 2.], [3., 5.], [6., 4.], [12., 11.]];
            commit(&mut a, &mut b);
        }
        a.choose("spline.control_knots");
        a.forms.degree = 2;
        a.forms.weights = "1 0.70710678 1".into();
        a.xy = vec![[1., 0.], [1., 1.], [0., 1.]];
        commit(&mut a, &mut b);
        let before = b.clone();
        a.forms.weights = "1 -2 1".into();
        a.xy = vec![[1., 0.], [1., 1.], [0., 1.]];
        a.apply(&mut b);
        assert!(b == before);
    }
    #[test]
    fn interactive_queries() {
        let (mut a, mut b) = studio();
        a.choose("rectangle.two_point");
        a.xy = vec![[0., 0.], [10., 10.]];
        commit(&mut a, &mut b);
        a.picks = vec![a.scene.lines[0].id.clone()];
        for k in [
            "chain",
            "solve",
            "glyphs",
            "references",
            "snap",
            "inspect",
            "loose_ends",
        ] {
            let before = b.clone();
            a.choose(k);
            let v = a.args().unwrap();
            a.query(&b, k, &v).unwrap();
            assert!(before == b);
            if k == "chain" {
                assert_eq!(a.picks.len(), 4)
            }
        }
        a.choose("options");
        a.forms.options[6] = false;
        commit(&mut a, &mut b);
        assert!(!a.grid_visible());
        a.choose("set_color");
        commit(&mut a, &mut b);
        assert_eq!(a.scene.view.color, Some(a.forms.color));
    }
    #[test]
    fn external_visibility() {
        let (mut a, mut b) = studio();
        b.source_ops = vec![(
            "circle.center".into(),
            json!({"center":[2,1],"radius":12,"id":"rim"}),
        )];
        a.choose("project");
        a.forms.reference = 4;
        a.forms.curve = "rim".into();
        commit(&mut a, &mut b);
        assert_eq!(a.scene.lines.len(), 1);
        a.choose("link_visibility");
        a.forms.enabled = false;
        commit(&mut a, &mut b);
        assert!(a.scene.lines.is_empty());
        a.forms.enabled = true;
        commit(&mut a, &mut b);
        assert_eq!(a.scene.lines.len(), 1);
        for k in [
            "freeze_link",
            "resume_link",
            "update_references",
            "break_link",
        ] {
            a.choose(k);
            commit(&mut a, &mut b);
        }
        assert_eq!(a.scene.lines.len(), 1);
    }
    #[test]
    fn affine_form() {
        let (mut a, mut b) = studio();
        a.choose("circle.center");
        a.xy = vec![[1., 1.], [6., 1.]];
        commit(&mut a, &mut b);
        a.picks = vec![a.scene.lines[0].id.clone()];
        a.choose("transform");
        a.forms.scale = [2., 1.];
        a.forms.delta = [3., 4.];
        commit(&mut a, &mut b);
        assert!((a.scene.areas[0] - 50. * std::f64::consts::PI).abs() < 0.1);
    }
}

// Isolate transient solver frames from the persistent command journal.
// On release the main session applies one deterministic non-live operation.
pub(super) struct Preview {
    session: Option<Box<Session>>,
    from: Pt,
    pub(super) lines: Vec<Vec<Pt>>,
    pub(super) roles: Vec<(bool, bool, bool)>,
}
impl Preview {
    pub(super) fn failed(&self) -> bool {
        self.session.is_none()
    }
    pub(super) fn new(s: &Session, from: Pt) -> Self {
        Self {
            session: Some(Box::new(s.scratch())),
            from,
            roles: Vec::new(),
            lines: Vec::new(),
        }
    }
    pub(super) fn update(&mut self, id: &str, to: Pt) {
        if self.from == to {
            return;
        }
        let Some(s) = &mut self.session else { return };
        if execute(
            s,
            "drag",
            &json!({"entity":id,"from":self.from,"to":to,"live":true}),
        )
        .is_err()
        {
            self.session = None;
            self.lines.clear();
            return;
        }
        self.from = to;
        let state = s.model.state();
        if let Some(ss) = s.active_sketch.and_then(|id| state.sketch(id)) {
            let sk = &ss.sketch;
            self.lines.clear();
            self.roles.clear();
            for (i, c) in sk.curves.iter().enumerate() {
                if c.link.is_some() || c.construction && sk.view.hide_construction {
                    continue;
                }
                self.roles.push((c.construction, c.centerline, c.infinite));
                self.lines
                    .push(sk.polyline(i).into_iter().map(|p| [p.x, p.y]).collect());
            }
        }
    }
    pub(super) fn finish(&mut self) {
        if let Some(mut s) = self.session.take() {
            let _ = execute(&mut s, "drag_end", &json!({}));
        }
    }
}

#[cfg(test)]
mod interaction {
    use super::*;
    #[test]
    fn preview_is_transient() {
        let mut b = Book::default();
        b.ops.push((
            "line".into(),
            json!({"points":[[0,0],[10,0]],"ids":["edge"]}),
        ));
        let mut live = Preview::new(&b.replay().unwrap(), [5., 0.]);
        live.update("edge", [5., 3.]);
        assert!(live.lines[0].iter().any(|pt| pt[1] > 1.));
        live.finish();
        let mut a = Studio2::new(Tool::Poly);
        a.refresh(&b).unwrap();
        assert!(a.scene.lines[0].path.iter().all(|pt| pt[1] == 0.));
    }
    #[test]
    fn pierce_across_planes() {
        let mut b = Book {
            source_plane: 1,
            source_ops: vec![(
                "line".into(),
                json!({"points":[[3,-4],[3,4]],"ids":["through"]}),
            )],
            ..Default::default()
        };
        let mut a = Studio2::new(Tool::Poly);
        a.refresh(&b).unwrap();
        a.choose("point");
        a.xy = vec![[2., 2.]];
        a.apply(&mut b);
        a.picks = vec![a.scene.points[0].0.clone()];
        a.choose("constraint.pierce");
        a.forms.curve = "through".into();
        a.apply(&mut b);
        assert_eq!(b.ops.len(), 2, "{}", a.report);
        assert!(dist(a.scene.points[0].1, [3., 0.]) < 1e-5);
        b.validate().unwrap();
    }
    #[test]
    fn panels_and_orbit() {
        let mut b = Book::default();
        let mut a = Studio2::new(Tool::Poly);
        a.refresh(&b).unwrap();
        a.choose("line3d");
        a.xy = vec![[0., 0.], [8., 6.]];
        a.z_values = vec![0., 10.];
        a.apply(&mut b);
        assert!(!a.scene.lines.is_empty(), "{}", a.report);
        let ctx = Context::default();
        a.forms.orbit = true;
        for i in GROUPS.len() - 4..GROUPS.len() {
            a.tab = i;
            for &(k, _) in GROUPS[i].1 {
                a.choose(k);
                let _ = ctx.run(RawInput::default(), |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        a.ribbon(ui);
                        a.inspector(
                            ui,
                            &mut b,
                            &mut [0.; 2],
                            &Document::default(),
                            0,
                            None,
                            None,
                            &mut 1.,
                            &mut vec2(0., 0.),
                        );
                    });
                });
            }
        }
    }
}
