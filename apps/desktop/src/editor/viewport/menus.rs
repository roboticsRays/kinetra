//! Pointer interactions shared by the tree, scene and status bar.
use super::*;

// egui 0.31 counts quick releases across widgets and buttons. Only pair
// consecutive clicks on the same row or at the same place in the viewport.
pub(in crate::editor) fn local_double_click(
    res: &Response,
    button: PointerButton,
    row: Option<u64>,
) -> bool {
    if !res.clicked_by(button) {
        return false;
    }
    let Some(pos) = res.interact_pointer_pos() else {
        return false;
    };
    let (time, mods) = res.ctx.input(|i| (i.time, i.modifiers));
    let (dist, delay) = res.ctx.options(|o| {
        (
            o.input_options.max_click_dist,
            o.input_options.max_double_click_delay,
        )
    });
    let id = Id::new("cad_last_pointer_click");
    let target = (res.id, row, button);
    let multiple = res.double_clicked_by(button) || res.triple_clicked_by(button);
    res.ctx.data_mut(|data| {
        type Last = ((Id, Option<u64>, PointerButton), Pos2, f64);
        let last = data.get_temp::<Last>(id);
        data.remove::<Last>(id);
        if mods.any() {
            return false;
        }
        if multiple
            && last.is_some_and(|(key, prev, t)| {
                key == target && pos.distance(prev) <= dist && (0.0..=delay).contains(&(time - t))
            })
        {
            return true;
        }
        data.insert_temp(id, (target, pos, time));
        false
    })
}

impl Editor {
    pub(in crate::editor) fn status_display_menu(&mut self, ui: &mut Ui) -> Response {
        let title = match self.camera.style {
            Style::Shaded => "Тонировка",
            Style::Edges => "С рёбрами",
            Style::Wire => "Каркас",
            Style::Hidden => "Скрытые линии",
        };
        let response = ui.button(title);
        // egui 0.31 places every submenu on the right, then clamps it to
        // the screen independently of its parent. Reserve space for both.
        // Adjust the popup anchor only, keeping the button's hit area intact.
        let mut anchor = response.clone();
        let screen = ui.ctx().screen_rect();
        let width = 240. + 300. + ui.spacing().menu_spacing;
        let x = anchor
            .rect
            .left()
            .min(screen.right() - width)
            .max(screen.left());
        // On hover egui additionally subtracts the anchor height from the
        // bottom clamp. A zero-height anchor keeps the menu still.
        anchor.rect =
            Rect::from_min_size(pos2(x, anchor.rect.bottom()), vec2(anchor.rect.width(), 0.));
        let id = ui.make_persistent_id("display_status_menu");
        let mut state = menu::BarState::load(ui.ctx(), id);
        state.bar_menu(&anchor, |ui| self.display_options(ui));
        state.store(ui.ctx(), id);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct Screen {
        ctx: Context,
        editor: Editor,
        size: Vec2,
        scale: f32,
        scene: bool,
        time: f64,
        labels: BTreeMap<String, Rect>,
    }
    impl Screen {
        fn new(scale: f32, scene: bool) -> Result<Self> {
            let mut editor = Editor::new(Studio::new(build(Plate::SAMPLE)?));
            editor.doc = File::load(&home::sample_path("view3d-nested.sldrcad"))?;
            let mut screen = Self {
                ctx: Context::default(),
                editor,
                scale,
                scene,
                time: 0.,
                size: if scene {
                    vec2(520., 360.)
                } else {
                    vec2(1280., 751.)
                },
                labels: Default::default(),
            };
            screen.frame(vec![]);
            screen.frame(vec![]);
            Ok(screen)
        }
        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.12;
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                modifiers: events
                    .iter()
                    .find_map(|e| {
                        if let Event::PointerButton { modifiers, .. } = e {
                            Some(*modifiers)
                        } else {
                            None
                        }
                    })
                    .unwrap_or_default(),
                events,
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(self.scale);
            let out = self.ctx.run(input, |ctx| {
                if self.scene {
                    CentralPanel::default().show(ctx, |ui| self.editor.scene(ui));
                } else {
                    TopBottomPanel::bottom("status").show(ctx, |ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(225.);
                            self.editor.status_display_menu(ui);
                        });
                    });
                }
            });
            assert_eq!(out.pixels_per_point, self.scale);
            self.labels.clear();
            for s in out.shapes {
                if let epaint::Shape::Text(t) = s.shape {
                    self.labels
                        .insert(t.galley.text().to_owned(), t.visual_bounding_rect());
                }
            }
        }
        fn label(&self, name: &str) -> Rect {
            self.labels
                .get(name)
                .copied()
                .unwrap_or_else(|| panic!("{name} absent in {:?}", self.labels.keys()))
        }
        fn click(&mut self, pos: Pos2, button: PointerButton, ctrl: bool) {
            self.frame(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Modifiers {
                        command: ctrl,
                        ctrl,
                        ..Default::default()
                    },
                }]);
            }
            self.frame(vec![]);
            self.frame(vec![]);
        }
    }

    #[test]
    fn fast_independent_clicks_pick_the_second_body_at_three_dpi() -> Result<()> {
        for scale in [1., 1.5, 2.] {
            let mut s = Screen::new(scale, true)?;
            let r = s.editor.nav.scene_frame.unwrap().0;
            let roller = r.center() - vec2(0., r.height() * 0.20);
            let upper = r.center() + vec2(0.16 * r.height(), 0.102 * r.height());
            for (p, body) in [(roller, 2), (upper, 1)] {
                s.frame(vec![Event::PointerMoved(p)]);
                for pressed in [true, false] {
                    s.time -= 0.10;
                    s.frame(vec![Event::PointerButton {
                        pos: p,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }]);
                }
                assert_eq!(s.editor.current_hit().unwrap().body, body);
            }
            assert!(
                s.ctx
                    .input(|i| i.pointer.button_double_clicked(PointerButton::Primary))
            );
        }
        Ok(())
    }

    #[test]
    fn status_style_popup_and_parent_do_not_overlap_at_three_dpi() -> Result<()> {
        for scale in [1., 1.5, 2.] {
            let mut s = Screen::new(scale, false)?;
            s.click(s.label("С рёбрами").center(), PointerButton::Primary, false);
            let parent = s.label("Стиль отображения");
            s.frame(vec![Event::PointerMoved(parent.center())]);
            s.frame(vec![]);
            s.frame(vec![]);
            assert!((s.label("Стиль отображения").center().y - parent.center().y).abs() < 1.);
            let wire = s.label("Каркас");
            assert!(s.label("Размер основных плоскостей").right() + 12. < wire.left());
            assert!(s.label("С невидимыми рёбрами").right() < s.size.x);
            s.click(wire.center(), PointerButton::Primary, false);
            assert_eq!(s.editor.camera.style, Style::Wire);
            assert!(!s.labels.contains_key("Стиль отображения"));
        }
        Ok(())
    }

    #[test]
    fn blank_context_keeps_surface_primary_click_clears_and_ctrl_removes_target() -> Result<()> {
        let mut s = Screen::new(1.5, true)?;
        let r = s.editor.nav.scene_frame.unwrap().0;
        let roller = r.center() - vec2(0., r.height() * 0.20);
        let blank = r.min + vec2(25., 26.);
        let upper = r.center() + vec2(0.16 * r.height(), 0.102 * r.height());
        s.click(roller, PointerButton::Primary, false);
        let h = s.editor.current_hit().unwrap();
        assert_eq!(h.body, 2);
        s.click(blank, PointerButton::Secondary, false);
        assert!(s.editor.nav.candidates.is_empty());
        assert_eq!(s.editor.current_hit().unwrap().point, h.point);
        s.label("Взгляд на");
        let empty = r.right_top() + vec2(-24., 28.);
        s.click(empty, PointerButton::Primary, false);
        s.click(empty, PointerButton::Primary, false);
        assert!(s.editor.current_hit().is_none() && s.editor.selected_bodies().is_empty());
        s.click(roller, PointerButton::Primary, false);
        s.click(upper, PointerButton::Primary, true);
        assert_eq!(s.editor.selected_bodies(), [2, 1]);
        s.click(upper, PointerButton::Primary, true);
        assert_eq!(s.editor.selected_bodies(), [2]);
        assert_eq!(s.editor.doc.selected, Some(2));
        assert!(s.editor.current_hit().is_none() && s.editor.face.is_none());
        Ok(())
    }
    #[test]
    fn right_click_on_component_opens_menu_and_keeps_group() -> Result<()> {
        let mut s = Screen::new(2., true)?;
        s.editor.nav.filter = PickFilter::Component;
        let r = s.editor.nav.scene_frame.unwrap().0;
        let upper = r.center() + vec2(0.16 * r.height(), 0.102 * r.height());
        s.click(upper, PointerButton::Secondary, false);
        assert_eq!(s.editor.selected_bodies(), [0, 1]);
        s.label("Выбор");
        s.editor.nav.filter = PickFilter::Body;
        let lower = r.center() + vec2(0., r.height() * 0.32);
        s.click(lower, PointerButton::Secondary, false);
        assert_eq!(s.editor.selected_bodies(), [0, 1]);
        assert_eq!(s.editor.doc.selected, Some(1));
        assert_eq!(s.editor.nav.candidates.first().unwrap().body, 0);
        Ok(())
    }
}
