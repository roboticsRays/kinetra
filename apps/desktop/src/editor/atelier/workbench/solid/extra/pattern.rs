use super::*;

/// Each instance shares the same transform across all selected sources.
#[derive(Clone, Copy)]
pub(super) struct Pattern {
    axes: [usize; 2],
    extent: bool,
}
impl Pattern {
    pub(super) fn new(radial: bool) -> Self {
        Self {
            axes: if radial { [2, 0] } else { [0, 1] },
            extent: false,
        }
    }
    fn axis(&mut self, ui: &mut Ui, index: usize, title: &str) {
        ui.horizontal(|ui| {
            ui.label(title);
            for (i, s) in ["X", "Y", "Z"].into_iter().enumerate() {
                if ui.selectable_label(self.axes[index] == i, s).clicked() {
                    if self.axes[1 - index] == i {
                        self.axes.swap(0, 1);
                    }
                    self.axes[index] = i;
                }
            }
        });
    }
}
impl Form {
    pub(super) fn pattern_panel(&mut self, ui: &mut Ui, e: &Editor) {
        let n = e.selected_bodies().len();
        ui.label(format!("Выбрано тел · {n}"))
            .on_hover_text("Для выбора нескольких тел удерживайте Ctrl");
        ui.add(
            DragValue::new(&mut self.count)
                .range(2..=100)
                .prefix("Количество  "),
        );
        let labels = ["X", "Y", "Z"];
        if self.key == "radial" {
            self.pattern.axis(ui, 0, "Ось вращения");
            let axis = self.pattern.axes[0];
            let u = (axis + 1) % 3;
            let v = (axis + 2) % 3;
            measure(ui, "Угол, °", &mut self.v[0]);
            measure(ui, &format!("Центр {}", labels[u]), &mut self.v[1]);
            measure(ui, &format!("Центр {}", labels[v]), &mut self.v[2]);
            if let Some(hit) = e.current_hit()
                && ui.button("Через выбранную точку").clicked()
            {
                self.v[1] = hit.point[u];
                self.v[2] = hit.point[v];
            }
        } else {
            ui.add(
                DragValue::new(&mut self.count_y)
                    .range(1..=100)
                    .prefix("Рядов  "),
            );
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.pattern.extent, false, "Шаг");
                ui.selectable_value(&mut self.pattern.extent, true, "Общая длина");
            });
            for i in 0..2 {
                ui.push_id(i, |ui| {
                    self.pattern
                        .axis(ui, i, ["Направление 1", "Направление 2"][i]);
                    let word = if self.pattern.extent {
                        "Длина"
                    } else {
                        "Шаг"
                    };
                    ui.add_enabled_ui(i == 0 || self.count_y > 1, |ui| {
                        measure(
                            ui,
                            &format!("{word} {}, мм", labels[self.pattern.axes[i]]),
                            &mut self.v[i],
                        );
                    });
                });
            }
        }
        let copies = (self.count * self.count_y - 1) * n;
        if e.doc.parts.len() + e.doc.deferred.len() + copies > 100 {
            ui.colored_label(
                Color32::RED,
                "Слишком много тел. Уменьшите количество экземпляров.",
            );
        } else {
            ui.label(format!("Новых тел · {copies}"));
        }
    }

    pub(super) fn make_pattern(&self, doc: &mut Document, ids: &[usize]) -> Result<()> {
        if ids.is_empty() {
            return Err("Выберите одно или несколько тел".into());
        }
        let single = self.key == "copy";
        let sources = if single { &ids[..1] } else { ids };
        let count = if single { 2 } else { self.count * self.count_y };
        if doc.parts.len() + doc.deferred.len() + (count - 1) * sources.len() > 100 {
            return Err("В документе допускается до 100 тел".into());
        }
        let [a, b, c, _] = self.v;
        let [first, second] = self.pattern.axes;
        if self.key == "radial" && (a.abs() < 1e-8 || a.abs() > 360.) {
            return Err("Задайте ненулевой угол в пределах одного оборота".into());
        }
        if self.key == "array" && (a.abs() < 1e-8 || self.count_y > 1 && b.abs() < 1e-8) {
            return Err("Укажите ненулевое расстояние между экземплярами".into());
        }
        for k in 1..count {
            for &i in sources {
                let mut spec = doc.parts[i].spec.clone();
                let id = doc.next_id();
                spec.remap_owner(id);
                spec.model_id = id;
                let comp = &mut spec.component;
                comp.name = format!("{} · {}", doc.name(i), k + 1);
                comp.source = None;
                comp.fixed = false;
                if !single {
                    comp.mates.clear();
                }
                if self.key == "radial" {
                    let mut axis = [0.; 3];
                    axis[first] = 1.;
                    let mut origin = [0.; 3];
                    origin[(first + 1) % 3] = b;
                    origin[(first + 2) % 3] = c;
                    let div = if a.abs() == 360. { count } else { count - 1 };
                    comp.pose
                        .rotate(axis, a.to_radians() * k as f64 / div as f64, origin);
                } else {
                    let mut delta = [a, b, c];
                    if !single {
                        let step = |v: f64, n: usize| {
                            if self.pattern.extent {
                                v / (n - 1).max(1) as f64
                            } else {
                                v
                            }
                        };
                        delta = [0.; 3];
                        delta[first] = step(a, self.count) * (k % self.count) as f64;
                        delta[second] = step(b, self.count_y) * (k / self.count) as f64;
                    }
                    for j in 0..3 {
                        comp.pose.t[j] += delta[j];
                    }
                }
                doc.parts.push(Rc::new(spec.make()?));
                doc.selected = Some(doc.parts.len() - 1);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rectangular_extent_keeps_the_selected_group_and_one_undo() -> Result<()> {
        let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
        e.draft = None;
        e.doc = Document::default();
        for key in ["new", "copy"] {
            e.solid_action(key);
            e.sk_ui.solid.extra.take().unwrap().run(&mut e)?;
        }
        e.pick_group(vec![0, 1]);
        e.solid_action("array");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.pattern.axes = [2, 0];
        f.pattern.extent = true;
        f.v = [100., 15., 0., 0.];
        f.count = 3;
        f.count_y = 2;
        f.run(&mut e)?;
        assert_eq!(e.doc.parts.len(), 12);
        for i in 0..2 {
            let base = e.doc.parts[i].spec.component.pose.t;
            let mid = e.doc.parts[i + 2].spec.component.pose.t;
            let last = e.doc.parts[i + 10].spec.component.pose.t;
            assert_eq!(mid[2] - base[2], 50.);
            assert_eq!(last[2] - base[2], 100.);
            assert_eq!(last[0] - base[0], 15.);
        }
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 2);
        Ok(())
    }
}
