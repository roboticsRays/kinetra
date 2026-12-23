use super::*;

// These operations need two distinct selections. Choosing a destination must
// never change which part owns the feature, even across component frames.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Reference {
    #[default]
    None,
    Source,
    Destination,
}

fn names(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        "align" => Some(("Исходная точка", "Конечная точка")),
        "mirror" => Some(("Тело", "Плоскость отражения")),
        "replace_face" => Some(("Заменяемая грань", "Целевая поверхность")),
        "split_face" => Some(("Разделяемая грань", "Секущая поверхность")),
        _ => None,
    }
}

impl Panel {
    pub(super) fn begin_reference(&mut self, e: &Editor) {
        if names(self.key()).is_none() {
            return;
        }
        self.live.need_face = false;
        self.live.reference = Reference::Source;
        if let Some(hit) = e.current_hit()
            && self.active == Some(hit.body)
            && (self.key() == "align" || matches!(self.key(),"mirror"|"split_face"|"replace_face") || e.face.is_some())
        {
            if self.key() == "align" {
                let pose = e.doc.parts[hit.body].spec.component.pose;
                self.op.args["from"] = json!(Pose::default().relative(pose).point(hit.point));
            }
            self.live.reference = Reference::Destination;
        } else if self.key() == "mirror" && self.active.is_some() {
            self.live.reference = Reference::Destination;
        }
    }
    pub(super) fn reference_hint(&self) -> Option<&'static str> {
        match (self.live.reference, self.key()) {
            (Reference::None, _) => None,
            (Reference::Source, "align") => Some("Выберите исходную точку на теле"),
            (Reference::Source, "mirror") => Some("Выберите тело для отражения"),
            (Reference::Source, "replace_face"|"split_face") => Some("Выберите исходную грань"),
            (Reference::Destination, "replace_face"|"split_face") => Some("Выберите поверхность другого тела или плоскость"),
            (Reference::Source, _) => Some("Выберите исходную плоскую грань"),
            (Reference::Destination, "align") => Some("Укажите конечную точку на модели"),
            (Reference::Destination, _) => Some("Выберите плоскую грань или задайте плоскость"),
        }
    }
    pub(super) fn reference_fields(&mut self, ui: &mut Ui, e: &Editor) {
        let Some((source, destination)) = names(self.key()) else {
            return;
        };
        if self.guided() || matches!(self.target, Target::Edit(..)) {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.live.reference == Reference::Source, source)
                .clicked()
            {
                self.live.reference = Reference::Source;
            }
            if self.active.is_some()
                && ui
                    .selectable_label(self.live.reference == Reference::Destination, destination)
                    .clicked()
            {
                self.live.reference = Reference::Destination;
            }
            if self.live.reference != Reference::None
                && self.active.is_some()
                && ui.small_button("Ввести вручную").clicked()
            {
                self.live.reference = Reference::None;
            }
        });
        if self.live.reference == Reference::Destination && self.key() != "align" {
            ui.horizontal_wrapped(|ui| {
                for (i, label) in ["XY", "XZ", "YZ"].into_iter().enumerate() {
                    if ui.button(label).clicked() {
                        self.set_reference_plane(
                            e,
                            Profile {
                                plane: i,
                                ..Default::default()
                            }
                            .sketch_frame(),
                        );
                    }
                }
                let planes = e.doc.datum_planes().collect::<Vec<_>>();
                if !planes.is_empty() {
                    ui.menu_button("Плоскости", |ui| {
                        for (title, frame) in planes {
                            if ui.button(title).clicked() {
                                self.set_reference_plane(e, frame);
                                ui.close_menu();
                            }
                        }
                    });
                }
            });
        }
    }
    pub(super) fn set_reference_plane(&mut self, e: &Editor, world: Frame) {
        let Some(i) = self.active else { return };
        let frame = Pose::from_frame(world)
            .relative(e.doc.parts[i].spec.component.pose)
            .frame();
        let key = if self.key() == "replace_face" {
            "target"
        } else {
            "plane"
        };
        self.op.args[key] = json!({"origin":frame[3],"normal":frame[2]});
        self.live.reference = Reference::None;
        self.error.clear();
    }
    pub(super) fn pick_destination(
        &mut self,
        e: &Editor,
        i: usize,
        id: u32,
        at: [f64; 3],
    ) -> Result<()> {
        let src = self.active.ok_or("Выберите исходное тело")?;
        if self.key() == "align" {
            let pose = e.doc.parts[src].spec.component.pose;
            self.op.args["to"] = json!(Pose::default().relative(pose).point(at));
            self.live.reference = Reference::None;
        } else {
            let frame = Support::pick(&e.doc.parts[i].mesh, id)
                .map_err(|_| "Нужна плоская грань")?
                .frame;
            self.set_reference_plane(e, frame);
        }
        Ok(())
    }
}
