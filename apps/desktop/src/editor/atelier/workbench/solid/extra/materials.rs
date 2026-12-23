use super::*;
use crate::editor::settings;

pub(super) struct Selection {
    preset: usize,
    entry: Option<String>,
    rgb: [u8; 3],
    remove: bool,
}
impl Default for Selection {
    fn default() -> Self {
        Self {
            preset: 0,
            entry: None,
            rgb: MATERIALS[0].2,
            remove: false,
        }
    }
}
impl Selection {
    pub(super) fn resolve<'a>(&'a self, d: &'a Document) -> (&'a str, f64, [u8; 3]) {
        if let Some(name) = &self.entry
            && let Some(&(rho, rgb)) = d.views.material_library.get(name)
        {
            (name, rho, rgb)
        } else {
            MATERIALS[self.preset]
        }
    }
}
impl Form {
    fn material_picker(&mut self, ui: &mut Ui, d: &Document) {
        let s = &mut self.material;
        let library = self.key == "library";
        settings::field(
            ui,
            if library {
                "Образец"
            } else {
                "Материал"
            },
            |ui| {
                ComboBox::from_id_salt("physical")
                    .width(ui.available_width())
                    .selected_text(s.resolve(d).0)
                    .show_ui(ui, |ui| {
                        if !d.views.material_library.is_empty() {
                            ui.small("В документе");
                        }
                        for (name, (rho, rgb)) in &d.views.material_library {
                            if ui
                                .selectable_label(s.entry.as_ref() == Some(name), name)
                                .clicked()
                            {
                                s.entry = Some(name.clone());
                                s.rgb = *rgb;
                                s.remove = false;
                                self.v[0] = *rho;
                                if library {
                                    self.text = name.clone();
                                }
                                self.error.clear();
                            }
                        }
                        if !d.views.material_library.is_empty() {
                            ui.separator();
                            ui.small("Стандартные");
                        }
                        for (i, (name, rho, rgb)) in MATERIALS.iter().enumerate() {
                            if ui
                                .selectable_label(s.entry.is_none() && s.preset == i, *name)
                                .clicked()
                            {
                                s.entry = None;
                                s.preset = i;
                                s.rgb = *rgb;
                                s.remove = false;
                                self.v[0] = *rho;
                                if library {
                                    self.text = format!("{name} · копия");
                                }
                                self.error.clear();
                            }
                        }
                    });
            },
        );
    }
    pub(super) fn material_fields(&mut self, ui: &mut Ui, d: &Document, ids: &[usize]) {
        self.material_picker(ui, d);
        if self.material.entry.is_some() {
            ui.label(format!("Плотность · {} кг/м³", self.v[0]));
        } else {
            measure(ui, "Плотность, кг/м³", &mut self.v[0]);
        }
        let volume: f64 = ids.iter().map(|&i| d.parts[i].volume).sum();
        if !ids.is_empty() {
            ui.label(format!(
                "Масса после назначения · {:.3} г",
                volume * self.v[0] * 1e-6
            ));
        }
        for &i in ids {
            if let Some((name, rho)) = d.views.materials.get(&d.parts[i].spec.model_id) {
                ui.small(format!("{} · {name} · {rho} кг/м³", d.name(i)));
            }
        }
    }
    pub(super) fn library_fields(&mut self, ui: &mut Ui, d: &Document) {
        ui.strong("Материалы документа");
        ui.small(
            "Выберите стандартный образец для копирования или материал документа для изменения.",
        );
        self.material_picker(ui, d);
        let s = &mut self.material;
        if let Some(old) = s.entry.clone() {
            let count = d
                .parts
                .iter()
                .filter(|p| {
                    d.views
                        .materials
                        .get(&p.spec.model_id)
                        .is_some_and(|(n, _)| *n == old)
                })
                .count();
            ui.label(format!("Затронуто тел · {count}"));
            if ui.button("Создать копию").clicked() {
                self.text.push_str(" · копия");
                s.entry = None;
                s.remove = false;
                s.preset = MATERIALS.len() - 1;
            } else if count == 0 {
                ui.checkbox(&mut s.remove, "Удалить из библиотеки");
            }
        }
        if s.remove {
            return;
        }
        ui.separator();
        ui.label("Название");
        ui.text_edit_singleline(&mut self.text);
        measure(ui, "Плотность, кг/м³", &mut self.v[0]);
        ui.horizontal(|ui| {
            ui.label("Цвет");
            ui.color_edit_button_srgb(&mut s.rgb);
        });
        ui.small("Назначить материал телам можно в команде «Физический материал».");
    }
    pub(super) fn save_material(&self, d: &mut Document) -> Result<()> {
        let s = &self.material;
        let name = self.text.trim();
        let rho = self.v[0];
        let affected = d
            .views
            .materials
            .iter()
            .filter_map(|(&id, (n, _))| (s.entry.as_ref() == Some(n)).then_some(id))
            .collect::<Vec<_>>();
        let lib = &mut d.views.material_library;
        if s.remove {
            if !affected.is_empty() {
                return Err("Сначала замените материал на всех телах".into());
            }
            lib.remove(s.entry.as_ref().ok_or("Выберите материал документа")?);
            return Ok(());
        }
        if name.is_empty()
            || name.len() > 120
            || name.chars().any(char::is_control)
            || !(0.01..=50000.).contains(&rho)
        {
            return Err("Введите название и плотность от 0,01 до 50 000 кг/м³".into());
        }
        if MATERIALS.iter().any(|v| v.0 == name)
            || lib.contains_key(name) && s.entry.as_deref() != Some(name)
        {
            return Err("Материал с таким названием уже существует".into());
        }
        if let Some(old) = &s.entry {
            lib.remove(old);
        }
        if lib.len() >= 100 {
            return Err("В документе уже 100 материалов".into());
        }
        lib.insert(name.to_owned(), (rho, s.rgb));
        for id in affected {
            d.views.materials.insert(id, (name.to_owned(), rho));
            d.solid_finish(id, s.rgb);
        }
        Ok(())
    }
}
