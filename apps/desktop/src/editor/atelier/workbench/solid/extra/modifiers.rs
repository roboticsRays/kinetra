use super::*;
use crate::editor::{
    modify::{add, screen},
    settings,
};

pub(super) fn accepts(k: &str) -> bool {
    matches!(
        k,
        "array" | "radial" | "pattern.path" | "volumetric" | "delete" | "exclude" | "library" | "material" | "simplify" | "arrange"
    )
}
impl Editor {
    pub(in crate::editor) fn lattice_source(&self, i: usize) -> bool {
        self.sk_ui
            .solid
            .extra
            .as_ref()
            .is_some_and(|f| f.key == "volumetric" && f.lattice.source(i))
    }
    pub(in crate::editor) fn lattice_preview(&self, i: usize) -> Option<Rc<Mesh>> {
        let form = self
            .sk_ui
            .solid
            .extra
            .as_ref()
            .filter(|f| f.key == "volumetric")?;
        form.lattice.visible(i)
    }
    pub(in crate::editor) fn lattice_replacing(&self, id: u64) -> bool {
        self.sk_ui
            .solid
            .extra
            .as_ref()
            .is_some_and(|f| f.key == "volumetric" && f.lattice.replacing(id))
    }
    pub(in crate::editor) fn body_command(&self) -> bool {
        self.sk_ui
            .solid
            .extra
            .as_ref()
            .is_some_and(|f| accepts(f.key))
    }
    pub(in crate::editor) fn cancel_body_command(&mut self){
        if let Some(f)=self.sk_ui.solid.extra.take(){
            f.pattern.restore_view(self);
        }
    }
    pub(in crate::editor) fn arranging(&self) -> bool {
        self.sk_ui
            .solid
            .extra
            .as_ref()
            .is_some_and(|f| f.dimension.dragging() || f.pattern.dragging())
    }
    pub(in crate::editor) fn body_command_panel(&mut self, ui: &mut Ui) {
        let Some(mut f) = self.sk_ui.solid.extra.take() else {
            return;
        };
        let key = f.key;
        if key == "volumetric" {
            if f.lattice.panel(self, ui) {
                self.sk_ui.solid.extra = Some(f);
            } else {
                self.texture = None;
            }
            return;
        }
        let (_, glyph, title) = rows()
            .find(|row| row.0.strip_prefix('%') == Some(key))
            .unwrap_or(&("", "Boxes", "Тела"));
        let glyph = match key {
            "library" => "Boxes",
            "material" => "Box",
            "delete" => "Trash2",
            "exclude" => "EyeOff",
            "arrange" => "Move",
            _ => glyph,
        };
        let alert = !f.error.is_empty() || f.pattern_invalid(self);
        let mut panel = settings::Form::begin(ui, glyph, title, alert);
        if panel.reset {
            f.pattern.restore_view(self);
            if let Some(id) = f.pattern.edit {
                if let Err(err) = self.edit_pattern(id) { self.message=err.to_string(); }
                return;
            }
            self.clear_model_selection();
            self.extra_action(key);
            return;
        }
        if f.is_pattern() {
            if f.pattern_panel(self, ui, panel) {
                self.sk_ui.solid.extra = Some(f);
            }
            return;
        }
        let mut ids = self.selected_bodies();
        let mut enabled = true;
        panel.body(ui, ("modify-bodies", key), |ui| {
            if !matches!(key,"simplify"|"library") {
                ui.horizontal(|ui| {
                    ui.strong(format!("Выбрано тел · {}", ids.len()));
                    if ui.small_button("Все").clicked() {
                        ids = (0..self.doc.parts.len())
                            .filter(|&i| self.in_scene(i))
                            .collect();
                    }
                    if ui.small_button("Снять выбор").clicked() {
                        ids.clear();
                    }
                });
                ui.small("Щёлкните по телу или его названию, чтобы добавить или убрать его.");
                ScrollArea::vertical()
                    .id_salt("body-list")
                    .max_height(202.)
                    .show(ui, |ui| {
                        for i in 0..self.doc.parts.len() {
                            if !self.in_scene(i) {
                                continue;
                            }
                            let mut on = ids.contains(&i);
                            if ui
                                .push_id(i, |ui| ui.checkbox(&mut on, self.doc.name(i)))
                                .inner
                                .changed()
                            {
                                if on {
                                    ids.push(i);
                                } else {
                                    ids.retain(|&j| j != i);
                                }
                            }
                        }
                    });
                if ids != self.selected_bodies() {
                    self.pick_group(ids.clone());
                    f.error.clear();
                }
                enabled = !ids.is_empty();
                ui.separator();
            }
            match key {
                "arrange" => {
                    enabled = ids.len() >= 2;
                    ui.label("Расположить по порядку выбора от начала координат.");
                    settings::field(ui, "Вдоль оси", |ui| {
                        for (j, s) in ["X", "Y", "Z"].iter().enumerate() {
                            ui.selectable_value(&mut f.axis, j, *s);
                        }
                    });
                    settings::field(ui, "Зазор", |ui| {
                        settings::measure(ui, ui.max_rect(), &mut f.v[0], true, "мм", 1., 0. ..=1e6)
                    });
                    if !enabled {
                        ui.colored_label(ui.colors().accent, "Выберите минимум два компонента");
                    }
                }
                "library" => f.library_fields(ui,&self.doc),
                "material" => f.material_fields(ui,&self.doc,&ids),
                "simplify" => {
                    ui.label("Скрыть тела, объём которых меньше порога.");
                    measure(ui, "Объём, мм³", &mut f.v[0]);
                    ui.small("Щёлкните по телу, чтобы задать порог по его объёму.");
                    let mut visible = 0;
                    let mut count = 0;
                    for (i, part) in self.doc.parts.iter().enumerate() {
                        if self.doc.hidden.contains(&i) {
                            continue;
                        }
                        visible += 1;
                        if part.volume < f.v[0] {
                            count += 1;
                        }
                    }
                    ui.label(format!("Будет скрыто · {count} из {visible}"));
                    enabled = count > 0 && count < visible;
                    if count == visible {
                        ui.colored_label(ui.colors().accent, "Оставьте хотя бы одно видимое тело.");
                    }
                }
                "delete" => {
                    ui.colored_label(
                        ui.colors().warning,
                        "Выбранные тела и их история построения будут удалены из документа.",
                    );
                }
                _ => {
                    ui.label("Тела будут исключены из состава модели. Для возврата нажмите правой кнопкой на шаге исключения в истории.");
                }
            }
        });
        panel.finish(ui, enabled, &f.error);
        if panel.cancel {
            return;
        }
        if enabled && panel.apply {
            match f.run(self) {
                Ok(()) => return,
                Err(err) => f.error = err.to_string(),
            }
        }
        self.sk_ui.solid.extra = Some(f);
    }
    pub(in crate::editor) fn body_command_overlay(
        &mut self,
        ui: &mut Ui,
        res: &Response,
        p: &Painter,
        fit: bool,
    ) -> bool {
        if !self.body_command() {
            return false;
        }
        if self
            .sk_ui
            .solid
            .extra
            .as_ref()
            .is_some_and(|f| f.key == "library")
        {
            return true;
        }
        let r = res.rect;
        let Some(proj) = self.scene_projection(r) else {
            return true;
        };
        let mut f = self.sk_ui.solid.extra.take().unwrap();
        if f.key == "volumetric" {
            f.lattice.overlay(self, ui, res, p, fit, &mut f.dimension);
            self.sk_ui.solid.extra = Some(f);
            return true;
        }
        if f.is_pattern() {
            f.pattern_overlay(self, ui, res, p, fit, proj);
            self.sk_ui.solid.extra = Some(f);
            return true;
        }
        let mut ids = self.selected_bodies();
        let xy = |q| screen(q, proj, r);
        let mut captured = false;
        if f.key == "arrange" && ids.len() > 1 {
            let mut cursor = 0.;
            let mut start = None;
            let mut axis = [0.; 3];
            axis[f.axis] = 1.;
            for &i in &ids {
                let Some((lo, hi)) = self.doc.parts[i].world_box() else {
                    continue;
                };
                let d = add(hi, lo, -1.);
                let o = axis.map(|x| x * cursor);
                for mask in 0..8 {
                    let a = std::array::from_fn(|j| {
                        o[j] + if mask & (1 << j) != 0 { d[j] } else { 0. }
                    });
                    for j in 0..3 {
                        if mask & (1 << j) == 0 {
                            let mut b = a;
                            b[j] += d[j];
                            p.line_segment([xy(a), xy(b)], Stroke::new(1.4, ui.colors().accent));
                        }
                    }
                }
                cursor += d[f.axis] + f.v[0];
                if start.is_none() {
                    let mut q = d.map(|x| x * 0.5);
                    q[f.axis] = cursor;
                    start = Some(q);
                }
            }
            if let Some(q) = start {
                captured = f.dimension.show(
                    ui,
                    res,
                    xy(q),
                    xy(add(q, axis, 1.)) - xy(q),
                    &mut f.v[0],
                    "мм",
                    0. ..=1e6,
                );
            }
        }
        if !fit
            && !captured
            && let Some(q) = res.hover_pos()
            && let Ok(v) = self.hits_at(r, q)
            && let Some(h) = v.first()
        {
            self.preview_hit(res, *h);
            if res.clicked() {
                if f.key == "simplify" {
                    f.v[0] = self.doc.parts[h.body].volume + 1e-6;
                } else {
                    if ids.contains(&h.body) {
                        ids.retain(|&i| i != h.body);
                    } else {
                        ids.push(h.body);
                    }
                    self.pick_group(ids);
                }
                f.error.clear();
                ui.ctx().request_repaint();
            }
        }
        self.sk_ui.solid.extra = Some(f);
        true
    }
}
