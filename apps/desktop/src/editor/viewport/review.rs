//! Review pins keep a geometric witness. Old files only know a body-local point.
use super::*;
use model3::SavedSurface;
use std::rc::Weak;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) enum Status {
    Open,
    Done,
    Rejected,
}
impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Open => "Открыта",
            Self::Done => "Готово",
            Self::Rejected => "Отклонена",
        }
    }
    fn color(self) -> Color32 {
        match self {
            Self::Open => Color32::from_rgb(192, 111, 12),
            Self::Done => Color32::from_rgb(21, 135, 80),
            Self::Rejected => Color32::from_gray(104),
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) enum Anchor {
    Face(Box<SavedSurface>),
    Local([f64; 3]),
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Note {
    Pin {
        body: u64,
        anchor: Anchor,
        text: String,
        status: Status,
    },
    Legacy(u64, [f64; 3], String),
}
impl Note {
    pub(super) fn body(&self) -> u64 {
        match self {
            Self::Pin { body, .. } | Self::Legacy(body, ..) => *body,
        }
    }
    fn text(&self) -> &str {
        match self {
            Self::Pin { text, .. } | Self::Legacy(_, _, text) => text,
        }
    }
    fn status(&self) -> Status {
        match self {
            Self::Pin { status, .. } => *status,
            Self::Legacy(..) => Status::Open,
        }
    }
    pub(super) fn valid(&self) -> bool {
        self.body() != 0
            && !self.text().trim().is_empty()
            && self.text().chars().count() <= 500
            && match self {
                Self::Pin {
                    anchor: Anchor::Face(s),
                    ..
                } => s.valid(),
                Self::Pin {
                    anchor: Anchor::Local(q),
                    ..
                }
                | Self::Legacy(_, q, _) => q.iter().all(|v| v.is_finite()),
            }
    }
    fn resolve(&self, part: &Part) -> Option<Spot> {
        if self.body() != part.spec.model_id {
            return None;
        }
        match self {
            Self::Pin {
                anchor: Anchor::Face(s),
                ..
            } => {
                let (id, point) = s.resolve(part).ok()?;
                Some(Spot {
                    point,
                    face: Some(id),
                })
            }
            Self::Pin {
                anchor: Anchor::Local(q),
                ..
            }
            | Self::Legacy(_, q, _) => Some(Spot {
                point: part.spec.component.pose.point(*q),
                face: None,
            }),
        }
    }
}
impl Views {
    pub(in crate::editor) fn has_review_anchors(&self) -> bool {
        self.notes.iter().any(|n| matches!(n, Note::Pin { .. }))
    }
}

#[derive(Clone, Copy)]
struct Spot {
    point: [f64; 3],
    face: Option<usize>,
}
struct Cached {
    part: Weak<Part>,
    spot: Option<Spot>,
}

#[derive(Default)]
pub(super) struct Panel {
    pub(super) open: bool,
    hidden: bool,
    filter: Option<Status>,
    chosen: Option<usize>,
    editing: Option<usize>,
    text: String,
    focus: bool,
    placing: bool,
    spots: Vec<Option<Cached>>,
}
impl Panel {
    pub(super) fn reset_selection(&mut self) {
        self.spots.clear();
        self.chosen = None;
        self.cancel();
    }
    fn cancel(&mut self) {
        self.text.clear();
        self.focus = false;
        self.editing = None;
        self.placing = false;
    }
    pub(super) fn close(&mut self) {
        self.open = false;
        self.reset_selection();
    }
    fn accepts(&self, n: &Note) -> bool {
        self.filter.is_none_or(|status| status == n.status())
    }
    fn locate(&mut self, doc: &Document, index: usize) -> Option<(usize, Option<Spot>)> {
        let n = doc.views.notes.get(index)?;
        let row = doc.parts.iter().position(|p| p.spec.model_id == n.body())?;
        let part = &doc.parts[row];
        self.spots.resize_with(doc.views.notes.len(), || None);
        // Parts are immutable. Re-resolve on rebuild, never on every orbit frame.
        let slot = &mut self.spots[index];
        if slot
            .as_ref()
            .is_none_or(|c| !c.part.ptr_eq(&Rc::downgrade(part)))
        {
            *slot = Some(Cached {
                part: Rc::downgrade(part),
                spot: n.resolve(part),
            });
        }
        Some((row, slot.as_ref()?.spot))
    }
}
enum Action {
    Add,
    Edit(usize),
    Rebind(usize),
    Set(usize, Status),
    Remove(usize),
}
impl Editor {
    pub(super) fn review_ready(&self) -> bool {
        self.pull.is_none()
            && self.draft.is_none()
            && !self.picking_plane
            && self.controls.current.is_none()
            && self.controls.mirror.is_none()
            && self.assembly.picking.is_none()
            && self.nav.playback.is_none()
    }
    fn review_anchor(&self) -> Result<(u64, Anchor)> {
        let hit = self.current_hit().ok_or("Укажите поверхность детали")?;
        let part = &self.doc.parts[hit.body];
        let normal = hit.normal.ok_or("Не удалось определить нормаль")?;
        let s = SavedSurface::capture(part, hit.id, hit.point, normal)?;
        Ok((part.spec.model_id, Anchor::Face(Box::new(s))))
    }
    fn change_review(&mut self, action: Action) -> Result<()> {
        if !self.review_ready() {
            return Err("Завершите активную операцию".into());
        }
        let mut d = self.doc.clone();
        let notes = &mut d.views.notes;
        let text = self.nav.review.text.trim();
        let chosen = match action {
            Action::Add => {
                if notes.len() >= 200 {
                    return Err("Допускается до 200 пометок".into());
                }
                let (body, anchor) = self.review_anchor()?;
                notes.push(Note::Pin {
                    body,
                    anchor,
                    text: text.to_owned(),
                    status: Status::Open,
                });
                Some(notes.len() - 1)
            }
            Action::Edit(j) | Action::Rebind(j) | Action::Set(j, _) | Action::Remove(j) => {
                let note = notes.get_mut(j).ok_or("Пометка отсутствует")?;
                match action {
                    Action::Remove(_) => {
                        notes.remove(j);
                        None
                    }
                    Action::Edit(_) => {
                        match note {
                            Note::Legacy(_, _, n) | Note::Pin { text: n, .. } => {
                                *n = text.to_owned()
                            }
                        }
                        Some(j)
                    }
                    Action::Set(_, status) => {
                        match note {
                            Note::Legacy(body, point, text) => {
                                *note = Note::Pin {
                                    body: *body,
                                    anchor: Anchor::Local(*point),
                                    text: text.clone(),
                                    status,
                                }
                            }
                            Note::Pin { status: s, .. } => *s = status,
                        }
                        Some(j)
                    }
                    Action::Rebind(_) => {
                        let (body, anchor) = self.review_anchor()?;
                        *note = Note::Pin {
                            body,
                            anchor,
                            text: note.text().to_owned(),
                            status: note.status(),
                        };
                        Some(j)
                    }
                    Action::Add => unreachable!(),
                }
            }
        };
        if notes.iter().any(|n| !n.valid()) {
            return Err("Введите от 1 до 500 символов".into());
        }
        if *notes != self.doc.views.notes {
            self.commit_view_metadata(d)?;
        }
        self.nav.review.cancel();
        if matches!(action, Action::Add) {
            self.nav.review.filter = None;
            self.nav.review.hidden = false;
        }
        self.nav.review.chosen =
            chosen.filter(|&j| self.nav.review.accepts(&self.doc.views.notes[j]));
        Ok(())
    }
    fn start_review_at(&mut self, r: Rect, pos: Pos2) {
        let hit = self.hits_at(r, pos).ok().and_then(|v| v.first().copied());
        if let Some(hit) = hit.filter(|h| !h.is_cut()) {
            self.nav.picks = None;
            self.select_hit(hit);
            self.nav.review.placing = false;
            self.nav.review.focus = true;
            self.message.clear();
        } else {
            self.nav.review.placing = true;
            self.message = "Щёлкните поверхность детали для пометки".into();
        }
    }
    pub(super) fn review_shortcut(&mut self, r: Rect, at: Option<Pos2>) {
        self.nav.review.open = true;
        self.nav.review.chosen = None;
        if self.nav.review.editing.is_some() {
            self.nav.review.cancel();
        }
        if let Some(pos) = at {
            self.start_review_at(r, pos);
        } else {
            self.nav.review.placing = true;
            self.message = "Щёлкните поверхность детали для пометки".into();
        }
    }
    fn review_select(&mut self, j: usize) {
        let Some((i, Some(spot))) = self.nav.review.locate(&self.doc, j) else {
            return;
        };
        if self.doc.hidden.contains(&i) || self.solo && self.doc.selected != Some(i) {
            return;
        }
        if let Some(face) = spot.face {
            let Ok(b) = self.doc.parts[i].pick_geometry() else {
                return;
            };
            let hit = Hit::surface(i, b, face, spot.point, 0.);
            self.nav.picks = None;
            self.select_hit(hit);
            self.message = format!("{} · {}", self.doc.name(i), hit.caption());
        } else {
            self.pick_group(vec![i]);
        }
    }

    fn review_positions(&mut self, r: Rect) -> Vec<(usize, Pos2, Pos2)> {
        let mut pins = Vec::new();
        if self.nav.review.hidden {
            return pins;
        }
        let Some(proj) = self.scene_projection(r) else {
            return pins;
        };
        for (j, n) in self.doc.views.notes.iter().enumerate() {
            if !self.nav.review.accepts(n) {
                continue;
            }
            let Some((i, Some(spot))) = self.nav.review.locate(&self.doc, j) else {
                continue;
            };
            if self.doc.hidden.contains(&i) || self.solo && self.doc.selected != Some(i) {
                continue;
            }
            let [x, y, _] = proj.point(spot.point.map(|q| q as f32));
            let origin = r.min + vec2(x, y);
            if !r.contains(origin) {
                continue;
            }
            let bounds = r.shrink(14.);
            let mut a = (origin + vec2(16., -22.)).clamp(bounds.min, bounds.max);
            for k in 1..=12 {
                if pins
                    .iter()
                    .all(|&(_, _, p): &(usize, Pos2, Pos2)| p.distance(a) >= 26.)
                {
                    break;
                }
                a = (origin + Vec2::angled(k as f32 * 2.4) * (26. + k as f32 * 4.))
                    .clamp(bounds.min, bounds.max);
            }
            pins.push((j, origin, a));
        }
        pins
    }
    pub(in crate::editor) fn review_click(&mut self, r: Rect, pos: Pos2) -> bool {
        if !self.nav.review.open || !self.review_ready() {
            return false;
        }
        if self.nav.review.placing {
            self.start_review_at(r, pos);
            return true;
        }
        if let Some((j, _, _)) = self
            .review_positions(r)
            .into_iter()
            .rev()
            .find(|(_, _, a)| a.distance(pos) <= 13.)
        {
            self.nav.review.chosen = Some(j);
            self.review_select(j);
            return true;
        }
        false
    }
    pub(super) fn review_pins(&mut self, ui: &Ui, r: Rect) {
        let p = ui.painter_at(r);
        for (j, origin, a) in self.review_positions(r) {
            let n = &self.doc.views.notes[j];
            let selected = self.nav.review.chosen == Some(j);
            let color = if selected { ui.colors().accent } else { n.status().color() };
            p.line_segment([origin, a], Stroke::new(1.6, color));
            p.circle_filled(origin, 2.5, color);
            p.circle_filled(a, if selected { 13. } else { 11. }, color);
            if selected {
                p.circle_stroke(a, 13., Stroke::new(1.5, WHITE));
            }
            p.text(
                a,
                Align2::CENTER_CENTER,
                (j + 1).to_string(),
                FontId::proportional(12.),
                WHITE,
            );
            if ui.rect_contains_pointer(Rect::from_center_size(a, vec2(24., 24.))) {
                p.text(
                    a + vec2(15., 0.),
                    Align2::LEFT_CENTER,
                    n.text(),
                    FontId::proportional(14.),
                    ui.colors().ink,
                );
            }
        }
    }

    pub(super) fn review_window(&mut self, ctx: &Context) {
        let mut open = true;
        let mut action = None;
        let mut select = None;
        let ready = self.review_ready();
        let available = self.current_hit().is_some() && ready;
        Window::new("Пометки 3D")
            .open(&mut open)
            .vscroll(true)
            .default_pos(pos2(22., 160.))
            .default_width(342.)
            .max_height((ctx.screen_rect().height() - 230.).max(200.))
            .show(ctx, |ui| {
                let panel = &mut self.nav.review;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            ready && panel.editing.is_none(),
                            Button::new("Указать на модели   M").selected(panel.placing),
                        )
                        .clicked()
                    {
                        panel.placing = !panel.placing;
                        panel.chosen = None;
                    }
                    ui.checkbox(&mut panel.hidden, "Скрыть метки");
                });
                if panel.placing {
                    ui.small("Щёлкните грань детали. Esc отменяет ввод.");
                } else if let Some(j) = panel.editing {
                    ui.label(format!("Правка пометки {}", j + 1));
                } else if !available {
                    ui.small("Выберите грань или нажмите M над деталью.");
                }
                let input = ui.add(
                    TextEdit::singleline(&mut panel.text)
                        .char_limit(500)
                        .desired_width(f32::INFINITY)
                        .hint_text("Текст пометки"),
                );
                if panel.focus {
                    input.request_focus();
                    panel.focus = false;
                }
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    panel.cancel();
                }
                ui.horizontal_wrapped(|ui| {
                    let ok = ready
                        && (panel.editing.is_some() || available)
                        && !panel.placing
                        && !panel.text.trim().is_empty();
                    let caption = if panel.editing.is_some() {
                        "Применить"
                    } else {
                        "Поставить метку"
                    };
                    if ui.add_enabled(ok, Button::new(caption)).clicked() || (enter && ok) {
                        action = Some(panel.editing.map_or(Action::Add, Action::Edit));
                    }
                    if ui.button("Отмена").clicked() {
                        panel.cancel();
                    }
                    ui.label(format!("{} / 200", self.doc.views.notes.len()));
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    for (filter, label) in [
                        (None, "Все"),
                        (Some(Status::Open), "Открытые"),
                        (Some(Status::Done), "Готовые"),
                        (Some(Status::Rejected), "Отклонённые"),
                    ] {
                        if ui
                            .selectable_value(&mut panel.filter, filter, label)
                            .changed()
                        {
                            panel.chosen = None;
                        }
                    }
                });
                for (j, n) in self.doc.views.notes.iter().enumerate().rev() {
                    if !panel.accepts(n) {
                        continue;
                    }
                    let target = match panel.locate(&self.doc, j) {
                        None => "Тело недоступно",
                        Some((i, _))
                            if self.doc.hidden.contains(&i)
                                || self.solo && self.doc.selected != Some(i) =>
                        {
                            "Скрыта"
                        }
                        Some((_, None)) => "Потеряна привязка",
                        Some((_, Some(Spot { face: None, .. }))) => "Точка детали",
                        Some(_) => "Грань",
                    };
                    let can_select = matches!(target, "Грань" | "Точка детали") && ready;
                    ui.push_id(j, |ui| {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(
                                n.status().color(),
                                format!("{} · {}", j + 1, n.status().label()),
                            );
                            ui.small(format!("B{} · {target}", n.body()));
                        });
                        if ui
                            .selectable_label(panel.chosen == Some(j), n.text())
                            .clicked()
                        {
                            panel.chosen = Some(j);
                            if can_select {
                                select = Some(j);
                            }
                        }
                        if panel.chosen == Some(j) {
                            ui.add_enabled_ui(ready, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if ui.add_enabled(can_select, Button::new("Выбрать")).clicked()
                                    {
                                        select = Some(j);
                                    }
                                    if ui.button("Править").clicked() {
                                        panel.editing = Some(j);
                                        panel.text = n.text().to_owned();
                                        panel.focus = true;
                                        panel.placing = false;
                                    }
                                    if ui
                                        .add_enabled(available, Button::new("Перепривязать"))
                                        .clicked()
                                    {
                                        action = Some(Action::Rebind(j));
                                    }
                                    if ui.button("Удалить").clicked() {
                                        action = Some(Action::Remove(j));
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    for (state, label) in [
                                        (Status::Open, "Открыть снова"),
                                        (Status::Done, "Готово"),
                                        (Status::Rejected, "Отклонить"),
                                    ] {
                                        if n.status() != state && ui.button(label).clicked() {
                                            action = Some(Action::Set(j, state));
                                        }
                                    }
                                });
                            });
                        }
                    });
                }
            });
        if !open {
            self.nav.review.close();
            return;
        }
        if let Some(j) = select {
            self.review_select(j);
        }
        if let Some(a) = action {
            if let Err(e) = self.change_review(a) {
                self.message = e.to_string();
            } else {
                self.message = "Пометки обновлены".into();
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::sets::tests::{pick, sample};
    use super::*;

    #[test]
    fn review_follows_edited_cylinder_after_save_then_reports_lost_surface() -> Result<()> {
        let mut e = sample()?;
        pick(&mut e, 2, [50., 10., 45.], [-1., 0., 0.])?;
        e.nav.review.text = "  Стенка  ".into();
        e.change_review(Action::Add)?;
        assert_eq!(e.current_hit().unwrap().body, 2);
        assert_eq!(e.doc.views.notes[0].text(), "Стенка");
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/34");
        let bytes = e.doc.bytes()?;
        if let Some(dir) = std::env::var_os("PICK_EXAMPLE") {
            std::fs::write(std::path::PathBuf::from(dir).join("Метки.sldrcad"), &bytes)?;
        }
        e.doc = File::restore(serde_json::from_slice(&bytes)?)?;
        let mut spec = e.doc.parts[2].spec.clone();
        let mut expected = [25., 10., 45.];
        for n in 0..2 {
            let (i, spot) = e.nav.review.locate(&e.doc, 0).unwrap();
            assert_eq!(i, 2);
            for (a, b) in spot.unwrap().point.into_iter().zip(expected) {
                assert!((a - b).abs() < 1e-6);
            }
            if n == 0 {
                spec.component.pose.t = [11., 2., -3.];
                spec.base.as_mut().unwrap().args["radius"] = serde_json::json!(7.);
                e.doc.parts[2] = Rc::new(spec.make()?);
                expected = [38., 12., 42.];
            }
        }
        spec.base.as_mut().unwrap().args["base"] = serde_json::json!([21, 10, 35]);
        e.doc.parts[2] = Rc::new(spec.make()?);
        assert!(e.nav.review.locate(&e.doc, 0).unwrap().1.is_none());
        e.clear_model_selection();
        e.review_select(0);
        assert!(e.current_hit().is_none());
        assert!(e.change_review(Action::Rebind(0)).is_err());
        pick(&mut e, 0, [12., 9., 40.], [0., 0., -1.])?;
        e.change_review(Action::Rebind(0))?;
        assert_eq!(e.nav.review.locate(&e.doc, 0).unwrap().0, 0);
        let mut spec = e.doc.parts[0].spec.clone();
        spec.base.as_mut().unwrap().args["height"] = serde_json::json!(14.);
        e.doc.parts[0] = Rc::new(spec.make()?);
        e.doc.reorder_parts(&[2, 0, 1])?;
        e.doc.solve()?;
        e.review_select(0);
        let hit = e.current_hit().unwrap();
        assert_eq!(hit.body, 1);
        for (a, b) in hit.point.into_iter().zip([12., 9., 14.]) {
            assert!((a - b).abs() < 1e-6);
        }
        Ok(())
    }

    #[test]
    fn review_legacy_edit_status_save_undo_delete_and_limits() -> Result<()> {
        let mut e = sample()?;
        let old = serde_json::json!([3, [20., 10., 55.], "Старая"]);
        e.doc.views.notes.push(serde_json::from_value(old.clone())?);
        e.doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert_eq!(serde_json::to_value(&e.doc.views.notes[0])?, old);
        assert!(!e.doc.views.has_review_anchors());
        e.nav.review.text = " ".into();
        assert!(e.change_review(Action::Edit(0)).is_err());
        e.nav.review.text = "а".repeat(501);
        assert!(e.change_review(Action::Edit(0)).is_err());
        assert!(e.undo.is_empty());
        e.nav.review.text = "а".repeat(500);
        e.change_review(Action::Edit(0))?;
        e.change_review(Action::Set(0, Status::Done))?;
        e.doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert_eq!(e.doc.views.notes[0].status().label(), "Готово");
        assert_eq!(e.doc.views.notes[0].text().chars().count(), 500);
        e.change_review(Action::Remove(0))?;
        assert!(e.doc.views.notes.is_empty());
        e.travel(false);
        assert!(e.doc.views.has_review_anchors());
        e.travel(false);
        assert!(!e.doc.views.has_review_anchors());
        e.travel(true);
        assert_eq!(
            e.nav.review.locate(&e.doc, 0).unwrap().1.unwrap().point,
            [20., 10., 55.]
        );
        e.doc.views.notes = vec![e.doc.views.notes[0].clone(); 200];
        e.doc.views.validate()?;
        e.change_review(Action::Set(1, Status::Rejected))?;
        assert!(e.change_review(Action::Add).is_err());
        e.doc.views.notes.push(Note::Legacy(2, [1.; 3], "x".into()));
        assert!(e.doc.views.validate().is_err());
        Ok(())
    }

    #[test]
    fn review_pointer_mark_cancel_visibility_filter_and_pin_pick() -> Result<()> {
        let mut e = sample()?;
        let r = Rect::from_min_size(Pos2::ZERO, vec2(520., 360.));
        let p = r.center() - vec2(0., r.height() * 0.20);
        e.review_shortcut(r, None);
        assert!(e.review_click(r, p));
        assert!(e.nav.review.focus);
        e.nav.review.close();
        assert!(e.undo.is_empty());
        e.review_shortcut(r, Some(p));
        assert!(e.nav.review.focus);
        assert_eq!(e.current_hit().unwrap().body, 2);
        e.nav.review.text = "Указатель".into();
        e.change_review(Action::Add)?;
        e.clear_model_selection();
        let (_, pos, at) = e.review_positions(r)[0];
        assert!((pos - p).length() < 0.1);
        assert!(e.review_click(r, at));
        assert_eq!(e.current_hit().unwrap().body, 2);
        e.nav.review.filter = Some(Status::Open);
        e.change_review(Action::Set(0, Status::Rejected))?;
        assert!(e.review_positions(r).is_empty());
        e.nav.review.filter = Some(Status::Rejected);
        assert_eq!(e.review_positions(r).len(), 1);
        e.nav.review.hidden = true;
        assert!(e.review_positions(r).is_empty());
        e.nav.review.hidden = false;
        e.doc.hidden.push(2);
        assert!(e.review_positions(r).is_empty());
        e.doc.hidden.clear();
        e.pick_group(vec![1]);
        e.solo = true;
        assert!(e.review_positions(r).is_empty());
        e.solo = false;
        e.doc.erase_bodies(&[2])?;
        assert!(e.doc.views.notes.is_empty());
        Ok(())
    }
}
