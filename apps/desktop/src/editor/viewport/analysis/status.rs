//! Retain diagnostics in the view, separate from the model and undo stack.
use super::*;
use ContinuityVerdict::*;
use solidcraft_engine::{
    status_details::{ContinuityDetail, ContinuityVerdict},
    status_items::StatusId as Slot,
};

fn color(v: ContinuityVerdict) -> Color32 {
    match v {
        Smooth => Color32::from_rgb(0, 142, 87),
        CurvatureJump => Color32::from_rgb(120, 72, 200),
        Sharp => Color32::from_rgb(211, 106, 0),
        Gap => Color32::from_rgb(202, 31, 56),
    }
}
fn verdict(v: ContinuityVerdict) -> &'static str {
    match v {
        Smooth => "Плавно",
        CurvatureJump => "Скачок кривизны",
        Sharp => "Излом",
        Gap => "Зазор",
    }
}
#[derive(Clone)]
pub(super) struct Seam {
    detail: ContinuityDetail,
    order: String,
    path: Vec<[f32; 3]>,
}
impl Seam {
    pub(super) fn paint(&self, p: &Painter, project: impl Fn([f32; 3]) -> Pos2, focus: bool) {
        if self.path.len() < 2 {
            return;
        }
        let stroke = Stroke::new(if focus { 4. } else { 2. }, color(self.detail.verdict));
        p.add(Shape::line(
            self.path.iter().copied().map(&project).collect(),
            stroke,
        ));
        if focus {
            let d = &self.detail;
            let xyz = match d.verdict {
                Gap => d.gap_at,
                Sharp => d.normal_angle_at,
                _ => d.curvature_jump_at,
            };
            let point = project(xyz.map(|x| x as f32));
            p.circle_filled(point, 5., Color32::WHITE);
            p.circle_stroke(point, 5., stroke);
        }
    }
    fn row(&self, ui: &mut Ui, n: usize, focus: &mut Option<usize>) {
        let d = &self.detail;
        let label = format!(
            "{} · ребро {} · {} · {}",
            d.body,
            d.edge + 1,
            self.order,
            verdict(d.verdict)
        );
        if ui
            .selectable_label(
                *focus == Some(n),
                RichText::new(label).color(color(d.verdict)),
            )
            .clicked()
        {
            *focus = (*focus != Some(n)).then_some(n);
        }
        if *focus == Some(n) {
            ui.label(format!(
                "Длина {:.4} мм · замеров {} · пропущено {} · нет данных {}",
                d.length_mm, d.samples, d.skipped, d.unmeasured
            ));
            for (name, value, unit, point) in [
                ("Зазор", d.gap_mm, "мм", d.gap_at),
                ("Нормали", d.normal_angle_deg, "°", d.normal_angle_at),
                (
                    "Скачок кривизны",
                    d.curvature_jump_per_mm,
                    "1/мм",
                    d.curvature_jump_at,
                ),
            ] {
                ui.label(format!("{name} · {value:.6} {unit}"));
                ui.small(format!(
                    "X {:.4}   Y {:.4}   Z {:.4} мм",
                    point[0], point[1], point[2]
                ));
            }
        }
    }
}

pub(super) struct Options {
    samples: usize,
    gap: f64,
    angle: f64,
    jump: f64,
    active: bool,
    pub(super) focus: Option<usize>,
    problems: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            samples: 33,
            gap: 0.001,
            angle: 1.,
            jump: 0.01,
            active: false,
            focus: None,
            problems: false,
        }
    }
}
impl Options {
    pub(super) fn controls(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.active, "Только выбранное тело");
        ui.add(
            DragValue::new(&mut self.samples)
                .range(3..=257)
                .prefix("Замеров на ребро  "),
        );
        for (name, value, speed, max) in [
            ("Зазор, мм  ", &mut self.gap, 0.0001, 1e3),
            ("Угол, °  ", &mut self.angle, 0.1, 180.),
            ("Кривизна, 1/мм  ", &mut self.jump, 0.001, 1e3),
        ] {
            ui.add(
                DragValue::new(value)
                    .speed(speed)
                    .range(0.0..=max)
                    .prefix(name)
                    .max_decimals(8),
            );
        }
    }
    pub(super) fn compute(&self, e: &Editor, mut d: Document) -> Result<Active> {
        if self.active {
            let i = e
                .doc
                .selected
                .filter(|i| e.in_scene(*i))
                .ok_or("Выберите видимое тело")?;
            d.parts
                .retain(|p| p.spec.model_id == e.doc.parts[i].spec.model_id);
        }
        let mut session = workbench::session(&d)?;
        let params = json!({"samples":self.samples,"gap_tolerance_mm":self.gap,
            "angle_tolerance_deg":self.angle,"curvature_tolerance_per_mm":self.jump});
        session.execute("inspect.continuity", &params)?;
        let mut seams = vec![];
        let mut count = 0usize;
        for (seam, detail) in session.continuity.iter().zip(session.continuity_details()) {
            count += seam.points.len();
            if count > 200_000 {
                return Err("Уменьшите число замеров или выберите одно тело".into());
            }
            let path = seam
                .points
                .iter()
                .map(|p| [p.x as f32, p.y as f32, p.z as f32])
                .collect::<Vec<_>>();
            if path.iter().flatten().any(|v| !v.is_finite()) {
                return Err("Нет координат стыка".into());
            }
            seams.push(Seam {
                detail,
                order: seam
                    .order
                    .map_or_else(|| "Разрыв".to_owned(), |o| format!("{o:?}")),
                path,
            });
        }
        if seams.is_empty() {
            return Err("Не найдено общих рёбер двух граней".into());
        }
        seams.sort_by_key(|s| std::cmp::Reverse(s.detail.verdict));
        let report = format!(
            "Стыков {} · замеров на ребро {}\nДопуски · {} мм · {}° · {} 1/мм",
            seams.len(),
            self.samples,
            self.gap,
            self.angle,
            self.jump
        );
        Ok(Active {
            index: 10,
            revision: e.doc.revision,
            ids: ids(e),
            layers: BTreeMap::new(),
            lines: None,
            report,
            seams,
        })
    }
    pub(super) fn results(&mut self, ui: &mut Ui, seams: &[Seam]) {
        if seams.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for v in [Gap, Sharp, CurvatureJump, Smooth] {
                let n = seams.iter().filter(|s| s.detail.verdict == v).count();
                ui.colored_label(color(v), format!("{} · {n}", verdict(v)));
            }
        });
        if ui
            .checkbox(&mut self.problems, "Скрыть плавные стыки в списке")
            .changed()
        {
            self.focus = None;
        }
        ui.small("Нажмите на ребро для подсветки и координат экстремумов.");
        for (i, s) in seams.iter().enumerate() {
            if self.problems && s.detail.verdict == Smooth {
                continue;
            }
            s.row(ui, i, &mut self.focus);
        }
    }
}

impl Panel {
    pub(super) fn sync_effects(&mut self, e: &mut Editor) {
        let stale = |a: &Active| a.revision != e.doc.revision || a.ids != ids(e);
        if self.applied.as_ref().is_some_and(stale) || self.net.as_ref().is_some_and(stale) {
            self.stop(e);
            self.net = None;
            self.error = "Состав модели изменился. Повторите анализ".into();
        }
        for (id, on) in [
            (Slot::Section, e.camera.section.is_some()),
            (Slot::Isolate, e.solo),
            (Slot::SurfaceAnalysis, self.applied.is_some()),
            (Slot::ControlNet, self.net.is_some()),
        ] {
            if !on {
                self.effects.retain(|k| *k != id);
            } else if !self.effects.contains(&id) {
                self.effects.push(id);
            }
        }
    }
    pub(in crate::editor::viewport) fn status(&mut self, ui: &mut Ui, e: &mut Editor) {
        self.sync_effects(e);
        ui.separator();
        if self.effects.is_empty() {
            ui.weak("Нет активных эффектов");
        }
        for slot in self.effects.clone() {
            let (label, details) = match slot {
                Slot::Section => {
                    let (axis, t, rev) = e.camera.section.unwrap();
                    (
                        "Разрез",
                        format!(
                            "{} · {:.2} % · {}",
                            ["X", "Y", "Z"][axis],
                            100. * t,
                            if rev { "обратно" } else { "прямо" }
                        ),
                    )
                }
                Slot::Isolate => (
                    "Изоляция",
                    e.doc.selected.map_or_else(String::new, |i| e.doc.name(i)),
                ),
                _ => {
                    let a = if slot == Slot::ControlNet {
                        self.net.as_ref()
                    } else {
                        self.applied.as_ref()
                    }
                    .unwrap();
                    (MODES[a.index].1, a.report.clone())
                }
            };
            ui.horizontal_wrapped(|ui| {
                if ui
                    .small_button("×")
                    .on_hover_text("Отключить эффект")
                    .clicked()
                {
                    match slot {
                        Slot::Section => e.camera.section = None,
                        Slot::Isolate => e.solo = false,
                        Slot::ControlNet => self.net = None,
                        _ => self.stop(e),
                    }
                    e.texture = None;
                    ui.close_menu();
                }
                if matches!(slot, Slot::SurfaceAnalysis | Slot::ControlNet) {
                    if ui
                        .button(label)
                        .on_hover_text("Подробности анализа")
                        .clicked()
                    {
                        if let Some(a) = if slot == Slot::ControlNet {
                            &self.net
                        } else {
                            &self.applied
                        } {
                            self.index = a.index;
                            self.open = true;
                        }
                        ui.close_menu();
                    }
                } else {
                    ui.strong(label);
                }
            });
            ui.label(details);
        }
        self.sync_effects(e);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn scene(name: &str) -> Result<Editor> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path(&format!("view3d-{name}.sldrcad")))?;
        Ok(e)
    }

    #[test]
    fn seam_diagnostics_follow_visible_selection_and_limits() -> Result<()> {
        let mut e = scene("mates-result")?;
        let original = e.doc.bytes()?;
        let mut p = Panel {
            index: 10,
            ..Default::default()
        };
        let a = p.compute(&e)?;
        assert_eq!(a.seams.len(), 24);
        assert!(a.seams.iter().all(|s| s.detail.verdict == Sharp
            && s.detail.samples > 0
            && (s.detail.normal_angle_deg - 90.).abs() < 1e-5
            && s.detail.gap_mm < 1e-5
            && s.path.len() >= 2));
        p.options.active = true;
        for n in [3, 257] {
            p.options.samples = n;
            let single = p.compute(&e)?;
            assert_eq!(single.seams.len(), 12);
        }
        for n in [2, 258] {
            p.options.samples = n;
            assert!(p.compute(&e).is_err());
        }
        assert!(original == e.doc.bytes()?);
        e.doc.hidden.push(e.doc.selected.unwrap());
        p.options.samples = 33;
        assert!(p.compute(&e).is_err());
        p.options.active = false;
        assert_eq!(p.compute(&e)?.seams.len(), 12);
        Ok(())
    }

    #[test]
    fn separate_net_and_analysis_keep_status_order_and_expire_together() -> Result<()> {
        let mut e = scene("loft-result")?;
        let r = Rect::from_min_size(Pos2::ZERO, vec2(740., 550.));
        let h = e.hits_at(r, r.center())?[0];
        e.select_hit(h);
        let before = e.doc.bytes()?;
        let mut p = Panel {
            index: 9,
            ..Default::default()
        };
        p.net = Some(p.compute(&e)?);
        p.sync_effects(&mut e);
        e.camera.section = Some((1, 0.5, false));
        p.sync_effects(&mut e);
        for index in [0, 1, 7, 8] {
            p.index = index;
            p.applied = Some(p.compute(&e)?);
            p.sync_effects(&mut e);
            assert_eq!(
                p.effects,
                [Slot::ControlNet, Slot::Section, Slot::SurfaceAnalysis]
            );
        }
        e.camera.section = None;
        p.sync_effects(&mut e);
        assert_eq!(p.effects, [Slot::ControlNet, Slot::SurfaceAnalysis]);
        assert!(before == e.doc.bytes()?);
        e.doc.revision += 1;
        p.sync_effects(&mut e);
        assert!(p.net.is_none() && p.applied.is_none() && p.effects.is_empty());
        Ok(())
    }
}
