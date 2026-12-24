use super::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Clipboard {
    pub at: usize,
    pub paste: usize,
    pub params: V,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen: Option<Rc<Snapshot>>,
    #[serde(default)]
    pub pastes: u32,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Action {
    pub id: u64,
    pub start: usize,
    pub count: usize,
    #[serde(default)]
    pub suppressed: bool,
    #[serde(default)]
    pub created: Vec<String>,
}
pub(super) fn outputs(v: &V) -> Vec<String> {
    ["points", "curves", "constraints", "dimensions"]
        .iter()
        .flat_map(|k| v["created"][k].as_array().into_iter().flatten())
        .filter_map(|x| x.as_str().map(String::from))
        .collect()
}
#[derive(Default)]
pub(super) struct Timeline {
    edit: Option<usize>,
    json: String,
    preview: Option<(String, Scene)>,
}
impl Book {
    fn actions(&self) -> Vec<Action> {
        if self.actions.is_empty() {
            self.ops
                .iter()
                .enumerate()
                .map(|(i, _)| Action {
                    id: i as u64 + 1,
                    start: i,
                    count: 1,
                    suppressed: false,
                    created: vec![],
                })
                .collect()
        } else {
            self.actions.clone()
        }
    }
    pub(super) fn append_action(&mut self, ops: Vec<Op>, created: Vec<String>) {
        if self.actions.is_empty() {
            self.actions = self.actions()
        }
        let id = self.actions.iter().map(|a| a.id).max().unwrap_or(0) + 1;
        self.actions.push(Action {
            id,
            start: self.ops.len(),
            count: ops.len(),
            created,
            suppressed: false,
        });
        self.ops.extend(ops);
    }
    fn check(&self) -> Result<()> {
        if self.ops.len() > 2000 || self.actions.len() > 2000 || self.clips.len() > 2000 {
            return Err("Слишком длинная история".into());
        }
        let mut i = 0;
        let mut ids = std::collections::BTreeSet::new();
        for a in &self.actions {
            if a.start != i
                || a.count == 0
                || a.count > self.ops.len() - i
                || a.id > u32::MAX as u64
                || !ids.insert(a.id)
            {
                return Err("Повреждены границы действий".into());
            }
            i += a.count;
        }
        if !self.actions.is_empty() && i != self.ops.len() {
            return Err("Неполная история".into());
        }
        let mut targets = std::collections::BTreeSet::new();
        for c in &self.clips {
            if !targets.insert(c.paste)
                || c.at > c.paste
                || (c.frozen.is_some() && c.at != c.paste)
                || self.ops.get(c.paste).is_none_or(|o| o.0 != "paste")
            {
                return Err("Повреждена ссылка вставки".into());
            }
        }
        Ok(())
    }
    pub(super) fn play(&self, s: &mut Session, end: usize) -> Result<()> {
        self.play_from(s, 0, end)
    }
    pub(super) fn play_from(&self, s: &mut Session, start: usize, end: usize) -> Result<()> {
        self.replay_actions(s, start, end, None)
    }
    fn replay_actions(
        &self,
        s: &mut Session,
        start: usize,
        end: usize,
        mut record: Option<&mut [Action]>,
    ) -> Result<()> {
        self.check()?;
        let mut copied = std::collections::BTreeMap::new();
        let actions = self.actions();
        let start = if start == 0 && record.is_none() {
            self.line_prefix(s, &actions, end).unwrap_or(0)
        } else {
            start
        };
        for (index, action) in actions.into_iter().enumerate() {
            if action.start >= end {
                break;
            }
            if action.start + action.count <= start {
                continue;
            }
            if action.suppressed {
                if self.clips.iter().any(|c| {
                    c.frozen.is_none()
                        && (action.start..action.start + action.count).contains(&c.at)
                        && c.paste < end
                }) {
                    return Err("Подавление меняет источник вставки".into());
                }
                continue;
            }
            let mut ids = vec![];
            for i in action.start.max(start)..(action.start + action.count).min(end) {
                for c in self.clips.iter().filter(|c| c.at == i && c.paste < end) {
                    if let Some(data) = &c.frozen {
                        data.install(s, c.pastes)?;
                        continue;
                    }
                    let mut temp = s.scratch();
                    execute(&mut temp, "copy", &c.params)?;
                    copied.insert(c.paste, temp.sketch_clipboard.take());
                }
                if let Some(clip) = copied.remove(&i) {
                    s.sketch_clipboard = clip;
                }
                let (key, v) = &self.ops[i];
                self.guard(key, v)?;
                let reply = execute(s, key, v).map_err(|e| {
                    format!(
                        "Шаг {} · {key} · {}",
                        i + 1,
                        diagnostics::message(&e.to_string())
                    )
                })?;
                if key == "drag_end"
                    && let Some(reason) = reply["constraint"]["error"].as_str()
                {
                    return Err(format!("Шаг {} · не принята привязка · {reason}", i + 1).into());
                }
                ids.extend(outputs(&reply));
                // DraftState owns undo. Retaining the engine's full parallel stack here
                // keeps every intermediate sketch alive during long replays.
                s.undo.clear();
                s.log.clear();
                if (i + 1) % 32 == 0 {
                    *s = s.scratch();
                }
            }
            if let Some(dest) = record.as_deref_mut() {
                dest[index].created = ids.clone();
            }
            let resized = self.ops[action.start].0.starts_with("pattern.")
                && (action.created.iter().all(|id| ids.contains(id))
                    || ids.iter().all(|id| action.created.contains(id)));
            if !resized
                && !action.created.is_empty()
                && action.start >= start
                && action.start + action.count <= end
                && action.created != ids
            {
                return Err(format!(
                    "Шаг {} · изменились идентификаторы результатов. Проверьте зависимые действия",
                    action.id
                )
                .into());
            }
        }
        Ok(())
    }
    pub(super) fn at(&self, end: usize) -> Result<Box<Session>> {
        let mut base = self.clone();
        base.ops.clear();
        base.actions.clear();
        base.clips.clear();
        let mut s = base.replay()?;
        self.play(&mut s, end)?;
        Ok(s)
    }
    // Move whole user actions. Remap references to command offsets atomically.
    pub(super) fn revise_action(
        &self,
        index: usize,
        edit: Option<V>,
        movement: isize,
    ) -> Result<Self> {
        self.check()?;
        let mut next = self.clone();
        next.actions = self.actions();
        if self.actions.is_empty() && !next.actions.is_empty() {
            let mut s = self.at(0)?;
            self.replay_actions(&mut s, 0, self.ops.len(), Some(&mut next.actions))?;
        }
        let a = next.actions.get_mut(index).ok_or("Нет действия")?;
        if let Some(arg) = edit {
            if !arg.is_object() {
                return Err("Введите объект аргументов".into());
            }
            if self
                .links
                .iter()
                .any(|l| (a.start..a.start + a.count).contains(&l.op))
            {
                return Err("Сначала разорвите или переназначьте связь".into());
            }
            next.ops[a.start].1 = arg;
        } else if movement == 0 {
            a.suppressed = !a.suppressed;
        } else {
            if next.clips.iter().any(|c| c.frozen.is_none()) {
                return Err(
                    "Перестановка через вставку требует удаления зависимости буфера".into(),
                );
            }
            let dest = index
                .checked_add_signed(movement)
                .filter(|i| *i < next.actions.len())
                .ok_or("Граница истории")?;
            next.actions.swap(index, dest);
            next.ops.clear();
            for a in &mut next.actions {
                let start = next.ops.len();
                for (i, l) in self.links.iter().enumerate() {
                    if (a.start..a.start + a.count).contains(&l.op) {
                        next.links[i].op = start + (l.op - a.start)
                    }
                }
                for (i, c) in self.clips.iter().enumerate() {
                    if (a.start..a.start + a.count).contains(&c.paste) {
                        let j = start + (c.paste - a.start);
                        next.clips[i].at = j;
                        next.clips[i].paste = j;
                    }
                }
                next.ops.append_range(&self.ops, a.start..a.start + a.count);
                a.start = start;
            }
        }
        next.validate()?;
        Ok(next)
    }
}
impl Studio2 {
    pub(super) fn accept_revision(&mut self, b: &mut Book, next: Book) -> Result<()> {
        let mut s = next.replay()?;
        let scene = Scene::read(&mut s)?;
        let state = s.model.state();
        let solved = state
            .sketch(s.active_sketch.ok_or("Нет эскиза")?)
            .ok_or("Нет геометрии")?;
        if let Some(e) = solve_error(&solved.report) {
            return Err(e.into());
        }
        if b.selected(&self.scene).is_some() && next.selected(&scene).is_none() {
            return Err("Правка теряет выбранную область. Сначала измените профиль".into());
        }
        self.install_session(&next, s, scene);
        *b = next;
        Ok(())
    }
    pub(super) fn history_ui(&mut self, ui: &mut Ui, b: &mut Book) {
        let count = if b.actions.is_empty() {
            b.ops.len()
        } else {
            b.actions.len()
        };
        let mut change = None;
        ui.collapsing(format!("История · {count}"), |ui| {
            let actions = b.actions();
            for (i, act) in actions.iter().enumerate() {
                let Some((key, value)) = b.ops.get(act.start) else {
                    continue;
                };
                let title = format!(
                    "{} · {}{}",
                    act.id,
                    label(key),
                    if act.suppressed { " · выкл." } else { "" }
                );
                if ui
                    .selectable_label(self.history.edit == Some(i), &title)
                    .on_hover_text(format!("{}\n{}", value, act.created.join(", ")))
                    .clicked()
                {
                    self.history.edit = Some(i);
                    self.history.json = serde_json::to_string_pretty(value).unwrap_or_default();
                    self.picks = act.created.clone();
                    self.history.preview = None;
                }
                if self.history.edit != Some(i) {
                    continue;
                }
                ui.horizontal_wrapped(|ui| {
                    for (n, title) in [(act.start, "До"), (act.start + act.count, "После")] {
                        if ui.button(title).clicked() {
                            match b.at(n).and_then(|mut s| Scene::read(&mut s)) {
                                Ok(scene) => {
                                    self.history.preview =
                                        Some((format!("{title} · шаг {}", act.id), scene))
                                }
                                Err(e) => self.report = e.to_string(),
                            }
                        }
                    }
                    if ui.button("В конец").clicked() {
                        self.history.preview = None;
                        self.history.edit = None;
                        self.picks.clear();
                    }
                });
                if let Some((title, scene)) = &self.history.preview {
                    ui.label(title);
                    ui.small(&scene.status);
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 120.), Sense::hover());
                    let bounds = Rect::from_points(
                        &scene
                            .lines
                            .iter()
                            .flat_map(|l| &l.path)
                            .map(|p| pos2(p[0] as f32, -p[1] as f32))
                            .collect::<Vec<_>>(),
                    );
                    if bounds.is_finite() {
                        let z = (r.width() / bounds.width().max(1.))
                            .min(110. / bounds.height().max(1.))
                            * 0.9;
                        for l in &scene.lines {
                            ui.painter().add(Shape::line(
                                l.path
                                    .iter()
                                    .map(|p| {
                                        r.center()
                                            + (pos2(p[0] as f32, -p[1] as f32) - bounds.center())
                                                * z
                                    })
                                    .collect(),
                                Stroke::new(1.3, ui.colors().accent),
                            ));
                        }
                    }
                }
                ui.add(
                    TextEdit::multiline(&mut self.history.json)
                        .code_editor()
                        .desired_rows(4)
                        .desired_width(ui.available_width()),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Изменить").clicked() {
                        match serde_json::from_str(&self.history.json) {
                            Ok(v) => change = Some((i, Some(v), 0)),
                            Err(e) => self.report = e.to_string(),
                        }
                    }
                    if ui
                        .button(if act.suppressed {
                            "Включить"
                        } else {
                            "Подавить"
                        })
                        .clicked()
                    {
                        change = Some((i, None, 0))
                    }
                    for (d, label) in [(-1, "Выше"), (1, "Ниже")] {
                        if ui.button(label).clicked() {
                            change = Some((i, None, d))
                        }
                    }
                });
            }
        });
        if let Some((i, v, d)) = change {
            match b
                .revise_action(i, v, d)
                .and_then(|next| self.accept_revision(b, next))
            {
                Ok(()) => {
                    self.history = Default::default();
                    self.report = "История перестроена".into()
                }
                Err(e) => self.report = e.to_string(),
            }
        }
    }
}
