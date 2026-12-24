//! Assembly timeline folders own events by identity, not by their current
//! row. A feature has at most one direct owner. A folder and its descendants
//! cover one interval of the feature sequence. Mates are independent of it.
use super::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Folder {
    name: String,
    parent: Option<u64>,
    pub(super) entries: BTreeSet<BuildEvent>,
}

type Folders = BTreeMap<u64, Folder>;

#[derive(Default)]
pub(in crate::editor) struct FolderEdit {
    pub(in crate::editor) open: bool,
    name: String,
    dest: Option<u64>,
    rows: BTreeSet<usize>,
    folders: BTreeSet<u64>,
    error: String,
    slot: usize,
    active: Option<bool>,
}

#[derive(Clone, Copy)]
enum Action {
    New,
    Rename,
    Move,
    Place,
    Ungroup,
    Delete,
}

pub(super) fn path(map: &Folders, mut id: Option<u64>) -> Result<Vec<u64>> {
    let mut ids = vec![];
    while let Some(k) = id {
        if ids.len() >= 32 || ids.contains(&k) {
            return Err("Папка не может содержать себя. Допустимо до 32 уровней.".into());
        }
        ids.push(k);
        id = map.get(&k).ok_or("Родительская папка не найдена")?.parent;
    }
    ids.reverse();
    Ok(ids)
}

pub(super) fn caption(map: &Folders, id: u64) -> String {
    path(map, Some(id))
        .unwrap_or_default()
        .into_iter()
        .map(|k| map[&k].name.as_str())
        .collect::<Vec<_>>()
        .join(" / ")
}

fn check_name(s: &str) -> Result<()> {
    if s.trim().is_empty() || s.chars().count() > 128 || s.chars().any(char::is_control) {
        return Err("Введите название папки от 1 до 128 символов".into());
    }
    Ok(())
}

impl Build {
    pub(in crate::editor) fn rename_tree_folder(&mut self, id:u64, name:&str)->Result<()> {
        check_name(name)?;
        self.folders.get_mut(&id).ok_or("Компонент не найден")?.name=name.into();
        Ok(())
    }
    pub(in crate::editor) fn tree_folder(&self,id:u64)->Option<(&str,Option<u64>)>{
        self.folders.get(&id).map(|f|(f.name.as_str(),f.parent))
    }
    pub(in crate::editor) fn model_group(&self,id:u64)->Option<(u64,&str)>{
        self.folders.iter().find(|(_,f)|f.entries.contains(&Base(id))).map(|(key,f)|(*key,f.name.as_str()))
    }
    #[cfg(test)]
    pub(in crate::editor) fn model_folder(&mut self, n:u64, name:&str, members:&[u64]){
        self.folders.insert(n,Folder{name:name.into(),parent:None,entries:members.iter().copied().map(Base).collect()});
    }
    pub(in crate::editor) fn has_folders(&self) -> bool {
        !self.folders.is_empty()
    }

    pub(super) fn check_folders(&self, order: &[BuildEvent]) -> Result<()> {
        let map = &self.folders;
        let mut remaining = order.iter().copied().collect::<BTreeSet<_>>();
        let mut spans = BTreeMap::<u64, (usize, usize, usize)>::new();
        let indices = order
            .iter()
            .filter(|e| !matches!(e, Mate(..)))
            .enumerate()
            .map(|(i, &e)| (e, i))
            .collect::<BTreeMap<_, _>>();
        for (&id, folder) in map {
            if id == 0 {
                return Err("Нет номера папки".into());
            }
            check_name(&folder.name)?;
            let ancestry = path(map, Some(id))?;
            for &key in &folder.entries {
                if !remaining.remove(&key) {
                    return Err("Этап отсутствует или включён в несколько папок".into());
                }
                if let Some(&j) = indices.get(&key) {
                    for &p in &ancestry {
                        let span = spans.entry(p).or_insert((j, j, 0));
                        span.0 = span.0.min(j);
                        span.1 = span.1.max(j);
                        span.2 += 1;
                    }
                }
            }
        }
        for (k, (first, last, count)) in spans {
            if last - first + 1 != count {
                return Err(format!("В папке «{}» этапы должны идти подряд. Измените выделение или разгруппируйте этапы.",map[&k].name).into());
            }
        }
        Ok(())
    }

    // Assign an entire run of new features to the lowest folder shared
    // by its two neighbours. Joints and implicit split outputs do not
    // participate in the feature interval.
    pub(super) fn group_insertions(&mut self, order: &[BuildEvent], seen: &BTreeSet<BuildEvent>) {
        let mut owners = BTreeMap::new();
        for (&id, folder) in &self.folders {
            for &key in &folder.entries {
                owners.insert(key, id);
            }
        }
        let mut left = None;
        let mut fresh = Vec::new();
        for &key in order {
            if matches!(key, Mate(..)) {
                continue;
            }
            if !seen.contains(&key) {
                fresh.push(key);
                continue;
            }
            let right = owners.get(&key).copied();
            if !fresh.is_empty() {
                if let (Some(a), Some(b)) = (left, right)
                    && let (Ok(x), Ok(y)) =
                        (path(&self.folders, Some(a)), path(&self.folders, Some(b)))
                    && let Some((id, _)) = x.iter().zip(&y).take_while(|(l, r)| l == r).last()
                    && let Some(folder) = self.folders.get_mut(id)
                {
                    folder.entries.extend(fresh.iter().copied());
                }
                fresh.clear();
            }
            left = right;
        }
    }
    pub(super) fn remap_folders(&mut self, remap: &BTreeMap<BuildEvent, BuildEvent>) {
        for folder in self.folders.values_mut() {
            folder.entries = folder
                .entries
                .iter()
                .filter_map(|key| remap.get(key).copied())
                .collect();
        }
    }

    fn edit_folders(
        &mut self,
        edit: &FolderEdit,
        action: Action,
        order: &[BuildEvent],
    ) -> Result<()> {
        let map = &mut self.folders;
        if edit
            .folders
            .iter()
            .chain(edit.dest.iter())
            .any(|k| !map.contains_key(k))
        {
            return Err("Папка не найдена".into());
        }
        let rows = edit
            .rows
            .iter()
            .map(|&i| order.get(i).copied().ok_or("Этап отсутствует"))
            .collect::<std::result::Result<BTreeSet<_>, _>>()?;
        let mut name = edit.name.trim().to_owned();
        let selected = &edit.folders;
        match action {
            Action::Rename => {
                if selected.len() != 1 {
                    return Err("Отметьте одну папку".into());
                }
                check_name(&name)?;
                map.get_mut(selected.first().unwrap()).unwrap().name = name;
            }
            Action::Ungroup => {
                if selected.is_empty() {
                    return Err("Отметьте хотя бы одну папку".into());
                }
                // Lift both direct members and surviving children to the
                // nearest ancestor that isn't itself being dissolved.
                let mut parents = BTreeMap::new();
                for &id in selected {
                    let p = path(map, map[&id].parent)?
                        .into_iter()
                        .rev()
                        .find(|k| !selected.contains(k));
                    parents.insert(id, p);
                }
                for f in map.values_mut() {
                    if let Some(&p) = f.parent.and_then(|k| parents.get(&k)) {
                        f.parent = p;
                    }
                }
                for (id, p) in parents {
                    let members = map.remove(&id).unwrap().entries;
                    if let Some(k) = p {
                        map.get_mut(&k).unwrap().entries.extend(members);
                    }
                }
            }
            Action::Move | Action::New | Action::Place => {
                let mut to = edit.dest;
                if matches!(action, Action::New) {
                    if name.is_empty() {
                        name = (map.len() + 1..)
                            .map(|k| format!("Папка {k}"))
                            .find(|n| !map.values().any(|f| f.name == *n))
                            .unwrap();
                    }
                    check_name(&name)?;
                    let k = map
                        .keys()
                        .next_back()
                        .copied()
                        .unwrap_or(0)
                        .checked_add(1)
                        .ok_or("Исчерпаны номера папок")?;
                    map.insert(
                        k,
                        Folder {
                            name,
                            parent: to,
                            entries: BTreeSet::new(),
                        },
                    );
                    to = Some(k);
                } else if selected.is_empty() && rows.is_empty() {
                    return Err("Отметьте папку или этапы".into());
                }
                for (&id, f) in map.iter_mut() {
                    f.entries.retain(|e| !rows.contains(e));
                    if selected.contains(&id) {
                        f.parent = to;
                    }
                }
                if let Some(k) = to {
                    map.get_mut(&k).unwrap().entries.extend(rows);
                }
            }
            Action::Delete => return Err("Сначала проверьте удаление".into()),
        }
        // A combined move can temporarily leave a gap in either folder.
        // Validate the membership on the final order in place_events.
        if matches!(action, Action::Place) {
            return Ok(());
        }
        self.check_folders(order)
    }
}
impl Editor {
    pub(super) fn inspect_folder(&self, id: u64) -> Result<String> {
        let map = &self.doc.views.build.folders;
        let folder = map.get(&id).ok_or("Папка не найдена")?;
        let parent = folder.parent.map_or_else(
            || "Корень истории".to_owned(),
            |k| format!("{k} · {}", caption(map, k)),
        );
        let children = map
            .iter()
            .filter(|(_, f)| f.parent == Some(id))
            .map(|(k, f)| format!("{k} · {}", f.name))
            .collect::<Vec<_>>();
        let mut lines = vec![
            format!("Папка {id} · {}", folder.name),
            format!("Родитель · {parent}"),
            format!("Подпапок {}", children.len()),
        ];
        lines.extend(children);
        let (names, _) = self.event_names();
        let marker = self.doc.build_range().0;
        let order = self.doc.build_order();
        for (joints, title) in [(false, "Этапов в самой папке"), (true, "Сопряжений")]
        {
            let entries = order
                .iter()
                .enumerate()
                .filter(|(_, k)| matches!(k, Mate(..)) == joints && folder.entries.contains(k));
            let header = lines.len();
            lines.push(String::new());
            for (i, key) in entries {
                let name = names.get(key).ok_or("Нет имени этапа")?;
                let state = if marker.is_some_and(|n| i >= n) {
                    " · отложено"
                } else {
                    ""
                };
                lines.push(format!("{} · {name}{state}", i + 1));
            }
            lines[header] = format!("{title} {}", lines.len() - header - 1);
        }
        Ok(lines.join("\n"))
    }

    fn apply_folder_edit(&mut self, edit: &FolderEdit, action: Action) -> Result<()> {
        if !self.history_editable() {
            return Err("Завершите редактирование модели".into());
        }
        let mut d = self.doc.clone();
        let order = d.build_order();
        if matches!(action, Action::Delete) {
            if edit.folders.is_empty() {
                return Err("Отметьте папку для удаления".into());
            }
            let map = &d.views.build.folders;
            let mut rows = BTreeSet::new();
            let mut removed = vec![];
            let mut names = vec![];
            for (&k, f) in map {
                if path(map, Some(k))?
                    .iter()
                    .any(|id| edit.folders.contains(id))
                {
                    removed.push(k);
                    names.push(format!("Папка · {}", caption(map, k)));
                    rows.extend(
                        order
                            .iter()
                            .enumerate()
                            .filter_map(|(i, e)| f.entries.contains(e).then_some(i)),
                    );
                }
            }
            if removed.is_empty() {
                return Err("Папка не найдена".into());
            }
            self.project.delete_rows = rows;
            if self.project.delete_rows.is_empty() {
                self.project.delete_preview = Some((d.revision, Box::new(d)));
                self.project.impact = Some("Будут удалены пустые папки".into());
            } else {
                self.preview_deletion();
            }
            if let Some((_, next)) = &mut self.project.delete_preview {
                for k in removed {
                    next.views.build.folders.remove(&k);
                }
                next.check_build()?;
                if let Some(text) = &mut self.project.impact {
                    text.push('\n');
                    text.push_str(&names.join("\n"));
                }
            }
            return Ok(());
        }
        if matches!(action, Action::Place) {
            let map = &d.views.build.folders;
            let mut members = BTreeSet::new();
            for (&k, f) in map {
                if path(map, Some(k))?
                    .iter()
                    .any(|id| edit.folders.contains(id))
                {
                    members.extend(f.entries.iter().copied());
                }
            }
            // Selecting a folder and one of its members must not extract
            // that member from the folder or insert a second copy.
            let mut rows = edit.rows.clone();
            let mut membership = FolderEdit {
                folders: edit.folders.clone(),
                dest: edit.dest,
                rows: edit.rows.clone(),
                ..Default::default()
            };
            for (i, key) in order.iter().enumerate() {
                if members.contains(key) {
                    membership.rows.remove(&i);
                    if !matches!(key, Mate(..)) {
                        rows.insert(i);
                    }
                }
            }
            d.views.build.edit_folders(&membership, action, &order)?;
            if rows.is_empty() {
                d.check_build()?;
                if d.views.build != self.doc.views.build {
                    self.change(d);
                }
            } else if let Some(next) =
                self.doc
                    .place_events(&rows, edit.slot, edit.active, Some(d.views.build))?
            {
                self.change(next);
                self.nav.build_mode = true;
            }
            return Ok(());
        }
        d.views.build.edit_folders(edit, action, &order)?;
        d.check_build()?;
        if self.doc.views.build != d.views.build {
            self.change(d);
        }
        Ok(())
    }

    fn folder_controls(&self, ui: &mut Ui, edit: &mut FolderEdit) -> Option<Action> {
        let mut action = None;
        let (names, _) = self.event_names();
        let order = self.doc.build_order();
        let map = &self.doc.views.build.folders;
        let mut paths = map
            .keys()
            .map(|&id| (caption(map, id), id))
            .collect::<Vec<_>>();
        paths.sort();
        ui.small("Отметьте соседние этапы или папки. Сопряжения можно добавлять отдельно.");

        event_list(ui, "folder_contents", paths.len() + order.len())
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (title, k) in &paths {
                    let folder = &map[k];
                    let label = format!("Папка {k} · {title}  ·  {}", folder.entries.len());
                    let mut selected = edit.folders.contains(k);
                    if ui.checkbox(&mut selected, label).changed() {
                        if selected {
                            edit.folders.insert(*k);
                        } else {
                            edit.folders.remove(k);
                        }
                        edit.error.clear();
                    }
                }
                if !map.is_empty() {
                    ui.separator();
                }
                for (i, key) in order.iter().enumerate() {
                    let Some(name) = names.get(key) else { continue };
                    let mut selected = edit.rows.contains(&i);
                    let label = format!("{} · {name}", i + 1);

                    if ui.checkbox(&mut selected, label).changed() {
                        if selected {
                            edit.rows.insert(i);
                        } else {
                            edit.rows.remove(&i);
                        }
                        edit.error.clear();
                    }
                }
            });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("Куда");
            ComboBox::from_id_salt("parent_folder")
                .width(215.)
                .selected_text(
                    edit.dest
                        .map(|k| caption(map, k))
                        .unwrap_or_else(|| "Корень истории".into()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut edit.dest, None, "Корень истории");
                    for (title, k) in &paths {
                        ui.selectable_value(&mut edit.dest, Some(*k), format!("{k} · {title}"));
                    }
                });
            if ui.button("Снять все").clicked() {
                *edit = FolderEdit::default();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut edit.name)
                    .hint_text("Название папки")
                    .char_limit(128)
                    .desired_width(175.),
            );
            if ui.button("Создать").clicked() {
                action = Some(Action::New);
            }
            if ui
                .add_enabled(
                    edit.folders.len() == 1 && !edit.name.trim().is_empty(),
                    Button::new("Переименовать"),
                )
                .clicked()
            {
                action = Some(Action::Rename);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !edit.folders.is_empty() || !edit.rows.is_empty(),
                    Button::new("Переместить"),
                )
                .clicked()
            {
                action = Some(Action::Move);
            }
            if ui
                .add_enabled(!edit.folders.is_empty(), Button::new("Разгруппировать"))
                .clicked()
            {
                action = Some(Action::Ungroup);
            }
            if ui
                .add_enabled(
                    !edit.folders.is_empty() && edit.rows.is_empty(),
                    Button::new("Удалить с этапами…"),
                )
                .clicked()
            {
                action = Some(Action::Delete);
            }
        });
        ui.small("Разгруппировка сохраняет этапы. Для удаления вместе с содержимым отметьте только папки.");
        ui.collapsing(
            "Переместить вместе с изменением порядка",
            |ui| {
                let (at, n) = self.doc.build_range();
                reorder::placement_controls(ui, at, n, &mut edit.slot, &mut edit.active);
                if ui
                    .add_enabled(
                        !edit.folders.is_empty() || !edit.rows.is_empty(),
                        Button::new("Переместить и переставить"),
                    )
                    .clicked()
                {
                    action = Some(Action::Place);
                }
            },
        );
        if !edit.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &edit.error);
        }
        action
    }

    pub(in crate::editor) fn folder_editor(&mut self, ctx: &Context) {
        if !self.project.groups.open {
            return;
        }
        let mut open = true;
        let mut action = None;
        let mut edit = std::mem::take(&mut self.project.groups);
        crate::editor::project::history_window(ctx, "Папки истории сборки")
            .default_width(430.)
            .default_pos(pos2(552., 48.))
            .open(&mut open)
            .vscroll(true)
            .show(ctx, |ui| action = self.folder_controls(ui, &mut edit));
        if let Some(a) = action {
            match self.apply_folder_edit(&edit, a) {
                Ok(()) => {
                    edit = Default::default();
                    open = !matches!(a, Action::Delete);
                }
                Err(e) => edit.error = e.to_string(),
            }
        }
        if open {
            edit.open = true;
            self.project.groups = edit;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn edit(name: &str, rows: &[usize], folders: &[u64], dest: Option<u64>) -> FolderEdit {
        FolderEdit {
            name: name.into(),
            dest,
            rows: rows.iter().copied().collect(),
            folders: folders.iter().copied().collect(),
            ..Default::default()
        }
    }
    fn save_example(d: &Document, pos: usize, name: &str) -> Result<()> {
        if let Some(dir) = std::env::var_os("GROUP_EXAMPLE")
            && pos == 3
        {
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("view3d-{name}.sldrcad")),
                d.bytes()?,
            )?;
        }
        Ok(())
    }
    #[test]
    fn folder_report_separates_members_from_children_and_parked_joints() -> Result<()> {
        let mut e = session()?;
        e.doc = File::load(&home::sample_path("view3d-folders.sldrcad"))?;
        let original = e.doc.bytes()?;
        let top = e.inspect_folder(1)?;
        assert!(top.contains("Корень истории") && top.contains("2 · Cut #2"));
        assert!(
            top.contains("Этапов в самой папке 2") && top.contains("S2") && !top.contains("S5")
        );
        let child = e.inspect_folder(2)?;
        assert!(
            child.contains("Родитель · 1 · Cuts") && child.contains("S5") && !child.contains("S2")
        );
        assert_eq!(child.matches("отложено").count(), 2);
        assert!(e.inspect_folder(3).is_err());
        assert_eq!(original, e.doc.bytes()?);
        assert!(e.undo.is_empty());
        e.doc = File::load(&home::sample_path("view3d-mates-result.sldrcad"))?.build_at(0)?;
        e.apply_folder_edit(&edit("Пары", &[2], &[], None), Action::New)?;
        let report = e.inspect_folder(1)?;
        assert!(
            report.contains("Сопряжений 1") && report.contains("отложено"),
            "{report}"
        );
        Ok(())
    }

    #[test]
    fn inserted_batch_between_siblings_ignores_joints_and_stops_at_boundary() -> Result<()> {
        let mut e = session()?;
        e.apply_folder_edit(&edit("Parent", &[1, 2, 3, 4], &[], None), Action::New)?;
        e.apply_folder_edit(&edit("Left", &[1, 2], &[], Some(1)), Action::New)?;
        e.apply_folder_edit(&edit("Right", &[3, 4], &[], Some(1)), Action::New)?;
        let order = e.doc.build_order();
        let seen = order.iter().copied().collect();
        let mut extended = order;
        extended.splice(3..3, [Base(8), Mate(8, 0), Sketch(9), Operation([8, 1])]);
        extended.push(Base(10));
        let b = &mut e.doc.views.build;
        b.group_insertions(&extended, &seen);
        b.check_folders(&extended)?;
        assert!(b.folders[&1].entries == BTreeSet::from([Base(8), Sketch(9), Operation([8, 1])]));
        Ok(())
    }
    #[test]
    fn reorder_assembly_folder_and_position_are_one_transaction() -> Result<()> {
        for (case, rows, groups, dest, slot, parent, child) in [
            ("extract", vec![3], vec![], None, 0, vec![3, 4], vec![5]),
            ("nested", vec![4], vec![2], None, 3, vec![2, 3], vec![4, 5]),
            (
                "to-parent",
                vec![3],
                vec![],
                Some(1),
                2,
                vec![2, 3, 4],
                vec![5],
            ),
        ] {
            let mut e = session()?;
            e.doc = File::load(&home::sample_path("view3d-folders.sldrcad"))?;
            let old = e.doc.bytes()?;
            let mut form = edit("", &rows, &groups, dest);
            form.slot = slot;
            form.active = Some(true);
            e.apply_folder_edit(&form, Action::Place)?;
            assert_eq!(e.undo.len(), 1);
            let bytes = e.doc.bytes()?;
            let opened = File::restore(serde_json::from_slice(&bytes)?)?;
            assert_eq!(direct(&opened, 1), parent);
            assert_eq!(direct(&opened, 2), child);
            assert_eq!(
                opened.views.build.folders[&2].parent,
                (case != "nested").then_some(1)
            );
            assert_eq!(
                opened.build_range(),
                (Some(if case == "nested" { 5 } else { 4 }), 5)
            );
            if let Some(dir) = std::env::var_os("REORDER_EXAMPLE") {
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("view3d-reorder-{case}.sldrcad")),
                    &bytes,
                )?;
            }
            e.travel(false);
            assert_eq!(e.doc.bytes()?, old);
            e.travel(true);
            assert_eq!(e.doc.bytes()?, bytes);
            let split = e
                .doc
                .build_order()
                .iter()
                .position(|v| *v == Operation([1, 1]))
                .unwrap();
            for invalid in [edit("", &[], &[1], Some(1)), edit("", &[split], &[], None)] {
                assert!(e.apply_folder_edit(&invalid, Action::Place).is_err());
                assert_eq!(e.doc.bytes()?, bytes);
            }
        }
        Ok(())
    }
    fn session() -> Result<Editor> {
        let mut e = Editor::new(Studio::new(crate::build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-cascade-before.sldrcad"))?;
        Ok(e)
    }
    fn direct(d: &Document, id: u64) -> Vec<usize> {
        let f = &d.views.build.folders[&id];
        d.build_order()
            .iter()
            .enumerate()
            .filter_map(|(i, k)| f.entries.contains(k).then_some(i + 1))
            .collect()
    }
    #[test]
    fn folders_nested_moving_renaming_and_lifting_match_reference_at_every_marker() -> Result<()> {
        for pos in 0..=5 {
            let mut e = session()?;
            e.doc = e.doc.build_at(pos)?;
            let baseline = e.doc.bytes()?;
            e.apply_folder_edit(&edit("Cuts", &[1, 2, 3, 4], &[], None), Action::New)?;
            e.apply_folder_edit(&edit("Second", &[3, 4], &[], Some(1)), Action::New)?;
            e.apply_folder_edit(&edit("  Cut #2 ", &[], &[2], None), Action::Rename)?;
            assert_eq!(caption(&e.doc.views.build.folders, 2), "Cuts / Cut #2");
            assert_eq!(direct(&e.doc, 1), [2, 3]);
            assert_eq!(direct(&e.doc, 2), [4, 5]);
            save_example(&e.doc, pos, "folders")?;
            e.apply_folder_edit(&edit("", &[3], &[], Some(1)), Action::Move)?;
            assert_eq!(direct(&e.doc, 1), [2, 3, 4]);
            assert_eq!(direct(&e.doc, 2), [5]);
            save_example(&e.doc, pos, "folders-moved")?;
            let opened = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
            assert_eq!(opened.file_format(), "solidarcad.sketch/30");
            assert_eq!(opened.build_range(), (Some(pos), 5));
            assert_eq!(direct(&opened.build_at(5)?, 2), [5]);
            e.apply_folder_edit(&edit("", &[], &[2], None), Action::Ungroup)?;
            assert_eq!(direct(&e.doc, 1), [2, 3, 4, 5]);
            save_example(&e.doc, pos, "folders-lifted")?;
            assert_eq!(e.undo.len(), 5);
            for _ in 0..5 {
                e.travel(false);
            }
            assert_eq!(baseline, e.doc.bytes()?);
            for _ in 0..5 {
                e.travel(true);
            }
            assert_eq!(direct(&e.doc, 1), [2, 3, 4, 5]);
        }
        Ok(())
    }
    #[test]
    fn folders_reject_gaps_unknown_members_bad_names_and_cycles_atomically() -> Result<()> {
        let mut e = session()?;
        e.apply_folder_edit(&edit("A", &[1, 2, 3, 4], &[], None), Action::New)?;
        e.apply_folder_edit(&edit("B", &[2, 3], &[], Some(1)), Action::New)?;
        let saved = e.doc.bytes()?;
        for (action, choice) in [
            (Action::New, edit("", &[2, 4], &[], None)),
            (Action::New, edit("", &[], &[1], Some(2))),
            (Action::Move, edit("", &[], &[1], Some(2))),
            (Action::Move, edit("", &[2], &[], None)),
            (Action::Move, edit("", &[12], &[], None)),
            (Action::Rename, edit(" ", &[], &[1], None)),
            (Action::New, edit(&"х".repeat(129), &[], &[], None)),
        ] {
            assert!(e.apply_folder_edit(&choice, action).is_err());
            assert_eq!(saved, e.doc.bytes()?);
            assert_eq!(e.undo.len(), 2);
        }
        let mut file: File = serde_json::from_slice(&saved)?;
        file.views.build.folders.get_mut(&1).unwrap().parent = Some(2);
        assert!(File::restore(file).is_err());
        let mut file: File = serde_json::from_slice(&saved)?;
        file.views
            .build
            .folders
            .get_mut(&1)
            .unwrap()
            .entries
            .insert(Operation([1, 1]));
        assert!(File::restore(file).is_err());
        Ok(())
    }
    #[test]
    fn folders_delete_children_together_or_keep_their_contents() -> Result<()> {
        let mut e = session()?;
        e.apply_folder_edit(&edit("B", &[3, 4], &[], None), Action::New)?;
        e.apply_folder_edit(&edit("A", &[1, 2], &[1], None), Action::New)?;
        e.apply_folder_edit(&edit("", &[], &[2], None), Action::Ungroup)?;
        assert_eq!(caption(&e.doc.views.build.folders, 1), "B");
        assert_eq!(direct(&e.doc, 1), [4, 5]);
        e.travel(false);
        e.roll_build(3)?;
        let before = e.doc.bytes()?;
        e.apply_folder_edit(&edit("", &[], &[2], None), Action::Delete)?;
        assert_eq!(before, e.doc.bytes()?);
        assert!(e.project.impact.as_ref().unwrap().contains("A / B"));
        e.confirm_deletion();
        assert_eq!(e.doc.build_range(), (Some(1), 1));
        assert_eq!(e.doc.parts.len(), 1);
        assert_eq!(e.doc.parts[0].volume.round(), 8000.);
        assert!(!e.doc.views.build.has_folders());
        e.travel(false);
        assert_eq!(before, e.doc.bytes()?);
        e.apply_folder_edit(&edit("", &[], &[1, 2], None), Action::Ungroup)?;
        assert_eq!(e.doc.build_range(), (Some(3), 5));
        assert!(!e.doc.views.build.has_folders());
        Ok(())
    }
    #[test]
    fn folders_empty_parent_mates_and_datums_stay_attached_after_rollback() -> Result<()> {
        for name in ["view3d-mates-result.sldrcad", "view3d-datum-marker.sldrcad"] {
            let mut e = session()?;
            e.doc = File::load(&home::sample_path(name))?.build_at(0)?;
            let stages = e.doc.build_order();
            let i = stages
                .iter()
                .position(|v| matches!(v, Mate(..) | Datum(_)))
                .unwrap();
            e.apply_folder_edit(&edit("", &[], &[], None), Action::New)?;
            e.apply_folder_edit(&edit("Child", &[i], &[], Some(1)), Action::New)?;
            e.apply_folder_edit(&edit("", &[], &[2], None), Action::Move)?;
            let opened =
                File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?.build_at(stages.len())?;
            assert_eq!(direct(&opened, 2), [i + 1]);
            assert_eq!(caption(&opened.views.build.folders, 2), "Child");
            assert!(direct(&opened, 1).is_empty());
            e.apply_folder_edit(&edit("", &[], &[1], None), Action::Delete)?;
            e.confirm_deletion();
            assert_eq!(e.doc.views.build.folders.len(), 1);
            assert_eq!(direct(&e.doc, 2), [i + 1]);
        }
        Ok(())
    }
}
