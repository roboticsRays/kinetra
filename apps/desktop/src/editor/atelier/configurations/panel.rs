use super::*;
use egui::{ComboBox, DragValue, RichText, ScrollArea, TextEdit};

impl Editor {
    pub(in crate::editor) fn open_configuration(&mut self, command: &str, body: Option<u64>) {
        self.parameter_panel = None;
        if let Some(p) = self
            .config_panel
            .as_mut()
            .filter(|p| p.revision == self.doc.revision)
        {
            if let Some(body) = body {
                p.body = Some(body);
            }
            p.tab = if command == "variants" {
                Tab::Variants
            } else {
                Tab::Table
            };
            if command == "new_config"
                && let Err(e) = p.add(&self.doc.variables)
            {
                p.report = e.to_string();
            }
            return;
        }
        match ConfigPanel::begin(&self.doc, command) {
            Ok(mut p) => {
                if body.is_some() {
                    p.body = body;
                }
                self.config_panel = Some(p);
            }
            Err(err) => self.message = err.to_string(),
        }
    }

    pub(in crate::editor) fn configuration_switch(&mut self, ui: &mut Ui) {
        let Some(t) = self
            .doc
            .views
            .configs
            .as_ref()
            .filter(|t| !t.rows.is_empty())
        else {
            return;
        };
        let mut switch = None;
        let mut table = false;
        ui.add_space(5.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ComboBox::from_id_salt("browser_config")
                .width((ui.available_width() - 42.).max(60.))
                .truncate()
                .selected_text(t.active.as_deref().unwrap_or("Выбрать исполнение"))
                .show_ui(ui, |ui| {
                    for r in &t.rows {
                        if ui
                            .selectable_label(t.active.as_ref() == Some(&r.name), &r.name)
                            .clicked()
                        {
                            switch = Some(r.name.clone());
                        }
                    }
                })
                .response
                .on_hover_text("Активная конфигурация");
            table = ui
                .button("…")
                .on_hover_text("Таблица конфигураций")
                .clicked();
        });
        ui.add_space(5.);
        if table {
            self.open_configuration("config", None);
        } else if let Some(name) = switch {
            if self.config_panel.is_some() {
                self.message = "Сохраните или закройте открытую таблицу перед переключением".into();
                return;
            }
            match self
                .doc
                .resolve_configuration(t, &name)
                .and_then(|next| self.commit_configuration(next))
            {
                Ok(()) => self.message = format!("Активна конфигурация «{name}»"),
                Err(e) => self.message = e.to_string(),
            }
        }
    }

    pub(super) fn commit_configuration(&mut self, doc: Document) -> Result<()> {
        let previous = self.next_revision;
        self.change(doc);
        if self.next_revision == previous {
            return Err(self.message.clone().into());
        }
        Ok(())
    }

    pub(in crate::editor) fn config_window(&mut self, ctx: &Context) {
        let Some(mut panel) = self.config_panel.take() else {
            return;
        };
        if self.draft.is_some() || self.doc.revision != panel.revision {
            return;
        }
        let mut open = true;
        let mut action = None;
        let screen = ctx.screen_rect();
        let width = (screen.width() - 48.).clamp(280., 770.);
        let top = (screen.height() * 0.19).clamp(58., 190.);
        let height = (screen.height() - top - 92.).max(165.);
        let title = "Таблица конфигураций";
        let window = if panel.move_panel {
            Window::new(title)
        } else {
            project::history_window(ctx, title)
        };
        window
            .default_pos(pos2((screen.right() - width - 40.).max(8.), top))
            .open(&mut open)
            .default_size(vec2(width, height))
            .resizable(false)
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([true, true])
                    .show(ui, |ui| {
                        ui.set_width(width);
                        action = panel.ui(ui, &self.doc);
                    });
            });
        if let Some(action) = action {
            match panel.perform(action, self, ctx) {
                Ok(done) => open &= !done,
                Err(err) => panel.report = err.to_string(),
            }
        }
        if open {
            self.config_panel = Some(panel);
        }
    }
}

fn field(ui: &mut Ui, value: &mut String, width: f32) -> Response {
    ui.add_sized([width, 25.], TextEdit::singleline(value).clip_text(true))
}

fn cell(ui: &mut Ui, doc: &Document, v: &mut Cell, dim: bool) -> bool {
    match v {
        Cell::Text(text) => field(ui, text, if dim { 100. } else { 138. }).changed(),
        Cell::Flag(on) => ui.checkbox(on, "").changed(),
        Cell::Stock(m) => {
            let old = m.clone();
            ComboBox::from_id_salt("material")
                .width(124.)
                .truncate()
                .selected_text(m.as_ref().map_or("Не задан", |v| v.0.as_str()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(m, None, "Не задан");
                    for (name, (rho, _)) in &doc.views.material_library {
                        ui.selectable_value(m, Some((name.clone(), *rho)), name);
                    }
                    for (name, rho, _) in workbench::MATERIALS {
                        ui.selectable_value(m, Some((name.into(), rho)), name);
                    }
                });
            old != *m
        }
        Cell::Look(look) => {
            let old = look.clone();
            ui.horizontal(|ui| {
                let mut rgba = look.as_ref().map_or([177, 192, 214, 255], |v| v.1);
                if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                    *look = Some(("Окраска".into(), rgba));
                }
                if ui
                    .add_enabled(look.is_some(), Button::new("×"))
                    .on_hover_text("Снять окраску")
                    .clicked()
                {
                    *look = None;
                }
            });
            old != *look
        }
    }
}

impl ConfigPanel {
    fn choose(&mut self, ui: &mut Ui, doc: &Document) {
        let mut picked = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_width((ui.available_width() - 1.).max(160.));
            if !doc.variables.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Параметры документа");
                    for v in &doc.variables {
                        let mut checked =
                            self.table.columns.contains(&Column::Param(v.name.clone()));
                        if ui
                            .checkbox(&mut checked, format!("{} · {}", v.name, v.unit))
                            .on_hover_text(&v.expression)
                            .changed()
                        {
                            self.toggle(v);
                        }
                    }
                });
                ui.separator();
            }
            if doc.parts.is_empty() && doc.variables.is_empty() {
                ui.label(
                    "Создайте тело или добавьте параметр через «Правка → Параметры документа».",
                );
            }
            if let Some(i) = doc
                .parts
                .iter()
                .position(|p| Some(p.spec.model_id) == self.body)
            {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Тело");
                    ComboBox::from_id_salt("source_body")
                        .width(220.)
                        .truncate()
                        .selected_text(doc.name(i))
                        .show_ui(ui, |ui| {
                            for (i, p) in doc.parts.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.body,
                                    Some(p.spec.model_id),
                                    doc.name(i),
                                );
                            }
                        });
                    ui.weak("Отметьте столбцы для таблицы");
                });
                let choices = Aspect::choices(&doc.parts[i].spec);
                ScrollArea::vertical()
                    .id_salt("object_aspects")
                    .max_height(122.)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for col in choices {
                                let mut on = self.aspects.columns.contains(&col);
                                let label = if col.stage == 0 {
                                    col.title().to_string()
                                } else {
                                    format!("{} · #{}", col.title(), col.stage)
                                };
                                if ui
                                    .checkbox(&mut on, label)
                                    .on_hover_text(col.source(doc))
                                    .changed()
                                {
                                    picked = Some(col);
                                }
                            }
                        });
                    });
            }
        });
        if let Some(c) = picked
            && let Err(e) = self.toggle_aspect(doc, c)
        {
            self.report = e.to_string();
        }
    }

    fn series_ui(&mut self, ui: &mut Ui, action: &mut Option<Action>) {
        let fields = self
            .table
            .columns
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                if let Column::Param(n) = c {
                    Some((i, n.clone()))
                } else {
                    None
                }
            })
            .chain(
                self.aspects
                    .columns
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.size())
                    .map(|(i, c)| {
                        (
                            i + self.table.columns.len(),
                            format!("{} · Т{} / #{}", c.title(), c.body, c.stage),
                        )
                    }),
            )
            .collect::<Vec<_>>();
        let Some((_, first)) = fields.first() else {
            return;
        };
        if !fields.iter().any(|(i, _)| *i == self.series_col) {
            self.series_col = fields[0].0;
        }
        ui.horizontal_wrapped(|ui|{
            ui.strong("Серия");
            ComboBox::from_id_salt("dimension_series").width(142.).truncate().selected_text(fields.iter().find(|v|v.0==self.series_col).map_or(first,|v|&v.1))
                .show_ui(ui,|ui|{for (i,label) in &fields {ui.selectable_value(&mut self.series_col,*i,label);}});
            ui.add(TextEdit::singleline(&mut self.series).desired_width(200.).hint_text("8; 12; 16"));
            if ui.button("Создать варианты").on_hover_text("По строке на каждое значение. Остальные поля копируются из активной конфигурации").clicked(){*action=Some(Action::Series);}
        });
    }

    fn manage(&mut self, ui: &mut Ui, action: &mut Option<Action>) {
        let i = self.selected_index();
        let count = self.table.rows.len();
        ui.horizontal_wrapped(|ui| {
            ui.add(DragValue::new(&mut self.copies).range(1..=100).speed(0.1));
            if ui
                .button("+ Добавить")
                .on_hover_text("Скопировать активную конфигурацию")
                .clicked()
            {
                *action = Some(Action::Add);
            }
            if ui.button("Дублировать").clicked() {
                *action = Some(Action::Duplicate(i));
            }
            if ui.add_enabled(i > 1, Button::new("Выше")).clicked() {
                *action = Some(Action::Move(i, i - 1));
            }
            if ui
                .add_enabled(i > 0 && i + 1 < count, Button::new("Ниже"))
                .clicked()
            {
                *action = Some(Action::Move(i, i + 1));
            }
            if ui
                .add_enabled(i > 0, Button::new("Удалить"))
                .on_disabled_hover_text("Основную строку нельзя удалить")
                .clicked()
            {
                *action = Some(Action::Remove(i));
            }
            ui.menu_button("Сортировка", |ui| {
                for (desc, label) in [(false, "По имени · А — Я"), (true, "По имени · Я — А")]
                {
                    if ui.button(label).clicked() {
                        *action = Some(Action::Sort(desc));
                        ui.close_menu();
                    }
                }
            });
            if ui
                .button("Из модели")
                .on_hover_text("Записать в выбранную строку текущие значения модели")
                .clicked()
            {
                *action = Some(Action::Capture(i));
            }
        });
    }

    fn grid(&mut self, ui: &mut Ui, doc: &Document, action: &mut Option<Action>) {
        let props = self.tab == Tab::Properties;
        let mut edited = false;
        let mut shift = None;
        let mut remove = None;
        let mut activate = None;
        let mut enter = false;
        let nv = self.table.columns.len();
        let mut headings = vec![];
        if !props {
            for (index, c) in self.table.columns.iter().enumerate() {
                if let Column::Param(n) = c {
                    let unit = doc
                        .variables
                        .iter()
                        .find(|v| v.name == *n)
                        .map_or("", |v| &v.unit);
                    headings.push((index, n.clone(), unit.to_string(), n.clone()));
                }
            }
        }
        for (index, c) in self.aspects.columns.iter().enumerate() {
            if props != matches!(c.field, Field::Code | Field::Description) {
                continue;
            }
            let src = c.source(doc);
            let short = if src.chars().count() > 16 {
                format!("{}…", src.chars().take(15).collect::<String>())
            } else {
                src.clone()
            };
            let title = if c.size() {
                format!("{}, мм", c.title())
            } else {
                c.title().to_string()
            };
            headings.push((nv + index, title, short, src));
        }
        ScrollArea::both()
            .id_salt(("config_rows", props))
            .max_height(if self.tab == Tab::Variants {
                170.
            } else {
                294.
            })
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new(("configuration_table", props, headings.len()))
                    .spacing(vec2(8., 5.))
                    .striped(true)
                    .min_col_width(26.)
                    .show(ui, |ui| {
                        ui.strong("№");
                        ui.strong("Конфигурация");
                        if props {
                            ui.strong("Обозначение");
                            ui.strong("Описание");
                        }
                        for (j, (actual, title, sub, tip)) in headings.iter().enumerate() {
                            let actual = *actual;
                            let header = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(format!("{title}\n{sub}")).strong(),
                                    )
                                    .selectable(false)
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_text(format!(
                                    "{tip} · правая кнопка для настройки столбца"
                                ));
                            header.context_menu(|ui| {
                                for (other, label) in [
                                    (j.checked_sub(1), "Сдвинуть влево"),
                                    (j.checked_add(1), "Сдвинуть вправо"),
                                ] {
                                    let target = other
                                        .and_then(|k| headings.get(k))
                                        .map(|h| h.0)
                                        .filter(|k| (*k < nv) == (actual < nv));
                                    if ui
                                        .add_enabled(target.is_some(), Button::new(label))
                                        .clicked()
                                    {
                                        shift = target.map(|k| (actual, k));
                                        ui.close_menu();
                                    }
                                }
                                if ui.button("Убрать столбец").clicked() {
                                    remove = Some(actual);
                                    ui.close_menu();
                                }
                            });
                        }
                        ui.end_row();
                        for (i, r) in self.table.rows.iter_mut().enumerate() {
                            let id = r.id;
                            let active = self.table.active.as_ref() == Some(&r.name);
                            let tag = (i + 1).to_string();
                            let n = ui.selectable_label(
                                id == self.selected,
                                RichText::new(tag).color(if active {
                                    ui.colors().accent
                                } else {
                                    ui.visuals().text_color()
                                }),
                            );
                            if active {
                                ui.painter().circle_filled(
                                    n.rect.right_center() + vec2(4., 0.),
                                    2.5,
                                    BLUE,
                                );
                            }
                            if n.clicked() {
                                self.selected = id;
                            }
                            if n.double_clicked() {
                                activate = Some(i);
                            }
                            if self.scroll_to_row && self.selected == id {
                                n.scroll_to_me(None);
                                self.scroll_to_row = false;
                            }
                            let row = Arc::make_mut(r);
                            let name = ui.add_sized(
                                [144., 25.],
                                TextEdit::singleline(&mut row.name)
                                    .id(Id::new(("edition", id)))
                                    .text_color(if active {
                                        ui.colors().accent
                                    } else {
                                        ui.visuals().text_color()
                                    }),
                            );
                            if name.has_focus() || name.clicked() {
                                self.selected = id;
                            }
                            if name.changed() {
                                edited = true;
                                if active {
                                    self.table.active = Some(row.name.clone());
                                }
                            }
                            if name.double_clicked() {
                                activate = Some(i);
                            }
                            name.context_menu(|ui| {
                                for (title, a) in [
                                    ("Активировать", Action::Activate(i)),
                                    ("Дублировать", Action::Duplicate(i)),
                                    ("Удалить", Action::Remove(i)),
                                ] {
                                    if ui
                                        .add_enabled(
                                            i != 0 || !matches!(a, Action::Remove(_)),
                                            Button::new(title),
                                        )
                                        .clicked()
                                    {
                                        *action = Some(a);
                                        ui.close_menu();
                                    }
                                }
                            });
                            let data = self.aspects.rows.get_mut(&id).unwrap();
                            if props {
                                for (s, w) in
                                    [(&mut data.code, 136.), (&mut data.description, 230.)]
                                {
                                    let res = field(ui, s, w);
                                    if res.has_focus() {
                                        self.selected = id;
                                    }
                                    edited |= res.changed();
                                }
                            } else {
                                for (v, c) in row.cells.iter_mut().zip(&self.table.columns) {
                                    if let Column::Param(n) = c {
                                        let res = ui.add_sized(
                                            [106., 25.],
                                            TextEdit::singleline(v).id(Id::new((
                                                "edition_value",
                                                id,
                                                n,
                                            ))),
                                        );
                                        if res.has_focus() {
                                            self.selected = id;
                                        }
                                        edited |= res.changed();
                                    }
                                }
                            }
                            for (k, (c, v)) in
                                self.aspects.columns.iter().zip(&mut data.cells).enumerate()
                            {
                                if props != matches!(c.field, Field::Code | Field::Description) {
                                    continue;
                                }
                                let r = ui.push_id((id, k), |ui| cell(ui, doc, v, c.size()));
                                if r.inner
                                    || r.response.contains_pointer()
                                        && ui.input(|inp| inp.pointer.any_pressed())
                                {
                                    self.selected = id;
                                }
                                edited |= r.inner;
                            }
                            if self.selected == id
                                && active
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                enter = true;
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some((i, j)) = shift {
            if i < nv {
                self.table.columns.swap(i, j);
                for r in &mut self.table.rows {
                    Arc::make_mut(r).cells.swap(i, j);
                }
            } else {
                self.aspects.columns.swap(i - nv, j - nv);
                for r in self.aspects.rows.values_mut() {
                    r.cells.swap(i - nv, j - nv);
                }
            }
            self.series_col = 0;
            edited = true;
        }
        if let Some(k) = remove {
            if k < nv {
                if let Ok(v) = variable(&doc.variables, &self.table.columns[k]) {
                    self.toggle(v);
                }
            } else {
                let _ = self.toggle_aspect(doc, self.aspects.columns[k - nv].clone());
            }
        }
        if edited {
            self.clear();
        }
        if let Some(i) = activate {
            *action = Some(Action::Activate(i));
        } else if enter {
            *action = Some(Action::Activate(self.selected_index()));
        }
    }

    fn ui(&mut self, ui: &mut Ui, doc: &Document) -> Option<Action> {
        let mut action = None;
        ui.spacing_mut().item_spacing = vec2(8., 7.);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Table, "Параметры");
            ui.selectable_value(&mut self.tab, Tab::Properties, "Свойства");
            ui.selectable_value(&mut self.tab, Tab::Variants, "Варианты параметров");
            ui.separator();
            ui.colored_label(
                BLUE,
                format!("Активна · {}", self.table.active.as_deref().unwrap_or("—")),
            );
        });
        if self.tab == Tab::Variants {
            self.choose(ui, doc);
            self.series_ui(ui, &mut action);
        } else if self.tab == Tab::Table
            && self.table.columns.is_empty()
            && self.aspects.columns.is_empty()
        {
            if ui.button("+ Выбрать параметры и операции").clicked() {
                self.tab = Tab::Variants;
            }
        }
        ui.separator();
        self.manage(ui, &mut action);
        self.grid(ui, doc, &mut action);
        ui.weak("Двойной щелчок по имени активирует строку. Первая строка остаётся основной.");
        ui.separator();
        let i = self.selected_index();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(Button::new(RichText::new("Применить").color(Color32::WHITE)).fill(ui.colors().accent))
                .on_hover_text("Активировать выбранное исполнение и закрыть таблицу")
                .clicked()
            {
                action = Some(Action::Apply(i));
            }
            if ui.button("Просмотр").clicked() {
                action = Some(Action::Preview(i));
            }
            if ui.button("Проверить все").clicked() {
                action = Some(Action::Check);
            }
            if ui
                .button("Сохранить таблицу")
                .on_hover_text("Сохранить правки и оставить активную конфигурацию")
                .clicked()
            {
                action = Some(Action::Save);
            }
            if ui.button("Отмена").clicked() {
                action = Some(Action::Cancel);
            }
        });
        if !self.report.is_empty() {
            ScrollArea::vertical()
                .id_salt("configuration_report")
                .max_height(105.)
                .show(ui, |ui| {
                    ui.label(&self.report);
                });
        }
        if let Some(img) = &self.image {
            ui.image((img.id(), img.size_vec2()));
        }
        ui.collapsing("Дополнительно",|ui|{
            ui.checkbox(&mut self.move_panel,"Перемещать окно");
            if doc.views.configs.is_some(){
                if self.confirm_drop{
                    ui.horizontal_wrapped(|ui|{
                        ui.label("Удалить все строки и оставить текущую геометрию?");
                        if ui.button("Да, удалить").clicked(){action=Some(Action::Drop);}
                        if ui.button("Оставить").clicked(){self.confirm_drop=false;}
                    });
                }else if ui.button("Удалить таблицу").clicked(){self.confirm_drop=true;}
            }
            ui.collapsing("Правила параметров · JSON",|ui|{
                ui.small("Правила выполняются по порядку при применении. Для ограничений при ручном вводе включите enforce_on_edit.");
                if let Some(Column::Param(name))=self.table.columns.first()
                    && ui.button(format!("+ Диапазон для {name}")).clicked() {
                    match serde_json::from_str::<Vec<V>>(&self.rules){
                        Ok(mut data)=>{
                            let id=(1..).map(|k|format!("R{k}")).find(|k|data.iter().all(|r|r["id"]!=*k)).unwrap();
                            data.push(json!({"id":id,"name":name,"enabled":true,"condition":{"type":"always"},"effect":{"type":"parameter_range","parameter":name,"minimum":"0","maximum":"100"}}));
                            self.rules=serde_json::to_string_pretty(&data).unwrap();
                            self.clear();
                        }
                        Err(err)=>self.report=err.to_string(),
                    }
                }
                if ui.add(TextEdit::multiline(&mut self.rules).desired_width(f32::INFINITY).desired_rows(5).code_editor()).changed(){self.clear();}
            });
        });
        action
    }
}
