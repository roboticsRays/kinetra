use super::*;
#[derive(Default, Clone)]
struct Row {
    indices: Vec<usize>,
    cells: [String; 7],
    title: bool,
}
impl Row {
    fn heading(name: &str) -> Self {
        let mut r = Self::default();
        r.title = true;
        r.cells[4] = name.into();
        r
    }
}
fn list_rows(d: &Document, c: &Settings) -> Result<Vec<Row>> {
    if d.parts.is_empty() {
        return Err("Нет компонентов для спецификации".into());
    }
    let mut list = vec![Row::default()];
    if !c.code.is_empty() && c.all {
        list.push(Row::heading("Документация"));
        list.push(Row::default());
        let mut r = Row::default();
        r.cells[0] = if c.a4 { "А4" } else { "А3" }.into();
        r.cells[3] = c.code.clone();
        r.cells[4] = "Сборочный чертеж".into();
        list.push(r);
        list.push(Row::default());
    }
    if d.parts
        .iter()
        .any(|p| p.spec.component.category >= CATEGORIES.len())
    {
        return Err("Проверьте раздел спецификации".into());
    }
    let mut pos = 0;
    let mut seen = std::collections::BTreeMap::new();
    for section in [6, 1, 0, 2, 3, 4, 5] {
        let mut group: Vec<_> = d
            .finished_parts()
            .filter(|(_, p)| p.spec.component.category == section)
            .collect();
        if group.is_empty() {
            continue;
        }
        group.sort_by_key(|(_, p)| {
            let a = &p.spec.component;
            (&a.code, &a.name)
        });
        list.push(Row::heading(CATEGORIES[section]));
        list.push(Row::default());
        for (i, p) in group {
            let meta = &p.spec.component;
            let code = meta.code.trim();
            let name = if meta.name.trim().is_empty() {
                d.name(i)
            } else {
                meta.name.trim().to_owned()
            };
            if !code.is_empty() {
                if let Some(&(j, k)) = seen.get(code) {
                    let saved: &Rc<Part> = &d.parts[j];
                    let a = &saved.spec.component;
                    if a.name != meta.name
                        || a.category != section
                        || a.format != meta.format
                        || a.remark != meta.remark
                        || (saved.volume - p.volume).abs() > 1e-5 * p.volume.max(1.)
                    {
                        return Err(format!("Различные компоненты с обозначением {code}").into());
                    }
                    let row: &mut Row = &mut list[k];
                    row.indices.push(i);
                    row.cells[5] = (row.cells[5].parse::<usize>()? + 1).to_string();
                    if !meta.zone.is_empty() && row.cells[1] != meta.zone {
                        row.cells[1] = "*".into()
                    }
                    continue;
                }
                seen.insert(code.to_owned(), (i, list.len()));
            }
            pos += 1;
            list.push(Row {
                indices: vec![i],
                cells: [
                    meta.format.clone(),
                    meta.zone.clone(),
                    pos.to_string(),
                    code.to_owned(),
                    name,
                    "1".into(),
                    meta.remark.clone(),
                ],
                title: false,
            });
        }
        list.push(Row::default());
    }
    Ok(list)
}
pub(super) fn position(d: &Document, c: &Settings, i: usize) -> Result<String> {
    rows(d, c)?
        .into_iter()
        .find(|row| row.indices.contains(&i))
        .map(|row| row.cells[2].clone())
        .ok_or_else(|| "Выберите компонент".into())
}
fn page(c: &Settings, index: usize, n: usize, lines: &[Row]) -> Sheet {
    let mut s = Sheet::blank();
    s.font = c.font;
    s.rect(20., 5., 185., 287.);
    let y = if index == 0 { 252. } else { 277. };
    let edges = [20., 26., 32., 40., 110., 173., 183., 205.];
    for &x in &edges[1..7] {
        s.line(1, x, 5., x, y)
    }
    s.line(1, 20., 20., 205., 20.);
    for i in 1..=lines.len().max(if index == 0 { 28 } else { 31 }) {
        let h = 20. + 8. * i as f64;
        if h < y - 0.1 {
            s.line(0, 20., h, 205., h)
        }
    }
    for (i, label) in [
        "Формат",
        "Зона",
        "Поз.",
        "Обозначение",
        "Наименование",
        "Кол.",
        "Примечание",
    ]
    .iter()
    .enumerate()
    {
        let x = (edges[i] + edges[i + 1]) / 2.;
        if i < 3 || i == 5 {
            s.texts.push((
                [x, 12.5],
                3f64.min(13. / s.font.width(label, 1.)),
                label.to_string(),
                true,
            ));
        } else {
            s.cell(x, 12.5, edges[i + 1] - edges[i] - 1., 3.5, label);
        }
    }
    for (j, r) in lines.iter().enumerate() {
        let cy = 24. + 8. * j as f64;
        for (i, label) in r.cells.iter().enumerate() {
            if !label.is_empty() {
                s.cell(
                    (edges[i] + edges[i + 1]) / 2.,
                    cy,
                    edges[i + 1] - edges[i] - 0.8,
                    3.5,
                    label,
                );
            }
        }
        if r.title {
            let span = r.cells[4].chars().count() as f64 * 1.03;
            s.line(0, 141.5 - span, cy + 2.2, 141.5 + span, cy + 2.2)
        }
    }
    s.line(1, 20., y, 205., y);
    let code = c.code.trim().trim_end_matches(" СБ").trim();
    for (i, x) in [27., 37., 60., 75., 85.].iter().enumerate() {
        s.line(
            1,
            *x,
            y,
            *x,
            if i == 0 && index == 0 { y + 15. } else { 292. },
        )
    }
    for j in 1..if index == 0 { 8 } else { 3 } {
        s.line(
            if j == 3 { 1 } else { 0 },
            20.,
            y + 5. * j as f64,
            85.,
            y + 5. * j as f64,
        )
    }
    for (x, w, t) in [
        (23.5, 7., "Изм."),
        (32., 10., "Лист"),
        (48.5, 23., "№ докум."),
        (67.5, 15., "Подп."),
        (80., 10., "Дата"),
    ] {
        s.cell(x, y + 12.5, w - 0.5, 2.5, t);
    }
    if index == 0 {
        s.cell(145., y + 7.5, 115., 6., code);
        s.line(1, 85., y + 15., 205., y + 15.);
        s.line(1, 155., y + 15., 155., 292.);
        for x in [170., 185.] {
            s.line(1, x, y + 15., x, y + 25.)
        }
        for dy in [20., 25.] {
            s.line(1, 155., y + dy, 205., y + dy)
        }
        for (x, t) in [(162.5, "Лит."), (177.5, "Лист"), (195., "Листов")] {
            s.text(x, y + 17.5, 2.5, t);
        }
        if n > 1 {
            s.text(177.5, y + 22.5, 3.5, "1")
        }
        s.text(195., y + 22.5, 3.5, &n.to_string());
        s.cell(120., y + 24., 67., 5., &c.name);
        s.text(120., y + 33., 3.5, "Спецификация");
        s.cell(180., y + 32.5, 48., 3.5, &c.org);
        for (j, t) in ["Разраб.", "Пров.", "", "Н. контр.", "Утв."]
            .iter()
            .enumerate()
        {
            s.cell(28.5, y + 17.5 + 5. * j as f64, 16., 2.5, t)
        }
        s.cell(48.5, y + 17.5, 22., 2.5, &c.author);
        s.cell(48.5, y + 22.5, 22., 2.5, &c.check);
        s.cell(80., y + 17.5, 9., 2.5, &c.date);
    } else {
        s.cell(140., y + 7.5, 105., 5., code);
        s.line(1, 195., y, 195., 292.);
        s.line(1, 195., y + 5., 205., y + 5.);
        s.text(200., y + 2.5, 2.5, "Лист");
        s.text(200., y + 10., 3.5, &(index + 1).to_string());
    }
    s.text(190., 294.5, 2.5, "Формат А4");
    s
}
pub(super) fn create(d: &Document, c: &Settings) -> Result<Sheet> {
    let lines = rows(d, c)?;
    let mut pages = vec![];
    let mut left = &lines[..];
    while !left.is_empty() {
        let mut end = left.len().min(if pages.is_empty() { 29 } else { 32 });
        if end < left.len() {
            for j in end.saturating_sub(2)..end {
                if left[j].title {
                    end = j;
                    break;
                }
            }
        }
        pages.push(&left[..end]);
        left = &left[end..];
    }
    let mut first = page(c, 0, pages.len(), pages[0]);
    for (i, p) in pages.iter().enumerate().skip(1) {
        first.more.push(page(c, i, pages.len(), p))
    }
    Ok(first)
}
#[test]
fn joint_stock_has_no_duplicate_positions() -> Result<()> {
    let mut d = File::load(&home::sample_path("view3d-tabs-result.sldrcad"))?;
    d.hidden = vec![3];
    let ids = |doc: &Document| -> Result<Vec<usize>> {
        let mut members = rows(doc, &doc.drawing)?
            .into_iter()
            .flat_map(|r| r.indices)
            .collect::<Vec<_>>();
        members.sort_unstable();
        Ok(members)
    };
    assert_eq!(ids(&d)?, [2, 3]);
    let numbered = d.edit_numbers(NumberEdit::Set {
        index: 3,
        item: 17,
        locked: true,
    })?;
    assert_eq!(ids(&numbered)?, [2, 3]);
    assert_eq!(position(&numbered, &numbered.drawing, 3)?, "17");
    Ok(())
}
#[test]
fn grouping_and_pages() {
    let mut d = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/mated.sldrcad"
    ))
    .unwrap();
    d.hidden.push(2);
    assert_eq!(position(&d, &d.drawing, 6).unwrap(), "2");
    let r = rows(&d, &d.drawing).unwrap();
    assert!(
        r.iter()
            .any(|r| r.cells[3] == "УЗ.002" && r.cells[5] == "6")
    );
    let mut p = d.parts[1].spec.clone();
    p.component.code.clear();
    let p = Rc::new(p.make().unwrap());
    d.parts = vec![p; 90];
    let s = create(&d, &d.drawing).unwrap();
    assert_eq!(s.more.len(), 3);
    let pdf = s.pdf().unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("/Count 4"));
}
type Items = std::collections::BTreeMap<u64, (u32, bool)>;

fn row_ids<'a>(d: &'a Document, row: &'a Row) -> impl Iterator<Item = u64> + 'a {
    row.indices.iter().map(|&i| d.parts[i].spec.model_id)
}

// A grouped row has one item shared by all its occurrences. On splitting
// a group retain intentional duplicates, and flag them in the number menu.
fn numbered(d: &Document, c: &Settings) -> Result<(Vec<Row>, Items)> {
    let mut list = list_rows(d, c)?;
    let saved = &d.views.items;
    let mut items = Items::new();
    for (p, _) in &d.deferred {
        let id = p.spec.model_id;
        if let Some(value) = saved.get(&id) {
            items.insert(id, *value);
        }
    }
    let mut next = 1 + saved.values().map(|&(n, _)| n).max().unwrap_or(0);
    for row in list.iter_mut().filter(|r| !r.indices.is_empty()) {
        let mut existing = row_ids(d, row)
            .filter_map(|id| saved.get(&id).copied())
            .collect::<Vec<_>>();
        existing.sort_by_key(|&(n, l)| (!l, n));
        let item = if let Some(&v) = existing.first() {
            v
        } else {
            if next > 999999 {
                return Err("Позиции закончились. Уменьшите номер 999999".into());
            }
            let n = next;
            next += 1;
            (n, false)
        };
        row.cells[2] = item.0.to_string();
        for id in row_ids(d, row) {
            items.insert(id, item);
        }
    }
    Ok((list, items))
}
fn rows(d: &Document, c: &Settings) -> Result<Vec<Row>> {
    if d.views.items.is_empty() {
        list_rows(d, c)
    } else {
        Ok(numbered(d, c)?.0)
    }
}
#[derive(Clone, Copy)]
enum NumberEdit {
    Set {
        index: usize,
        item: u32,
        locked: bool,
    },
    Renumber {
        start: u32,
        step: u32,
        by_item: bool,
    },
    Reset,
}
impl Document {
    pub(in crate::editor) fn sync_items(&mut self) {
        if self.views.items.is_empty() && self.drawing.linked_items.is_empty() {
            return;
        }
        let Ok((_, items)) = numbered(self, &self.drawing) else {
            return;
        };
        for (leader, id) in self
            .drawing
            .leaders
            .iter_mut()
            .zip(&mut self.drawing.linked_items)
        {
            if let Some(key) = id {
                if let Some((n, _)) = items.get(key) {
                    leader.0 = n.to_string();
                } else {
                    leader.0 = "?".into();
                    *id = None;
                }
            }
        }
        if !self.views.items.is_empty() {
            self.views.items = items;
        }
    }
    fn edit_numbers(&self, action: NumberEdit) -> Result<Document> {
        if !self.deferred.is_empty() {
            return Err("Восстановите отложенные тела перед нумерацией".into());
        }
        let mut d = self.clone();
        if matches!(action, NumberEdit::Reset) {
            d.views.items.clear();
            d.sync_items();
            return Ok(d);
        }
        let (list, mut items) = numbered(self, &self.drawing)?;
        let mut rows = list
            .iter()
            .filter(|r| !r.indices.is_empty())
            .collect::<Vec<_>>();
        if items.len() != self.finished_parts().count() || items.contains_key(&0) {
            return Err("Нужны уникальные идентификаторы компонентов".into());
        }
        match action {
            NumberEdit::Set {
                index,
                item,
                locked,
            } => {
                if !(1..=999999).contains(&item) {
                    return Err("Номер позиции от 1 до 999999".into());
                }
                let row = rows
                    .iter()
                    .find(|r| r.indices.contains(&index))
                    .ok_or("Выберите компонент")?;
                for id in row_ids(self, row) {
                    items.insert(id, (item, locked));
                }
            }
            NumberEdit::Renumber {
                start,
                step,
                by_item,
            } => {
                if !(1..=999999).contains(&start) || !(1..=999999).contains(&step) {
                    return Err("Начало и шаг от 1 до 999999".into());
                }
                if by_item {
                    rows.sort_by_key(|r| items[&self.parts[r.indices[0]].spec.model_id].0);
                }
                let locked = items
                    .values()
                    .filter_map(|&(n, l)| l.then_some(n))
                    .collect::<std::collections::BTreeSet<_>>();
                let mut next = start;
                for row in rows {
                    if items[&self.parts[row.indices[0]].spec.model_id].1 {
                        continue;
                    }
                    while locked.contains(&next) {
                        next += step;
                    }
                    if next > 999999 {
                        return Err("Последняя позиция больше 999999".into());
                    }
                    for id in row_ids(self, row) {
                        items.insert(id, (next, false));
                    }
                    next += step;
                }
            }
            NumberEdit::Reset => unreachable!(),
        }
        d.views.items = items;
        d.sync_items();
        Ok(d)
    }
}
#[derive(Default)]
pub(in crate::editor) struct Numbers {
    selected: Option<(u64, u64, u32, bool)>,
    start: u32,
    step: u32,
    by_item: bool,
    item: u32,
    locked: bool,
}
impl Editor {
    pub(in crate::editor) fn number_menu(&mut self, ui: &mut Ui) {
        let mut action = None;
        ui.menu_button("Позиции спецификации", |ui| {
            let d = &self.doc;
            let controls = &mut self.project.numbers;
            if ui.button("Сбросить нумерацию").clicked() {
                action = Some(NumberEdit::Reset);
            }
            let (list, items) = match numbered(d, &d.drawing) {
                Ok(data) => data,
                Err(err) => {
                    ui.colored_label(ui.colors().error, err.to_string());
                    return;
                }
            };
            let rows = list
                .iter()
                .filter(|row| !row.indices.is_empty())
                .collect::<Vec<_>>();
            let mut numbers = std::collections::BTreeSet::new();
            let duplicates: std::collections::BTreeSet<_> = rows
                .iter()
                .filter_map(|row| {
                    let n = &row.cells[2];
                    (!numbers.insert(n)).then_some(n.clone())
                })
                .collect();
            if !duplicates.is_empty() {
                ui.colored_label(
                    ui.colors().error,
                    format!(
                        "Повторяются позиции {}",
                        duplicates.into_iter().collect::<Vec<_>>().join(", ")
                    ),
                );
            }
            ScrollArea::vertical()
                .id_salt("bom")
                .max_height(155.)
                .show(ui, |ui| {
                    for row in rows {
                        let id = d.parts[row.indices[0]].spec.model_id;
                        let mark = if items[&id].1 {
                            " · закреплена"
                        } else {
                            ""
                        };
                        ui.label(format!(
                            "{}    {}    {} шт.{}",
                            row.cells[2], row.cells[4], row.cells[5], mark
                        ));
                    }
                });
            ui.separator();
            if let Some(i) = d.selected.filter(|&i| i < d.parts.len()) {
                let id = d.parts[i].spec.model_id;
                let (n, locked) = items[&id];
                let key = Some((d.revision, id, n, locked));
                if key != controls.selected {
                    controls.selected = key;
                    controls.item = n;
                    controls.locked = locked;
                }
                ui.label(format!("Выбрано · {}", d.name(i)));
                ui.horizontal(|ui| {
                    ui.add(DragValue::new(&mut controls.item).range(1..=999999));
                    ui.checkbox(&mut controls.locked, "Закрепить");
                });
                if ui.button("Изменить позицию").clicked() {
                    action = Some(NumberEdit::Set {
                        index: i,
                        item: controls.item,
                        locked: controls.locked,
                    });
                }
                ui.separator();
            }
            controls.start = controls.start.max(1);
            controls.step = controls.step.max(1);
            ui.horizontal(|ui| {
                ui.label("С");
                ui.add(DragValue::new(&mut controls.start).range(1..=999999));
                ui.label("Шаг");
                ui.add(DragValue::new(&mut controls.step).range(1..=999999));
            });
            ui.checkbox(&mut controls.by_item, "В порядке номеров");
            if ui.button("Перенумеровать").clicked() {
                action = Some(NumberEdit::Renumber {
                    start: controls.start,
                    step: controls.step,
                    by_item: controls.by_item,
                });
            }
            if action.is_some() {
                ui.close_menu();
            }
        });
        if let Some(a) = action {
            match self.doc.edit_numbers(a) {
                Ok(doc) => {
                    self.change(doc);
                    self.message = "Позиции спецификации обновлены".into();
                }
                Err(err) => self.message = err.to_string(),
            }
        }
    }
}
#[test]
fn numbering_split_reorder_and_rollback() {
    let mut d = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/view3d-cut.sldrcad"
    ))
    .unwrap();
    let ids = d.parts.iter().map(|p| p.spec.model_id).collect::<Vec<_>>();
    d.drawing.leaders.push(("1".into(), [0.; 2], [0.; 2]));
    d.drawing.linked_items.push(Some(ids[0]));
    let reset = |start, step| NumberEdit::Renumber {
        start,
        step,
        by_item: false,
    };
    d = d
        .edit_numbers(NumberEdit::Set {
            index: 0,
            item: 10,
            locked: true,
        })
        .unwrap();
    d = d.edit_numbers(reset(10, 5)).unwrap();
    assert_eq!(d.drawing.leaders[0].0, "10");
    let mut values = d.views.items.values().copied().collect::<Vec<_>>();
    values.sort();
    assert_eq!(values, [(10, true), (15, false), (20, false)]);
    assert!(d.edit_numbers(reset(999999, 5)).is_err());
    let saved = d.views.items.clone();
    d.reorder_parts(&[2, 0, 1]).unwrap();
    d.solve().unwrap();
    d.sync_items();
    assert_eq!(d.views.items, saved);
    assert_eq!(position(&d, &d.drawing, 1).unwrap(), "10");
    let d = File::restore(serde_json::from_slice(&d.bytes().unwrap()).unwrap()).unwrap();
    assert_eq!(d.views.items, saved);
    assert_eq!(d.drawing.leaders[0].0, "10");
    assert!(
        d.edit_numbers(NumberEdit::Reset)
            .unwrap()
            .views
            .items
            .is_empty()
    );
}
#[test]
fn numbering_group_and_duplicate() {
    let d = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/mated.sldrcad"
    ))
    .unwrap();
    let d = d
        .edit_numbers(NumberEdit::Set {
            index: 6,
            item: 1,
            locked: true,
        })
        .unwrap();
    assert_eq!(
        d.views.items.values().filter(|&&v| v == (1, true)).count(),
        6
    );
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    e.doc = d.clone();
    e.change(
        d.edit_numbers(NumberEdit::Renumber {
            start: 1,
            step: 1,
            by_item: true,
        })
        .unwrap(),
    );
    assert_eq!(position(&e.doc, &e.doc.drawing, 0).unwrap(), "2");
    e.travel(false);
    assert_eq!(e.doc.views.items, d.views.items);
    e.travel(true);
    assert_eq!(position(&e.doc, &e.doc.drawing, 6).unwrap(), "1");
}
