use super::*;
impl Editor {
    pub(super) fn solid_keys(&mut self, ctx: &Context) {
        if self.joint_interaction() || self.config_panel.is_some() || self.sk_ui.solid.browser.dialog.is_some() || ctx.wants_keyboard_input()
            || self.sk_ui.popup()
            || ctx.memory(|m| m.any_popup_open() || m.top_modal_layer().is_some())
            || self.shell.target.is_some()
            || self.pull.is_some()
            || self.model_tool.is_some()
            || self.sk_ui.solid.direct.is_some()
            || self.controls.current.is_some()
        {
            return;
        }
        for (key, modifiers, id) in [
            (Key::E, Modifiers::NONE, "extrude"),
            (Key::F, Modifiers::NONE, "fillet"),
            (Key::Q, Modifiers::NONE, "press_pull"),
            (Key::J, Modifiers::NONE, "joint"),
            (Key::J, Modifiers::SHIFT, "inplace"),
            (Key::I, Modifiers::NONE, "measure"),
            (Key::A, Modifiers::NONE, "paint"),
            (Key::M, Modifiers::NONE, "move"),
            (Key::F, Modifiers::SHIFT, "facegroups"),
            (Key::N, Modifiers::SHIFT, "colors"),
            (Key::B, Modifiers::COMMAND, "rebuild"),
            (Key::Delete, Modifiers::NONE, "delete"),
            (Key::Space, Modifiers::NONE, "home"),
        ] {
            if ctx.input_mut(|i| {
                i.modifiers.shift == modifiers.shift && i.consume_key(modifiers, key)
            }) {
                self.solid_action(id);
                break;
            }
        }
    }
    pub(in crate::editor) fn solid_action(&mut self, id: &'static str) {
        // Ignore stale command IDs before the generic extra-dialog fallback.
        if matches!(id, "form" | "hole" | "derive" | "relations" | "mate_align" | "mate_angle" | "mate_center" | "mate_tangent") {
            return;
        }
        self.sk_ui.close();
        if !matches!(
            id,
            "home"
                | "top"
                | "front"
                | "right"
                | "iso"
                | "edges_on"
                | "shaded"
                | "wire"
                | "hidden_edges"
                | "commands"
                | "origin_view"
                | "capture"
        ) {
            self.stop_direct();
            self.cancel_body_command();
            self.close_relationship_tools();
            self.assembly.drive = None;
            if self.assembly.joint_angle.is_some() {
                self.assembly.clear();
                self.texture = None;
            }
        }
        match id {
            "drive" => self.start_drive(),
            "joint_angle" => self.start_joint_angle(),
            "capture_position" | "revert_position" => self.position_action(id == "revert_position"),
            "timeline" => self.nav.history ^= true,
            "edit_pull" => {
                if let Some(i) = self.doc.selected {
                    self.begin_pull(Some((i, None)));
                }
            }
            "send_assembly" => self.send_assembly(),
            "make_sheet" => self.create_drawing(),
            "classic" => {
                self.stop_direct();
                self.sk_ui.classic = true;
                self.shell.hide_right = false;
            }
            "advanced" => self.open_optics(),
            "properties" => {
                self.sk_ui.solid.properties ^= true;
                self.shell.hide_right = false;
            }
            "navigator" => {
                self.shell.hide_left = false;
                self.sk_ui.solid.details = true;
            }
            "commands" => self.sk_ui.solid.command = true,
            "as" => self.shell.save_path = Some(self.path.clone()),
            "sketch" => self.choose_plane(),
            "extrude" => self.begin_pull(None),
            "fillet" | "chamfer" => self.begin_finish(id == "fillet"),
            "offset_face" | "shell" => self.start_direct(id),
            k if k=="ucs" || k.starts_with("plane.") || k.starts_with("axis.") || k.starts_with("point.") => {
                self.start_direct(k)
            }
            "revolve" | "sweep" | "loft" | "rib" | "web" | "emboss" | "thread" | "box"
            | "cylinder" | "sphere" | "torus" | "coil" | "pipe" | "bounding_solid" | "mirror"
            | "boundary_fill" | "press_pull" | "draft" | "scale" | "combine" | "replace_face"
            | "split_face" | "split_body" | "move" | "align" | "cell_grid" => {
                self.stop_direct();
                self.last_action = Some(id);
                self.repeat_model();
            }
            "params" => self.sk_command("$params"),
            "config" | "new_config" | "variants" => self.open_configuration(id, None),
            "history" => self.project.history = true,
            "bom" => self.project.table = true,
            "delete" | "exclude" => self.extra_action(id),
            "rebuild" => match self.doc.reparameterize(self.doc.variables.clone()) {
                Ok(doc) => {
                    self.change(doc);
                    self.message = "Модель пересчитана".into();
                }
                Err(e) => self.message = e.to_string(),
            },
            "measure" | "section" | "interference" | "center_of_mass"
            | "curvature_comb" | "curvature_map" | "inspect_draft" | "environment_map"
            | "isocurve" | "zebra" | "accessibility" | "minimum_radius" | "hole_stacks"
            | "colors" | "facegroups" | "named" | "origin_view" | "capture" | "paint" => {
                self.viewport_action(id)
            }
            "library" => self.extra_action(id),
            "joint" => self.start_relationship(),
            "revolute" | "prismatic" | "inplace" => self.joint_action(id),
            "new" | "insert" | "rigid" | "contact_all" | "contacts" | "link" | "study" => self.start_assembly_tool(id),
            "import" => self.show_import(),
            "step" | "stl" | "meshbody" | "exchange" => self.start_exchange(id, None, None),
            "origin" => self.start_direct("point.vertex"),
            "silhouette" => self.begin_silhouette(),
            "pcb" => self.begin_board(),
            "all" | "visible" | "hidden" => {
                self.sk_ui.solid.filter = match id {
                    "visible" => 1,
                    "hidden" => 2,
                    _ => 0,
                }
            }
            "components" | "faces" | "edges" => {
                self.sk_ui.solid.edge = id == "edges";
                self.nav.filter = if id == "components" {
                    viewport::PickFilter::Component
                } else {
                    viewport::PickFilter::Face
                };
                self.clear_model_selection();
            }
            "clear" => {
                self.sk_ui.solid.edge = false;
                self.clear_model_selection();
            }
            "home" => self.go_home(),
            "top" | "front" | "right" | "iso" => self.named_view(match id {
                "top" => "Сверху",
                "front" => "Спереди",
                "right" => "Справа",
                _ => "Изометрия",
            }),
            "edges_on" | "shaded" | "wire" | "hidden_edges" => {
                self.camera.style = match id {
                    "shaded" => view::Style::Shaded,
                    "wire" => view::Style::Wire,
                    "hidden_edges" => view::Style::Hidden,
                    _ => view::Style::Edges,
                }
            }
            _ => self.extra_action(id),
        }
    }
    pub(super) fn solid_dialogs(&mut self, ctx: &Context) {
        if self.sk_ui.solid.command {
            let mut open = true;
            let mut pick = None;
            Window::new("Текстовые команды")
                .open(&mut open)
                .default_width(370.)
                .resizable(false)
                .show(ctx, |ui| {
                    let query = &mut self.sk_ui.solid.query;
                    let res = ui.add(
                        TextEdit::singleline(query)
                            .hint_text("Название команды или идентификатор")
                            .desired_width(f32::INFINITY),
                    );
                    res.request_focus();
                    let q = query.trim().to_lowercase();
                    let mut seen = std::collections::BTreeSet::new();
                    ScrollArea::vertical().max_height(310.).show(ui, |ui| {
                        for &(cmd, g, t) in rows().filter(|v| {
                            v.0.starts_with('%')
                                && (v.2.to_lowercase().contains(&q) || v.0.contains(&q))
                        }) {
                            if !seen.insert(cmd) {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                let a = ui.allocate_exact_size(Vec2::splat(21.), Sense::hover()).0;
                                solid_icon(ui, g, a.center(), 18.);
                                if ui.selectable_label(false, t).clicked()
                                    || seen.len() == 1 && ui.input(|s| s.key_pressed(Key::Enter))
                                {
                                    pick = Some(cmd);
                                }
                            });
                        }
                        if seen.is_empty() {
                            ui.label("Команда не найдена");
                        }
                    });
                });
            self.sk_ui.solid.command = open && pick.is_none();
            if let Some(key) = pick {
                self.sk_ui.solid.query.clear();
                self.sk_command(key);
            }
        }
        self.extra_dialog(ctx);
    }
}
