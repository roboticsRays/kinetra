//! egui moves focus before dispatching text. Split a burst of native events at
//! focus changes so slow frames cannot send the last digit to the next field.
use super::*;

#[derive(Clone, Default)]
pub(in crate::editor) struct Input {
    pending: Vec<Event>,
    accept: bool,
}
impl Panel {
    pub(in crate::editor) fn prepare_input(&mut self, ctx: &Context, raw: &mut RawInput) {
        let form = self.raw.is_none() && !ctx.memory(|m| m.any_popup_open());
        self.input.prepare(raw, form, form);
    }
}
impl Input {
    pub(in crate::editor) fn scene(&mut self, ctx: &Context, raw: &mut RawInput, active: bool) {
        if active || !self.pending.is_empty() {
            self.prepare(raw, active, false);
            if !self.pending.is_empty() {
                ctx.request_repaint();
            }
        }
    }
    fn prepare(&mut self, raw: &mut RawInput, split: bool, form: bool) {
        let input = self;
        input.accept = false;
        if !raw.focused || raw.events.contains(&Event::WindowFocused(false)) {
            input.pending.clear();
            return;
        }
        let mut events = std::mem::take(&mut input.pending);
        events.append(&mut raw.events);
        if !split {
            raw.events = events;
            return;
        }
        #[derive(PartialEq, Eq, Clone, Copy)]
        enum Group {
            Pointer,
            Edit,
            Focus,
        }
        let mut last = None;
        let mut released = false;
        let mut events = events.into_iter();
        while let Some(event) = events.next() {
            // egui resolves all clicks in one pass against a single hover
            // position. End the pass before moving away from a completed click.
            if released
                && matches!(
                    event,
                    Event::PointerMoved(_) | Event::PointerGone | Event::PointerButton { .. }
                )
            {
                input.pending.push(event);
                input.pending.extend(events);
                break;
            }
            released |= matches!(event, Event::PointerButton { pressed: false, .. });
            let group = match &event {
                Event::PointerButton { .. } => Some(Group::Pointer),
                Event::Key {
                    key: Key::Tab | Key::Enter,
                    pressed: true,
                    ..
                } if form => Some(Group::Focus),
                Event::Key { pressed: true, .. }
                | Event::Text(_)
                | Event::Paste(_)
                | Event::Cut
                | Event::Copy => Some(Group::Edit),
                _ => None,
            };
            if let Some(g) = group {
                if last.is_some_and(|prev| prev != g || g == Group::Focus) {
                    input.pending.push(event);
                    input.pending.extend(events);
                    break;
                }
                last = Some(g);
            }
            if form
                && let Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    repeat,
                    ..
                } = event
            {
                // A form has one default action. Otherwise egui also activates
                // the focused checkbox or button in the same pass.
                input.accept = !repeat;
            } else {
                raw.events.push(event);
            }
        }
    }
}
impl Panel {
    pub(super) fn take_accept(&mut self, ctx: &Context) -> bool {
        if !self.input.pending.is_empty() {
            ctx.request_repaint();
        }
        if !std::mem::take(&mut self.input.accept) {
            return false;
        }
        // Single-line fields and DragValue commit their buffer on lost_focus.
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn press(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: if key == Key::A {
                Modifiers::COMMAND
            } else {
                Modifiers::NONE
            },
        }
    }
    #[test]
    fn fast_edit_does_not_spill_or_toggle_checkbox() {
        let ctx = Context::default();
        let mut p = Panel::new(Op::new("box", None), Target::New, None);
        let mut values = [json!(1), json!(2)];
        let mut reverse = false;
        let mut commits = 0;
        let mut frame = |events: Vec<Event>, focus: bool| {
            let mut raw = RawInput {
                events,
                ..Default::default()
            };
            p.prepare_input(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                if p.take_accept(ctx) {
                    commits += 1;
                }
                CentralPanel::default().show(ctx, |ui| {
                    for (n, v) in values.iter_mut().enumerate() {
                        let id = ui.next_auto_id();
                        field(ui, v, 100.);
                        if focus && n == 0 {
                            ui.memory_mut(|m| m.request_focus(id));
                        }
                    }
                    ui.checkbox(&mut reverse, "Обратить");
                });
            });
        };
        frame(vec![], true);
        frame(
            vec![
                press(Key::A),
                Event::Text("4".into()),
                Event::Text("0".into()),
                press(Key::Tab),
                press(Key::A),
                Event::Paste("2,5".into()),
                press(Key::Tab),
                press(Key::Enter),
            ],
            false,
        );
        for _ in 0..6 {
            frame(vec![], false);
        }
        assert_eq!(values, [json!(40.0), json!(2.5)]);
        assert_eq!(commits, 1);
        assert!(!reverse);
    }
    #[test]
    fn rapid_curve_clicks_keep_their_own_targets() {
        for scene in [false, true] {
            check_targets(scene);
        }
    }
    fn check_targets(scene: bool) {
        let ctx = Context::default();
        let mut p = Panel::new(Op::new("split_body", None), Target::New, None);
        let mut input = Input::default();
        let mut enabled = [true; 3];
        let mut frame = |events: Vec<Event>| {
            let mut raw = RawInput {
                events,
                ..Default::default()
            };
            if scene {
                input.scene(&ctx, &mut raw, true);
            } else {
                p.prepare_input(&ctx, &mut raw);
            }
            let mut points = [Pos2::ZERO; 3];
            let _ = ctx.run(raw, |ctx| {
                assert!(!p.take_accept(ctx));
                CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (i, active) in enabled.iter_mut().enumerate() {
                            let r = ui.selectable_label(*active, format!("l{}", i + 1));
                            points[i] = r.rect.center();
                            if r.clicked() {
                                *active = !*active;
                            }
                        }
                    });
                });
            });
            points
        };
        let [a, b, c] = frame(vec![]);
        let mut events = Vec::new();
        for pos in [c, b] {
            events.push(Event::PointerMoved(pos));
            for pressed in [true, false] {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
        }
        events.push(Event::PointerMoved(a));
        frame(events);
        frame(vec![]);
        frame(vec![]);
        assert_eq!(enabled, [true, false, false]);
    }
    #[test]
    fn scene_paste_and_click_do_not_share_hover_or_swallow_enter() {
        let ctx = Context::default();
        let mut input = Input::default();
        let click = |x| Event::PointerButton {
            pos: pos2(x, 5.),
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        };
        let edit = vec![press(Key::A), Event::Paste("abc".into()), press(Key::Enter)];
        let mut raw = RawInput::default();
        raw.events.push(click(1.));
        raw.events.extend(edit.clone());
        raw.events.push(click(2.));
        input.scene(&ctx, &mut raw, true);
        assert_eq!(raw.events, vec![click(1.)]);
        raw.events.clear();
        input.scene(&ctx, &mut raw, true);
        assert_eq!(raw.events, edit);
        raw.events.clear();
        input.scene(&ctx, &mut raw, false);
        assert_eq!(raw.events, vec![click(2.)]);
        raw.events.push(click(3.));
        input.scene(&ctx, &mut raw, true);
        assert_eq!(input.pending.len(), 1);
        raw.events = vec![Event::WindowFocused(false)];
        input.scene(&ctx, &mut raw, true);
        assert!(input.pending.is_empty());
    }
    #[test]
    fn pointer_then_keyboard_and_multiline() {
        let ctx = Context::default();
        let mut p = Panel::new(Op::new("box", None), Target::New, None);
        let mut raw = RawInput::default();
        raw.events = vec![
            Event::PointerButton {
                pos: pos2(5., 5.),
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            press(Key::A),
            Event::Text("4".into()),
            press(Key::Enter),
        ];
        p.prepare_input(&ctx, &mut raw);
        assert_eq!(raw.events.len(), 1);
        raw.events.clear();
        p.prepare_input(&ctx, &mut raw);
        assert_eq!(raw.events.len(), 2);
        raw.events.clear();
        p.prepare_input(&ctx, &mut raw);
        assert!(p.take_accept(&ctx));
        assert!(raw.events.is_empty());
        p.raw = Some("{}".into());
        raw.events = vec![press(Key::Enter), press(Key::Tab)];
        p.prepare_input(&ctx, &mut raw);
        assert!(!p.take_accept(&ctx));
        assert_eq!(raw.events.len(), 2);
    }
}
