use super::*;
fn pts(v: &V) -> Option<Vec<Pt>> {
    serde_json::from_value(v.clone()).ok()
}
fn point(v: &V) -> Option<Pt> {
    serde_json::from_value(v.clone()).ok()
}

// Keep the original direction so constraints on an endpoint keep referring to that endpoint.
pub(super) fn match_edge(
    old: &Op,
    paths: &[Vec<Pt>],
    previous_count: usize,
) -> Result<(usize, Op)> {
    const EPS: f64 = 1e-5;
    let mut candidates = Vec::new();
    let mut overlaps = 0;
    for (i, p) in paths.iter().enumerate() {
        if p.len() < 2 {
            continue;
        }
        let mut path = p.clone();
        let guide = old.1["construction"] == true;
        let mut op = Studio2::project_op(p, guide);
        // Keep the vertex IDs of older sampled projections. Converting
        // them in place would invalidate dimensions on their endpoints.
        if old.0 == "line"
            && p.len() > 2
            && let Some(v) = pts(&old.1["points"])
            && v.len() == p.len()
            && (v.iter().zip(p).all(|(&x, &y)| dist(x, y) <= EPS)
                || v.iter()
                    .zip(p.iter().rev())
                    .all(|(&x, &y)| dist(x, y) <= EPS))
        {
            candidates.push((0., i, old.clone()));
            continue;
        }
        if op.0 != old.0 {
            continue;
        }
        let mut supported = false;
        let err = match old.0.as_str() {
            "circle.center" => {
                let a = point(&old.1["center"]).ok_or("Нет центра")?;
                let b = point(&op.1["center"]).ok_or("Нет центра")?;
                if dist(a, b) > EPS {
                    continue;
                }
                supported = true;
                dist(a, b)
                    + (old.1["radius"].as_f64().unwrap_or(0.)
                        - op.1["radius"].as_f64().unwrap_or(0.))
                    .abs()
            }
            "line" | "arc.three_point" => {
                let v = if old.0 == "line" {
                    pts(&old.1["points"]).ok_or("Нет точек")?
                } else {
                    vec![
                        point(&old.1["start"]).ok_or("Нет начала")?,
                        point(&old.1["end"]).ok_or("Нет конца")?,
                    ]
                };
                if v.len() < 2 {
                    continue;
                }
                let (a, b) = (v[0], v[v.len() - 1]);
                let (c, d) = (p[0], p[p.len() - 1]);
                if dist(a, d) + dist(b, c) < dist(a, c) + dist(b, d) {
                    path.reverse();
                    op = Studio2::project_op(&path, guide);
                }
                let (c, d) = (path[0], path[path.len() - 1]);
                if dist(a, b) <= EPS || dist(c, d) <= EPS {
                    continue;
                }
                if old.0 == "line" {
                    if v.len() != path.len() {
                        continue;
                    }
                    if v.len() > 2 && v.iter().zip(&path).any(|(x, y)| dist(*x, *y) > 1e-5) {
                        continue;
                    }
                    let cross = (b[0] - a[0]) * (d[1] - c[1]) - (b[1] - a[1]) * (d[0] - c[0]);
                    if cross.abs() > 1e-6 * dist(a, b) * dist(c, d) {
                        continue;
                    }
                    if v.len() == 2
                        && let Some(t) = crate::editor::topology::overlap([a, b], [c, d])
                    {
                        overlaps += 1;
                        supported = crate::editor::topology::carries_middle(t)
                            && (dist(a, c) < EPS || dist(b, d) < EPS);
                    }
                    if !supported && dist(a, c).max(dist(b, d)) > 0.45 * dist(a, b).max(dist(c, d))
                    {
                        continue;
                    }
                } else if point(&old.1["through"])
                    .is_none_or(|x| dist(x, path[path.len() / 2]) > 1e-5)
                {
                    continue;
                }
                dist(a, c) + dist(b, d)
            }
            "ellipse" => {
                let mut error: f64 = 0.;
                for key in ["center", "major", "minor"] {
                    let a = point(&old.1[key]).ok_or("Нет точки эллипса")?;
                    let b = point(&op.1[key]).ok_or("Нет точки эллипса")?;
                    error = error.max(dist(a, b));
                }
                if error > EPS {
                    continue;
                }
                error
            }
            _ => continue,
        };
        // Preserve the start vertex on an unambiguous extension or trim.
        // A projected sketch segment cannot represent two distinct pieces.
        if err.is_finite() && (previous_count == paths.len() || err <= EPS || supported) {
            candidates.push((err, i, op))
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    if candidates.is_empty() {
        return Err("Потеряно ребро. Заморозьте связь или укажите источник заново".into());
    }
    if (overlaps > 1 && candidates[0].0 > EPS)
        || (candidates.len() > 1 && (candidates[0].0 > EPS || candidates[1].0 <= EPS))
    {
        return Err("Неоднозначная проекция".into());
    }
    let (_, i, next) = candidates.remove(0);
    Ok((i, next))
}
#[derive(Default)]
pub(super) struct Matches {
    old_for_new: std::collections::BTreeMap<usize, usize>,
    new_for_old: std::collections::BTreeMap<usize, usize>,
}
impl Matches {
    pub(super) fn rebind(&mut self, l: &mut Link, op: &mut Op, paths: &[Vec<Pt>]) -> Result<bool> {
        if l.edge >= l.count {
            return Err("Повреждён исходный номер ребра".into());
        }
        // Model contours have already had coincident opposite edges merged.
        // Rechecking an unchanged edge does not require scanning the whole part.
        if l.model_edge
            && l.count == paths.len()
            && Studio2::project_op(&paths[l.edge], op.1["construction"] == true) == *op
            && self
                .old_for_new
                .get(&l.edge)
                .is_none_or(|&old| old == l.edge)
            && self
                .new_for_old
                .get(&l.edge)
                .is_none_or(|&new| new == l.edge)
        {
            self.old_for_new.insert(l.edge, l.edge);
            self.new_for_old.insert(l.edge, l.edge);
            return Ok(false);
        }
        let (i, next) = match_edge(op, paths, l.count).map_err(|e| {
            format!(
                "Проекция тела {} · ребро {} · {e}",
                l.source.saturating_add(1),
                l.edge.saturating_add(1)
            )
        })?;
        if self.old_for_new.get(&i).is_some_and(|&old| old != l.edge)
            || self.new_for_old.get(&l.edge).is_some_and(|&new| new != i)
        {
            return Err("Изменилось соответствие между рёбрами. Назначьте проекции заново".into());
        }
        self.old_for_new.insert(i, l.edge);
        self.new_for_old.insert(l.edge, i);
        let changed = l.edge != i || l.count != paths.len() || *op != next;
        l.edge = i;
        l.count = paths.len();
        if *op != next {
            *op = next;
        }
        Ok(changed)
    }
}
impl Book {
    pub(super) fn projection_ids(
        &self,
        offsets: &std::collections::BTreeSet<usize>,
    ) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        // A polyline can produce several curves. Resolve their original IDs, even
        // for older projects which only stored a combined action for all edges.
        let mut last = *offsets.first().ok_or("Нет проекций")?;
        let mut s = self.at(last)?;
        for &op in offsets {
            self.play_from(&mut s, last, op)?;
            let sketch = s.active_sketch.ok_or("Нет эскиза")?;
            let count = s.doc.sketch(sketch)?.curves.len();
            self.play_from(&mut s, op, op + 1)?;
            ids.extend(
                s.doc
                    .sketch(sketch)?
                    .curves
                    .iter()
                    .skip(count)
                    .map(|c| c.id.clone()),
            );
            last = op + 1;
        }
        Ok(ids)
    }
    pub(super) fn source_commands(&self, other: &Book, prefix: &str) -> Result<Vec<Op>> {
        if !other.source_ops.is_empty() || other.reference.is_some() || !other.clips.is_empty() {
            return Err("Для вложенной опоры или вставки нужна независимая копия".into());
        }
        let mut ops = vec![];
        let names = other
            .ops
            .iter()
            .filter(|(k, _)| matches!(k.as_str(), "parameters.add" | "parameters.rename"))
            .flat_map(|(_, v)| [v["name"].as_str(), v["new_name"].as_str()])
            .flatten()
            .collect::<std::collections::BTreeSet<_>>();
        let changes = names
            .iter()
            .filter(|_| !prefix.is_empty())
            .map(|n| (n.to_string(), format!("{prefix}{n}")))
            .collect::<Vec<_>>();
        for (i, (k, orig)) in other.ops.iter().enumerate() {
            if other
                .actions
                .iter()
                .any(|a| a.suppressed && (a.start..a.start + a.count).contains(&i))
            {
                continue;
            }
            let mut input = orig.clone();
            if !changes.is_empty() {
                parameters::arguments(&mut input, &changes);
                if k.starts_with("parameters.") {
                    for key in ["name", "new_name"] {
                        if let Some(name) = input[key].as_str().filter(|n| names.contains(n)) {
                            input[key] = json!(format!("{prefix}{name}"));
                        }
                    }
                    if let Some(m) = input["changes"].as_object_mut() {
                        for (old, new) in &changes {
                            if let Some(val) = m.remove(old) {
                                m.insert(new.clone(), val);
                            }
                        }
                    }
                }
            }
            let v = &input;
            self.guard(k, v)?;
            if k == "parameters.add"
                && self
                    .ops
                    .iter()
                    .any(|(key, x)| key == "parameters.add" && x["name"] == v["name"])
            {
                return Err(format!(
                    "Имя {} уже занято. Укажите префикс локальных параметров перед вставкой",
                    v["name"]
                )
                .into());
            }
            ops.push((k.clone(), v.clone()));
        }
        Ok(ops)
    }
}
#[derive(Clone, Copy)]
pub(super) enum LinkAction {
    Freeze,
    Resume,
    Replace,
    Detach,
    Remove,
}
impl Studio2 {
    pub(super) fn step_back(&mut self) {
        if self.xy.len() > 1 {
            // Return to the earlier edge with its accepted dimensions intact.
            let current = self.fields();
            for (key, value) in roles(&self.tool).iter().zip(&mut self.dims) {
                if current.contains(key) {
                    value.clear();
                }
            }
            self.entry = Default::default();
        } else {
            self.reset_fields();
        }
        self.xy.pop();
        self.palette.refs.truncate(self.xy.len());
        self.z_values.truncate(self.xy.len());
        self.continuation = false;
    }
    pub(super) fn change_projection(
        &mut self,
        b: &mut Book,
        only: Option<usize>,
        action: LinkAction,
    ) -> Result<()> {
        let mut next = b.clone();
        let indices: Vec<_> = (0..b.links.len())
            .filter(|&i| only.is_none_or(|j| i == j))
            .collect();
        if indices.is_empty() {
            return Err("Нет выбранных связей".into());
        }
        let mut matches = Matches::default();
        for &i in &indices {
            let l = &mut next.links[i];
            match action {
                LinkAction::Freeze => l.frozen = true,
                LinkAction::Resume => {
                    if l.source == usize::MAX {
                        return Err("Источник удалён. Сначала назначьте ребро".into());
                    }
                    l.frozen = false;
                }
                LinkAction::Replace => {
                    let op = next.ops.get_mut(l.op).ok_or("Нет шага проекции")?;
                    matches.rebind(l, op, &self.projections)?;
                    l.source = self
                        .projected_from
                        .ok_or("Выберите тело для проецирования")?;
                    l.source_id = self.source_id;
                    l.sketch_curve = None;
                    l.model_edge = false;
                    l.level = (self.tool == "@intersect").then_some(self.level);
                    l.frozen = false;
                }
                LinkAction::Detach | LinkAction::Remove => {}
            }
        }
        if matches!(action, LinkAction::Detach | LinkAction::Remove) {
            let offsets: std::collections::BTreeSet<_> =
                indices.iter().map(|&i| b.links[i].op).collect();
            for &i in indices.iter().rev() {
                next.links.remove(i);
            }
            if matches!(action, LinkAction::Remove) {
                let mut ids = b.projection_ids(&offsets)?;
                let s = self.session.as_ref().ok_or("Нет эскиза")?;
                let sk = s.doc.sketch(s.active_sketch.ok_or("Нет эскиза")?)?;
                ids.retain(|id| sk.curves.iter().any(|c| &c.id == id));
                if !ids.is_empty() {
                    self.run(&mut next, vec![("delete".into(), json!({"entities":ids}))])?;
                    *b = next;
                    self.cache = Some(b.clone());
                    return Ok(());
                }
            }
        }
        self.accept_revision(b, next)?;
        Ok(())
    }
    pub(super) fn links_ui(&mut self, ui: &mut Ui, b: &mut Book) {
        let mut action = None;
        let mut reassign = None;
        let can_replace = !self.projections.is_empty() && self.projected_from.is_some();
        let mut buttons = |ui: &mut Ui, i: Option<usize>, frozen: Option<bool>| {
            for (show, label, act) in [
                (frozen != Some(true), "Заморозить", LinkAction::Freeze),
                (frozen != Some(false), "Возобновить", LinkAction::Resume),
                (can_replace, "Заменить источник", LinkAction::Replace),
                (true, "Сделать независимой", LinkAction::Detach),
                (true, "Удалить проекцию", LinkAction::Remove),
            ] {
                if show && ui.button(label).clicked() {
                    action = Some((i, act));
                    ui.close_menu();
                }
            }
        };
        ui.menu_button("Все связанные проекции", |ui| {
            buttons(ui, None, None)
        });
        for (i, l) in b.links.iter().enumerate() {
            ui.push_id(i, |ui| {
                let state = if let Some(curve) = &l.sketch_curve {
                    format!("Эскиз #{} · {curve}", l.source_id)
                } else if l.source == usize::MAX {
                    "Источник удалён".to_owned()
                } else {
                    format!("Тело {} · ребро {}", l.source + 1, l.edge.saturating_add(1))
                };
                let approx = b.ops.get(l.op).is_some_and(|(k, v)| {
                    k == "line" && v["points"].as_array().is_some_and(|q| q.len() > 2)
                });
                ui.menu_button(
                    format!(
                        "{} · {state}{}{}",
                        l.op + 1,
                        if l.frozen { " · снимок" } else { "" },
                        if approx { " · ломаная" } else { "" }
                    ),
                    |ui| {
                        buttons(ui, Some(i), Some(l.frozen));
                        if can_replace {
                            ui.menu_button("Назначить ребро", |ui| {
                                for (j, p) in self.projections.iter().enumerate() {
                                    if ui.button(format!("{} · {:?}", j + 1, p.first())).clicked()
                                    {
                                        reassign = Some((i, j));
                                        ui.close_menu();
                                    }
                                }
                            });
                        }
                    },
                );
            });
        }
        if let Some((i, act)) = action {
            self.report = match self.change_projection(b, i, act) {
                Ok(()) => "Связи обновлены".into(),
                Err(e) => e.to_string(),
            };
        } else if let Some((i, j)) = reassign
            && let Err(e) = self.reassign_link(b, i, j)
        {
            self.report = e.to_string()
        }
    }
    fn reassign_link(&mut self, b: &mut Book, i: usize, j: usize) -> Result<()> {
        let mut next = b.clone();
        let l = next.links.get_mut(i).ok_or("Нет связи")?;
        let path = self
            .projections
            .get(j)
            .filter(|p| p.len() >= 2)
            .ok_or("Нет ребра")?;
        let op = next.ops.get_mut(l.op).ok_or("Нет шага проекции")?;
        let replacement = Self::project_op(path, op.1["construction"] == true);
        if replacement.0 != op.0 {
            return Err("Тип нового ребра должен совпадать".into());
        }
        *op = replacement;
        l.edge = j;
        l.count = self.projections.len();
        l.source = self.projected_from.ok_or("Нет источника")?;
        l.source_id = self.source_id;
        l.sketch_curve = None;
        l.model_edge = false;
        l.level = (self.tool == "@intersect").then_some(self.level);
        l.frozen = false;
        self.accept_revision(b, next)?;
        self.report = "Ребро переназначено".into();
        Ok(())
    }
}
impl Draft {
    pub(in crate::editor) fn unfinished(&self) -> bool {
        self.studio
            .as_ref()
            .is_some_and(|s| !s.xy.is_empty() && !(s.continuation && s.xy.len() == 1))
    }
}
impl Editor {
    pub(in crate::editor) fn suppress_detail(&mut self, i: usize, k: usize) -> Result<()> {
        let mut spec = self.doc.parts.get(i).ok_or("Тело потеряно")?.spec.clone();
        let d = spec.details.get_mut(k).ok_or("Операция не найдена")?;
        if self.toggle_history_step([spec.model_id, d.id])? {
            return Ok(());
        }
        d.disabled ^= true;
        self.replace_part(i, spec)
    }
    pub(in crate::editor) fn suppress_feature(&mut self, i: usize, k: usize) -> Result<()> {
        let mut spec = self.doc.parts[i].spec.clone();
        if k >= spec.features.len() {
            return Err("Операция не найдена".into());
        }
        let step = [spec.model_id, spec.features[k].id];
        if self.toggle_history_step(step).map_err(|e| {
            format!(
                "Не удалось перестроить зависимости операции {} · {e}",
                k + 1
            )
        })? {
            return Ok(());
        }
        if spec.suppressed.contains(&k) {
            spec.suppressed.retain(|&x| x != k)
        } else {
            if spec
                .details
                .iter()
                .any(|d| !d.disabled && matches!(&d.kind,Kind::Repeat{source,..} if *source==k))
            {
                return Err("Есть зависимый массив или зеркало".into());
            }
            spec.suppressed.push(k);
        }
        self.replace_part(i, spec).map_err(|e| {
            format!(
                "Не удалось перестроить зависимости операции {} · {e}",
                k + 1
            )
            .into()
        })
    }
    pub(super) fn change_support(&mut self, i: usize, k: usize, world: bool) -> Result<()> {
        let face = self.face.as_ref().ok_or("Выберите новую опорную грань")?;
        let mut p = self.doc.parts[i].spec.clone();
        let m = p.details.iter().take_while(|d| d.after <= k).count();
        let previous = p.stage_at(k, m)?;
        let f = p.features.get_mut(k).ok_or("Операция не найдена")?;
        face.reattach(previous.local(), f, world)?;
        if p != self.doc.parts[i].spec {
            self.replace_part(i, p)?;
        }
        Ok(())
    }
    pub(in crate::editor) fn feature_history(&mut self, ui: &mut Ui) {
        let Some(i) = self.doc.selected else { return };
        let spec = &self.doc.parts[i].spec;
        heading(ui, "ПОСТРОЕНИЕ ТЕЛА");
        if self.draft.is_some() {
            ui.label("Завершите эскиз перед правкой операций тела.");
            return;
        }
        let mut toggle = None;
        let mut preview = None;
        let mut reattach = None;
        let mut toggle_detail = None;
        let mut movement = None;
        let count = spec.features.len() + spec.details.len();
        let mut index = 0;
        ui.horizontal_wrapped(|ui| {
            ui.label(spec.base.as_ref().map_or_else(
                || match spec.pull.as_ref().and_then(|p| p.angle()) {
                    Some(a) => format!("Базовый эскиз · вращение {a}°"),
                    None => format!("Базовый эскиз · выдавливание {} мм", spec.depth),
                },
                |op| format!("Основа · {}", op.title()),
            ));
            if ui.small_button("До обработок").clicked() {
                preview = Some((0, 0))
            }
        });
        for k in 0..=spec.features.len() {
            if k > 0 {
                ui.horizontal_wrapped(|ui| {
                    stages::arrows(ui, index, count, spec.features[k - 1].id, &mut movement);
                    index += 1;
                    ui.label(format!(
                        "#{} · {}",
                        spec.features[k - 1].id,
                        spec.features[k - 1].name()
                    ));
                    if ui
                        .small_button(if spec.suppressed.contains(&(k - 1)) {
                            "Включить"
                        } else {
                            "Подавить"
                        })
                        .clicked()
                    {
                        toggle = Some(k - 1)
                    }
                    if let Some(face) = &self.face {
                        ui.menu_button("Сменить опору", |ui| {
                            let sign = if spec.features[k - 1].cut { -1. } else { 1. };
                            let [x, y, z] = face.frame[2].map(|v| sign * v);
                            ui.label(format!(
                                "Грань {} · направление ({x:.3}, {y:.3}, {z:.3})",
                                face.id + 1
                            ));
                            for (world, title) in [
                                (false, "Сохранить локальные размеры"),
                                (true, "Сохранить положение в пространстве"),
                            ] {
                                if ui.button(title).clicked() {
                                    reattach = Some((k - 1, world));
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                    let details = spec.details.iter().take_while(|d| d.after < k).count();
                    if ui.small_button("До").clicked() {
                        preview = Some((k - 1, details))
                    }
                    if ui.small_button("После").clicked() {
                        preview = Some((k, details))
                    }
                });
            }
            for (j, detail) in spec
                .details
                .iter()
                .enumerate()
                .filter(|(_, d)| d.after == k)
            {
                ui.horizontal_wrapped(|ui| {
                    stages::arrows(ui, index, count, detail.id, &mut movement);
                    index += 1;
                    ui.label(format!("#{} · {}", detail.id, detail.title()));
                    if ui.small_button("До").clicked() {
                        preview = Some((k, j))
                    }
                    if ui.small_button("После").clicked() {
                        preview = Some((k, j + 1))
                    }
                    if ui
                        .small_button(if detail.disabled {
                            "Включить"
                        } else {
                            "Подавить"
                        })
                        .clicked()
                    {
                        toggle_detail = Some(j)
                    }
                });
            }
        }
        if let Some((n, m)) = preview {
            self.project.stage_preview = None;
            match spec.stage_at(n, m) {
                Ok(p) => {
                    let (img, _) = view::scene_edges(
                        &[(&p.mesh, true)],
                        Camera {
                            zoom: 1.,
                            ..self.camera
                        },
                        [620, 350],
                        None,
                        None,
                    );
                    let texture =
                        ui.ctx()
                            .load_texture("stage-preview", img, TextureOptions::LINEAR);
                    self.project.stage_preview = Some((
                        Rc::downgrade(&self.doc.parts[i]),
                        texture,
                        format!("Шаг {} из {count} · объём {:.3} мм³", n + m, p.volume),
                    ));
                    self.message.clear();
                }
                Err(e) => self.message = e.to_string(),
            }
        }
        if let Some((source, texture, caption)) = &self.project.stage_preview
            && source.ptr_eq(&Rc::downgrade(&self.doc.parts[i]))
        {
            ui.label(caption);
            let width = ui.available_width().clamp(120., 480.);
            ui.image((texture.id(), vec2(width, width * 350. / 620.)));
            if ui.button("Закрыть просмотр").clicked() {
                self.project.stage_preview = None
            }
        }
        if let Some(j) = toggle_detail
            && let Err(e) = self.suppress_detail(i, j)
        {
            self.message = e.to_string();
        }
        if let Some((k, world)) = reattach
            && let Err(e) = self.change_support(i, k, world)
        {
            self.message = e.to_string();
        }
        if let Some((id, direction)) = movement
            && let Err(e) = self.move_stage(i, id, direction)
        {
            self.message = e.to_string()
        }
        if let Some(k) = toggle
            && let Err(e) = self.suppress_feature(i, k)
        {
            self.message = e.to_string()
        }
        ui.label(&self.message);
        ui.separator();
    }
}
