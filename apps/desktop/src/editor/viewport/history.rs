//! History placement and display-only playback. Neither the session stack
//! nor the real insertion marker is advanced while showing a preview.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Dock {
    #[default]
    Bottom,
    Left,
    UnderBrowser,
    Browser,
}
pub(super) struct Placement {
    dock: Dock,
    width: f32,
    pub(super) collapsed: bool,
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            dock: Dock::Bottom,
            width: 260.,
            collapsed: false,
        }
    }
}
pub(super) struct Playback {
    preview: Document,
    assembly: bool,
    revision: u64,
    position: usize,
    total: usize,
    until: f64,
    frame: Option<(Camera, [usize; 2], TextureHandle)>,
}
impl Playback {
    fn start(doc: &Document, now: f64) -> Result<Self> {
        Self::begin(doc, now, false)
    }
    fn begin(doc: &Document, now: f64, assembly: bool) -> Result<Self> {
        let (position, total) = if assembly {
            doc.build_range()
        } else {
            doc.history_range()
        };
        if total == 0 {
            return Err("В истории ещё нет операций".into());
        }
        let position = position.filter(|&k| k < total).unwrap_or(0);
        let preview = if assembly {
            doc.build_at(position)?
        } else {
            doc.at_marker(position)?.unwrap_or_else(|| doc.clone())
        };
        Ok(Self {
            preview,
            assembly,
            revision: doc.revision,
            position,
            total,
            until: now + 0.5,
            frame: None,
        })
    }
    fn advance(&mut self, doc: &Document, now: f64) -> Result<bool> {
        if self.revision != doc.revision {
            return Ok(false);
        }
        if now < self.until {
            return Ok(true);
        }
        if self.position >= self.total {
            return Ok(false);
        }
        // Never skip a feature after a long rebuild.
        let next = self.position + 1;
        self.preview = if self.assembly {
            doc.build_at(next)?
        } else {
            doc.at_marker(next)?.unwrap_or_else(|| doc.clone())
        };
        self.position = next;
        self.until = now + 0.5;
        self.frame = None;
        Ok(true)
    }
}

impl Editor {
    // A project can be saved before the last mate, with all bodies
    // present. The geometry alone cannot tell the user about this state.
    pub(in crate::editor) fn assembly_marker(&mut self, ui: &mut Ui, r: Rect) {
        if self.doc.views.build.at.is_none()
            || (self.doc.parts.is_empty()
                && self.doc.sketches.is_empty()
                && self.doc.views.active_datums() == 0)
            || self.picking_plane
            || self.pull.is_some()
            || r.width() < 130.
            || r.height() < 150.
            || (self.history_ready()
                && !self.nav.placement.collapsed
                && !(self.nav.placement.dock.in_tree() && self.shell.hide_left))
        {
            return;
        }
        let (Some(k), end) = self.doc.build_range() else {
            return;
        };
        let narrow = r.width() < 390.;
        let caption = if narrow {
            format!("Этап {k}/{end} · В конец")
        } else {
            format!("Этап сборки {k}/{end} · Восстановить")
        };
        let bottom_bar =
            self.nav.toolbar && (self.nav.compact || r.height() < 350. || r.width() < 330.);
        let center = r.center_bottom() - vec2(0., if bottom_bar { 88. } else { 24. });
        let rect = Rect::from_center_size(
            center,
            vec2(
                if narrow {
                    158.0_f32.min(r.width() - 6.)
                } else {
                    248.
                },
                30.,
            ),
        );
        let active = self.history_editable();
        let response = ui.put(
            rect,
            Button::new(RichText::new(caption).strong().color(ui.colors().ink))
                .fill(Color32::from_rgb(255, 244, 206))
                .stroke(Stroke::new(1., Color32::from_rgb(189, 139, 51)))
                .sense(if active {
                    Sense::click()
                } else {
                    Sense::hover()
                }),
        );
        if response
            .on_hover_text(if active {
                "Вернуться к последнему этапу. Отмена — Ctrl+Z"
            } else {
                "Сначала завершите текущую команду"
            })
            .clicked()
            && let Err(err) = self.roll_build(end)
        {
            self.message = err.to_string();
        }
    }
    pub(in crate::editor) fn show_build_controls(&self) -> bool {
        self.doc.views.build.at.is_some()
            || (self.nav.build_mode && matches!(self.doc.build_range(), (Some(_), 1..)))
    }
    pub(in crate::editor) fn history_ready(&self) -> bool {
        self.nav.history && self.draft.is_none() && self.pull.is_none() && !self.picking_plane
    }
    pub(in crate::editor) fn history_editable(&self) -> bool {
        self.model_tool.is_none()
            && self.controls.current.is_none()
            && self.draft.is_none()
            && self.pull.is_none()
            && !self.picking_plane
    }
    pub(in crate::editor) fn history_options(&mut self, ui: &mut Ui) {
        if ui
            .checkbox(&mut self.nav.history, "Шкала истории")
            .changed()
        {
            if !self.nav.history {
                self.nav.play = false;
                self.nav.playback = None;
            } else if self.nav.placement.dock.in_tree() {
                self.shell.hide_left = false;
            }
        }
        ui.separator();
        for (dock, name) in [
            (Dock::Bottom, "Снизу"),
            (Dock::Left, "Слева от дерева"),
            (Dock::UnderBrowser, "Под деревом"),
            (Dock::Browser, "В дереве"),
        ] {
            if ui
                .selectable_label(self.nav.placement.dock == dock, name)
                .clicked()
            {
                self.nav.placement.dock = dock;
                self.nav.history = true;
                if dock.in_tree() {
                    self.shell.hide_left = false;
                }
                ui.close_menu();
            }
        }
        if self.nav.placement.dock != Dock::Bottom {
            ui.horizontal(|ui| {
                ui.label("Ширина");
                ui.add(
                    DragValue::new(&mut self.nav.placement.width)
                        .range(180.0..=560.)
                        .suffix(" пт"),
                );
            });
        }
        if ui
            .checkbox(&mut self.nav.placement.collapsed, "Свернуть шкалу")
            .changed()
        {
            self.nav.history = true;
        }
    }
    pub(super) fn history_header(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let assembly = self.show_build_controls()
                || self.nav.playback.as_ref().is_some_and(|p| p.assembly);
            let (at, end) = if assembly {
                self.doc.build_range()
            } else {
                self.doc.history_range()
            };
            let open = !self.nav.placement.collapsed;
            if ui
                .small_button(if open { "−" } else { "+" })
                .on_hover_text(if open {
                    "Свернуть шкалу"
                } else {
                    "Развернуть шкалу"
                })
                .clicked()
            {
                self.nav.placement.collapsed = open;
            }
            ui.menu_button("История", |ui| self.history_options(ui));
            let running = self.nav.playback.is_some();
            let play = if running { "Стоп" } else { "▶" };
            if ui
                .add_enabled(end > 0 && self.history_editable(), Button::new(play))
                .on_hover_text("Воспроизвести построение от маркера с шагом 0,5 с")
                .clicked()
            {
                self.nav.play = false;
                self.nav.playback = if running {
                    None
                } else {
                    let time = ui.input(|i| i.time);
                    match if assembly {
                        Playback::begin(&self.doc, time, true)
                    } else {
                        Playback::start(&self.doc, time)
                    } {
                        Ok(data) => Some(data),
                        Err(err) => {
                            self.message = err.to_string();
                            None
                        }
                    }
                };
            }
            if !assembly
                && !running
                && self.doc.build_range().1 > 0
                && ui
                    .add_enabled(self.history_editable(), Button::new("Сборка ▶"))
                    .on_hover_text(
                        "Показать вспомогательную геометрию, эскизы, тела, операции и сопряжения",
                    )
                    .clicked()
            {
                self.nav.play = false;
                match Playback::begin(&self.doc, ui.input(|i| i.time), true) {
                    Ok(p) => self.nav.playback = Some(p),
                    Err(e) => self.message = e.to_string(),
                }
            }
            if ui
                .small_button("×")
                .on_hover_text("Закрыть шкалу истории")
                .clicked()
            {
                self.nav.history = false;
                self.nav.playback = None;
                self.nav.play = false;
            }
            if !self.nav.placement.collapsed && self.nav.placement.dock == Dock::Bottom {
                ui.add_enabled_ui(self.history_editable(), |ui| self.scene_history(ui));
            }
            if end > 0 {
                let current = self.nav.playback.as_ref().map(|p| p.position).or(at);
                if let Some(k) = current {
                    ui.small(format!("{k} / {end}"));
                }
            }
        });
    }
    fn history_column(&mut self, ui: &mut Ui, session: bool) {
        // The large desktop theme uses 32-point rows. At 200% the tree
        // and the controls share fewer than 400 points vertically.
        let spacing = ui.spacing_mut();
        spacing.interact_size.y = 18.;
        spacing.button_padding = vec2(4., 1.);
        spacing.item_spacing = vec2(3., 2.);
        let short = ui.available_width() < 212.;
        self.history_header(ui);
        if self.nav.placement.collapsed {
            return;
        }
        ScrollArea::vertical()
            .id_salt("history-column")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    ui.add_enabled_ui(self.history_editable(), |ui| self.scene_history(ui));
                    if session {
                        ui.add_enabled_ui(self.history_editable(), |ui| {
                            ui.menu_button(
                                if short {
                                    "Сеанс"
                                } else {
                                    "История сеанса"
                                },
                                |ui| {
                                    let now = self.undo.len();
                                    let end = now + self.redo.len();
                                    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                                        for j in 0..=end {
                                            if ui
                                                .selectable_label(
                                                    now == j,
                                                    format!("Состояние {j}"),
                                                )
                                                .clicked()
                                            {
                                                for _ in 0..now.abs_diff(j) {
                                                    self.travel(j > now);
                                                }
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                },
                            );
                        });
                    }
                });
                self.timeline_controls(ui, self.nav.placement.dock == Dock::Left);
            });
    }
    pub(super) fn prepare_history(&mut self, ctx: &Context) -> bool {
        if !self.history_ready() {
            self.nav.playback = None;
            self.nav.play = false;
            return false;
        }
        let dock = self.nav.placement.dock;
        if !self.history_editable() || (dock.in_tree() && self.shell.hide_left) {
            self.nav.playback = None;
            self.nav.play = false;
        }
        if self.nav.play && dock == Dock::Bottom {
            let now = ctx.input(|i| i.time);
            if self.redo.is_empty() {
                self.nav.play = false;
            } else if now - self.nav.last_step > 0.6 {
                self.travel(true);
                self.nav.last_step = now;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            self.nav.play = false;
        }
        if dock == Dock::Left {
            let width = if self.nav.placement.collapsed {
                36.
            } else {
                self.nav
                    .placement
                    .width
                    .min((ctx.screen_rect().width() - 740.).clamp(180., 560.))
            };
            SidePanel::left("scene_history_side")
                .resizable(false)
                .exact_width(width)
                .frame(panel_frame(ctx, 6))
                .show(ctx, |ui| {
                    if self.nav.placement.collapsed {
                        if ui
                            .small_button("+")
                            .on_hover_text("Развернуть историю")
                            .clicked()
                        {
                            self.nav.placement.collapsed = false;
                        }
                    } else {
                        self.history_column(ui, true);
                    }
                });
        }
        dock == Dock::Bottom
    }
    pub(in crate::editor) fn tree_width(&self, normal: f32, ctx: &Context) -> f32 {
        if self.history_ready() && self.nav.placement.dock.in_tree() {
            self.nav
                .placement
                .width
                .clamp(222., (ctx.screen_rect().width() - 580.).clamp(222., 560.))
        } else {
            normal
        }
    }
    pub(in crate::editor) fn tree_contents(&mut self, ui: &mut Ui, sketch: bool) {
        let dock = self.nav.placement.dock;
        let inside = self.history_ready() && dock.in_tree();
        if inside && dock == Dock::Browser {
            // Inline history belongs to the tree. No duplicate session timeline.
            let h = (ui.available_height() * 0.48)
                .max(175.)
                .min(ui.available_height() * 0.64);
            ui.scope_builder(
                UiBuilder::new().max_rect(Rect::from_min_size(
                    ui.cursor().min,
                    vec2(ui.available_width(), h),
                )),
                |ui| {
                    self.history_column(ui, false);
                },
            );
            ui.separator();
        }
        let under = inside && dock == Dock::UnderBrowser;
        let h = ui.available_height();
        let bottom = if !under {
            0.
        } else if self.nav.placement.collapsed {
            45.
        } else {
            (h * 0.49).max(212.).min(h * 0.65).min(310.)
        };
        ScrollArea::vertical()
            .id_salt(("left", sketch))
            .max_height((h - bottom).max(35.))
            .auto_shrink([false, !under])
            .show(ui, |ui| {
                if self.draft.as_ref().is_some_and(|d| d.studio.is_some()) {
                    self.studio_list(ui)
                } else {
                    self.tree(ui)
                }
            });
        if under {
            ui.separator();
            self.history_column(ui, true);
        }
    }
    pub(in crate::editor) fn play_history_frame(&mut self, ui: &mut Ui, r: Rect) -> bool {
        if self.nav.playback.is_none() {
            return false;
        }
        if !self.history_ready()
            || !self.history_editable()
            || ui.input(|i| i.key_pressed(Key::Escape))
        {
            self.nav.playback = None;
            return false;
        }
        let tick = ui.input(|i| i.time);
        let Some(data) = self.nav.playback.as_mut() else {
            return false;
        };
        match data.advance(&self.doc, tick) {
            Ok(true) => {}
            other => {
                if let Err(e) = other {
                    self.message = format!("Просмотр остановлен · {e}");
                }
                self.nav.playback = None;
                ui.ctx().request_repaint();
                return false;
            }
        }
        let size = [r.width().max(2.) as usize, r.height().max(2.) as usize];
        if data
            .frame
            .as_ref()
            .is_none_or(|(cam, s, _)| *s != size || *cam != self.camera)
        {
            let bodies = data
                .preview
                .parts
                .iter()
                .enumerate()
                .filter(|(i, _)| !data.preview.hidden.contains(i))
                .map(|(_, p)| (&p.mesh, false))
                .collect::<Vec<_>>();
            if !bodies.is_empty() {
                let cam = Camera {
                    zoom: self.camera.zoom * 1.14,
                    ..self.camera
                };
                let image = view::scene(&bodies, cam, size, None).0;
                data.frame = Some((
                    self.camera,
                    size,
                    ui.ctx()
                        .load_texture("history-preview", image, TextureOptions::LINEAR),
                ));
            }
        }
        if let Some((_, _, tex)) = &data.frame {
            ui.painter().image(
                tex.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        let projection =
            match self
                .sketch_overlay
                .paint(&data.preview, self.camera, None, ui.painter(), r)
            {
                Ok(p) => p,
                Err(e) => {
                    self.message = format!("Просмотр остановлен · {e}");
                    self.nav.playback = None;
                    return false;
                }
            };
        if !self.nav.work.hidden && data.preview.views.active_datums() > 0 {
            data.preview.paint_datum_preview(
                ui.painter(),
                r,
                self.camera,
                self.nav.work.hide_planes,
                projection,
            );
        }
        let stop = ui
            .horizontal_wrapped(|ui| {
                ui.strong(format!(
                    "Просмотр построения · {} / {} · тел {} · эскизов {} · построений {}",
                    data.position,
                    data.total,
                    data.preview.parts.len(),
                    data.preview.sketches.len(),
                    data.preview.views.active_datums()
                ));
                ui.button("Остановить").clicked()
            })
            .inner;
        if stop {
            self.nav.playback = None;
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
        true
    }
}
impl Dock {
    fn in_tree(self) -> bool {
        matches!(self, Self::Browser | Self::UnderBrowser)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_playback_has_one_frame_per_real_change() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-multi-result.sldrcad"))?;
        let mut p = Playback::begin(&d, 0., true)?;
        assert_eq!((p.position, p.total, p.preview.parts.len()), (0, 3, 0));
        for (t, n, sk) in [(0.5, 1, 0), (1., 1, 1), (1.5, 3, 1)] {
            assert!(p.advance(&d, t)?);
            assert_eq!((p.preview.parts.len(), p.preview.sketches.len()), (n, sk));
        }
        assert!(!p.advance(&d, 2.)?);
        Ok(())
    }
    #[test]
    fn saved_build_marker_visible_when_timeline_hidden_or_folded() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.open_project(&home::sample_path("view3d-marker-result.sldrcad"));
        let ctx = Context::default();
        theme(&ctx);
        for scale in [1., 1.5, 2.] {
            ctx.set_pixels_per_point(scale);
            for (history, folded) in [(false, false), (true, true), (true, false)] {
                e.nav.history = history;
                e.nav.placement.collapsed = folded;
                let frame = |e: &mut Editor| {
                    ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1080., 700.))),
                            ..Default::default()
                        },
                        |ctx| e.workbench(ctx),
                    )
                };
                frame(&mut e);
                let out = frame(&mut e);
                let badge=out.shapes.iter().any(|q|matches!(&q.shape, Shape::Text(t) if t.galley.text()=="Этап сборки 2/3 · Восстановить" && q.clip_rect.contains_rect(Rect::from_min_size(t.pos,t.galley.size())) ));
                assert_eq!(
                    badge,
                    !history || folded,
                    "DPI {scale}, folded {folded}, history {history}"
                );
            }
        }
        Ok(())
    }
    #[test]
    fn history_playback_rebuilds_in_order_without_changing_document() -> Result<()> {
        let doc = File::load(&home::sample_path("view3d-sequence.sldrcad"))?;
        let original = doc.bytes()?;
        let mut p = Playback::start(&doc, 1.)?;
        assert_eq!((p.position, p.total), (0, 4));
        let volume = |d: &Document| d.parts.iter().map(|p| p.volume).collect::<Vec<_>>();
        let mut last = volume(&p.preview);
        assert!(last.iter().all(|v| (*v - 8000.).abs() < 1e-4));
        assert!(p.advance(&doc, 1.499)?);
        assert_eq!(p.position, 0);
        for (i, k) in [1, 0, 1, 0].into_iter().enumerate() {
            assert!(p.advance(&doc, 1.5 + 0.5 * i as f64)?);
            assert_eq!(p.position, i + 1);
            let current = volume(&p.preview);
            assert!(current[k] < last[k]);
            assert!((current[1 - k] - last[1 - k]).abs() < 1e-5);
            last = current;
        }
        assert!(!p.advance(&doc, 3.5)?);
        assert!(doc.bytes()? == original);
        let mut paused = doc.at_marker(2)?.unwrap();
        let held = paused.bytes()?;
        let mut p = Playback::start(&paused, 0.)?;
        assert_eq!(p.position, 2);
        assert!(p.advance(&paused, 4.)?);
        assert_eq!(p.position, 3);
        assert!(paused.bytes()? == held);
        paused.revision += 1;
        assert!(!p.advance(&paused, 5.)?);
        Ok(())
    }
    #[test]
    fn build_timeline_display_only_playback() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-mates-result.sldrcad"))?;
        let original = d.bytes()?;
        let mut p = Playback::begin(&d, 0., true)?;
        assert_eq!((p.position, p.total, p.preview.parts.len()), (0, 3, 0));
        for n in 1..=3 {
            assert!(p.advance(&d, n as f64 * 0.5)?);
            assert_eq!(p.preview.parts.len(), n.min(2));
            if n > 1 {
                assert_eq!(p.preview.parts[1].spec.component.mates.len(), n - 2);
            }
        }
        assert!(!p.advance(&d, 2.)?);
        assert!(original == d.bytes()?);
        Ok(())
    }
    #[test]
    fn display_only_split_preview_restores_dependent_bodies() -> Result<()> {
        let doc = File::load(&home::sample_path("view3d-multi-result.sldrcad"))?;
        let mut p = Playback::start(&doc, 0.)?;
        assert_eq!(p.preview.parts.len(), 1);
        assert_eq!(p.preview.deferred.len(), 2);
        assert!(p.advance(&doc, 0.5)?);
        assert_eq!(p.preview.parts.len(), 3);
        assert_eq!(doc.parts.len(), 3);
        assert!(doc.deferred.is_empty());
        Ok(())
    }
    #[test]
    fn narrow_history_stays_in_column_at_all_scales() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.open_project(&home::sample_path("view3d-sequence.sldrcad"));
        e.roll_body(0, 1)?;
        e.nav.history = true;
        let ctx = Context::default();
        theme(&ctx);
        for scale in [1., 1.5, 2.] {
            ctx.set_pixels_per_point(scale);
            for dock in [Dock::Left, Dock::UnderBrowser, Dock::Browser] {
                e.nav.placement.dock = dock;
                for width in [180., 260.] {
                    e.nav.placement.width = width;
                    let limit = if dock == Dock::Left {
                        width
                    } else {
                        width.max(222.)
                    };
                    let frame = |e: &mut Editor| {
                        ctx.run(
                            RawInput {
                                screen_rect: Some(Rect::from_min_size(
                                    Pos2::ZERO,
                                    vec2(1280., 750.),
                                )),
                                ..Default::default()
                            },
                            |ctx| e.workbench(ctx),
                        )
                    };
                    e.nav.placement.collapsed = false;
                    frame(&mut e);
                    let out = frame(&mut e);
                    for name in ["|<", ">|", "1 / 2", "Порядок и группы…", "Пауза построения"]
                    {
                        assert!(out.shapes.iter().any(|q|matches!(&q.shape, Shape::Text(t) if t.galley.text()==name && t.pos.x+t.galley.size().x<=limit+1. && q.clip_rect.contains(t.pos+t.galley.size()*0.5))),"missing or clipped {name}, {scale}, {width}, dock {}",dock as u8);
                    }
                    if dock == Dock::Left {
                        for collapsed in [false, true] {
                            e.nav.placement.collapsed = collapsed;
                            frame(&mut e);
                            let out = frame(&mut e);
                            let border = if collapsed { 36. } else { width };
                            assert!(out.shapes.iter().any(|q|matches!(&q.shape, Shape::Text(t) if t.galley.text()=="Дерево модели" && (t.pos.x-border-13.).abs()<=3.)),"panel width mismatch at {scale}, {width}, {collapsed}");
                        }
                    }
                }
            }
        }
        Ok(())
    }
    #[test]
    fn history_and_ribbon_fit_across_screen_scales() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        let ctx = Context::default();
        theme(&ctx);
        let mut overflow = vec![];
        for (name, assembly) in [("Робот", true), ("view3d-sequence.sldrcad", false)] {
            e.open_project(&home::sample_path(name));
            assert_eq!(e.is_assembly(), assembly, "{}", e.message);
            for (width, scale) in [(1280., 2.), (1440., 1.5), (1440., 1.), (1550., 1.), (1680., 1.), (1706., 1.5), (1800., 1.)] {
                ctx.set_pixels_per_point(scale);
                let mut rect = Rect::NOTHING;
                for _ in 0..2 {
                    let _ = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 750.))),
                            ..Default::default()
                        },
                        |ctx| {
                            TopBottomPanel::top("test-ribbon")
                                .frame(panel_frame(ctx, 6))
                                .show(ctx, |ui| {
                                    rect = ui.scope(|ui| e.model_bar(ui)).response.rect;
                                });
                        },
                    );
                }
                if rect.right() > width - 5. {
                    overflow.push((name, width, rect.right()));
                }
            }
        }

        let bytes = e.doc.bytes()?;
        for dock in [Dock::Bottom, Dock::Left, Dock::UnderBrowser, Dock::Browser] {
            e.nav.history = true;
            e.nav.placement.dock = dock;
            for collapsed in [false, true] {
                e.nav.placement.collapsed = collapsed;
                for _ in 0..2 {
                    let _ = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 750.))),
                            ..Default::default()
                        },
                        |ctx| e.workbench(ctx),
                    );
                }
                let output = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 750.))),
                        ..Default::default()
                    },
                    |ctx| e.workbench(ctx),
                );
                let visible = |s: &str| {
                    output.shapes.iter().any(|q|matches!(&q.shape, Shape::Text(t) if t.galley.text()==s && q.clip_rect.contains(t.pos+t.galley.size()*0.5)))
                };
                assert!(visible(if collapsed { "+" } else { "−" }));
                assert_eq!(visible("История тел"), !collapsed);
                assert_eq!(
                    visible("История сеанса"),
                    !collapsed && matches!(dock, Dock::Left | Dock::UnderBrowser)
                );
                assert!(e.doc.bytes()? == bytes);
            }
        }
        assert!(overflow.is_empty(), "{overflow:?}");
        Ok(())
    }
}
