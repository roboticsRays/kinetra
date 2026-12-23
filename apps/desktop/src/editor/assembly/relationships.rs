use super::*;
use supports::SupportKey;
#[cfg(test)]
mod tests;
type Pick = (usize, u32);

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Midplanes {
    moving: Option<SupportKey>,
    fixed: SupportKey,
}
impl Midplanes {
    pub(super) fn resolve(&self, a: &Part, b: &Part, x: &mut Ref, y: &mut Ref) -> Result<()> {
        let middle = |p: &Part, r: &mut Ref, key: &SupportKey| -> Result<()> {
            let other = p.reference(key.resolve(p, false)?, false)?;
            if dot(r.n, other.n).abs() < 1. - 1e-7 || dot(sub(other.p, r.p), r.n).abs() < 1e-7 {
                return Err("Для средней плоскости нужны две разные параллельные грани".into());
            }
            r.p = mul(add(r.p, other.p), 0.5);
            Ok(())
        };
        if let Some(key) = &self.moving {
            middle(a, x, key)?
        }
        middle(b, y, &self.fixed)
    }
}

#[derive(PartialEq)]
struct PreviewKey {
    revision: u64,
    faces: [Option<Pick>; 2],
    pivots: [Option<usize>; 2],
    flip: bool,
    offset: f64,
    spin: f64,
    kind: Joint,
    slot: bool,
    plan: Plan,
}

pub(super) struct Relationship {
    cached: Option<PreviewKey>,
    faces: [Option<Pick>; 2],
    pivots: [Option<usize>; 2],
    flip: bool,
    offset: f64,
    spin: f64,
    name: String,
    kind: Joint,
    slot: bool,
    motion: Motion,
    preview: bool,
    error: String,
    snaps: [Option<(Pick, Vec<placed::Snap>)>; 2],
}
impl Relationship {
    fn new() -> Self {
        Self {
            cached: None,
            faces: [None; 2],
            pivots: [None; 2],
            snaps: Default::default(),
            flip: false,
            offset: 0.,
            spin: 0.,
            name: String::new(),
            kind: Rigid,
            slot: false,
            motion: Motion::default(),
            preview: true,
            error: String::new(),
        }
    }
    fn next(&self) -> Option<usize> {
        self.faces.iter().position(Option::is_none)
    }
    pub(super) fn pick(&mut self, k: usize, face: Pick) -> Option<usize> {
        if k >= self.faces.len() {
            return self.next();
        }
        self.faces[k] = Some(face);
        self.pivots[k] = None;
        self.error.clear();
        self.next()
    }
    fn trial(&self, d: &Document, plan: Plan) -> Result<Document> {
        let (i, a) = self.faces[0].ok_or("Выберите подвижную грань")?;
        let (target, b) = self.faces[1].ok_or("Выберите опору")?;
        if i == target {
            return Err("Выберите два разных компонента".into());
        }
        let part = d.parts.get(i).ok_or("Компонент не найден")?;
        let base = d.parts.get(target).ok_or("Опора не найдена")?;
        let mut spec = part.spec.clone();
        let c = &mut spec.component;
        if d.grounded(i) {
            return Err(
                "Первая деталь зафиксирована. Поменяйте детали местами или снимите фиксацию."
                    .into(),
            );
        }
        let parent = base.spec.component.pose;
        let mut m = Mate {
            before: Some(c.pose),
            disabled: false,
            target,
            a,
            b,
            kind: self.kind,
            value: plan.values[0],
            flip: false,
            relative: c.pose.relative(parent),
            supports: None,
            info: placed::JointInfo {
                name: self.name.trim().into(),
                ..Default::default()
            },
        };
        let reference = |body: &Part, id, index: Option<usize>| -> Result<Ref> {
            let center = body
                .reference(id, false)
                .or_else(|_| body.reference(id, true));
            if index.is_none() && center.is_ok() {
                return center;
            }
            let pose = body.spec.component.pose;
            let pivots = body.pivots(id, BASIS[2])?;
            let pivot = pivots
                .get(index.unwrap_or(0))
                .ok_or("Выберите точку привязки")?
                .at;
            let inv = |v: V| pose.r.map(|n| dot(n, v));
            Ok(Ref {
                p: inv(sub(pivot.p, pose.t)),
                n: inv(pivot.n),
            })
        };
        let source = reference(part, a, self.pivots[0])?.world(m.relative);
        let goal = reference(base, b, self.pivots[1])?;
        let n = if self.flip { goal.n } else { mul(goal.n, -1.) };
        Mate::align(&mut m.relative, source, n);
        let point = add(goal.p, mul(goal.n, self.offset));
        m.relative.t = add(m.relative.t, sub(point, source.p));
        m.info.mount = Some(placed::Mount {
            point,
            normal: goal.n,
        });
        m.set_spin(self.spin)?;
        m.info.limits = plan.limits[0];
        m.info.rotation = plan.rotation(self.kind);
        m.info.screw = plan.screw;
        if self.slot {
            m.info.slot = Some(tangent(goal.n));
        }
        if self.kind == Planar {
            m.info.plane = Some(PlaneMotion::new(parent, goal.n).with_plan(plan));
        }
        if self.kind == Spherical {
            m.info.ball = Some(Ball::new(parent).with_plan(plan));
        }
        c.mates.push(m);
        let mut out = d.clone();
        out.parts[i] = Rc::new(part.with_joint_spec(spec)?);
        out.selected = Some(i);
        out.solve_pose(d)?;
        out.check_contacts(d)?;
        Ok(out)
    }
}
impl Editor {
    pub(in crate::editor) fn start_relationship(&mut self) {
        self.assembly.clear();
        self.assembly.open = false;
        self.solo = false;
        self.nav.filter = viewport::PickFilter::Face;
        let mut r = Relationship::new();
        if let Some(h) = self.current_hit().filter(|h| !h.is_cut()) {
            r.faces[0] = Some((h.body, h.id));
        }
        self.assembly.picking = r.next();
        self.assembly.relationship = Some(r);
        self.texture = None;
    }
    pub(super) fn relationship_panel(&mut self, ctx: &Context) {
        let Some(mut r) = self.assembly.relationship.take() else {
            return;
        };
        let mut open = true;
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut apply = false;
        let mut switch = None;
        let mut plan = Some(Plan {
            values: [0.; 3],
            limits: [Limits::default(); 3],
            screw: None,
        });
        let mut sample = None;
        motion::tool_panel(ctx, "Соединение", &mut open, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.link("Соединение по месту").clicked() {
                    switch = Some("inplace");
                }
                if ui.link("Жёсткая группа").clicked() {
                    switch = Some("rigid");
                }
            });
            ui.add(
                TextEdit::singleline(&mut r.name)
                    .hint_text("Имя связи")
                    .char_limit(90)
                    .desired_width(f32::INFINITY),
            );
            ui.separator();
            for (k, title) in ["1. Подвижная", "2. Опора"].iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.assembly.picking == Some(k), *title)
                        .clicked()
                    {
                        self.assembly.picking = Some(k);
                    }
                    if let Some((i, id)) = r.faces[k] {
                        if ui.small_button("×").clicked() {
                            r.faces[k] = None;
                            self.assembly.picking = Some(k);
                        }
                        if i < self.doc.parts.len() {
                            ui.add(
                                eframe::egui::Label::new(format!(
                                    "{} · грань {}",
                                    self.doc.name(i),
                                    id + 1
                                ))
                                .truncate(),
                            );
                        }
                    } else {
                        ui.weak("Выберите грань");
                    }
                });
            }
            for j in 0..2 {
                if let Some((i, id)) = r.faces[j]
                    && let Some(part) = self.doc.parts.get(i)
                {
                    if r.snaps[j].as_ref().is_none_or(|(key, _)| *key != (i, id)) {
                        r.snaps[j] = part.pivots(id, BASIS[2]).ok().map(|pts| ((i, id), pts));
                    }
                    let Some((_, snaps)) = &r.snaps[j] else {
                        continue;
                    };
                    let label = |n: usize| format!("{} · {}", snaps[n].label, n + 1);
                    let name = r.pivots[j]
                        .filter(|&n| n < snaps.len())
                        .map_or_else(|| "Центр грани".to_string(), label);
                    ComboBox::from_id_salt(("joint-snap", j))
                        .width(motion::WIDTH)
                        .selected_text(format!("Привязка {} · {}", j + 1, name))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut r.pivots[j], None, "Центр грани");
                            for (n, s) in snaps.iter().enumerate() {
                                if s.label == "Центр грани" {
                                    continue;
                                }
                                let [x, y, z] = s.at.p;
                                ui.selectable_value(
                                    &mut r.pivots[j],
                                    Some(n),
                                    format!("{}  ({x:.1}, {y:.1}, {z:.1})", label(n)),
                                );
                            }
                        });
                }
            }
            if ui.small_button("Поменять местами").clicked() {
                r.faces.swap(0, 1);
                r.pivots.swap(0, 1);
                self.assembly.picking = r.next();
            }
            ui.separator();
            let ready = r.next().is_none();
            let field = |ui: &mut Ui, label: &str, value: &mut f64, unit: &str| {
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.add(
                        DragValue::new(value)
                            .speed(0.1)
                            .suffix(unit)
                            .range(-1e6..=1e6),
                    );
                });
            };
            field(ui, "Смещение вдоль оси", &mut r.offset, " мм");
            field(ui, "Начальный поворот", &mut r.spin, "°");
            let title = if r.slot {
                "Палец в пазу"
            } else {
                r.kind.label()
            };
            let mut kind = (r.kind, r.slot);
            ComboBox::from_id_salt("joint-kind")
                .selected_text(title)
                .width(motion::WIDTH)
                .show_ui(ui, |ui| {
                    for m in [
                        Rigid,
                        Revolute,
                        Prismatic,
                        Cylindrical,
                        Planar,
                        Spherical,
                        Screw,
                    ] {
                        ui.selectable_value(&mut kind, (m, false), m.label());
                    }
                    ui.selectable_value(&mut kind, (Cylindrical, true), "Палец в пазу");
                });
            if kind != (r.kind, r.slot) {
                (r.kind, r.slot) = kind;
                r.motion = Motion::default();
            }
            if r.kind.is_pair() {
                if r.slot {
                    ui.small("Ход поперёк оси пальца, вращение вокруг неё.");
                }
                plan = r.motion.show(ui, r.kind, None, None, false, ready);
                sample =
                    plan.and_then(|p| r.motion.sample(r.kind, [0.; 3], p, ctx.input(|i| i.time)));
            }
            ui.checkbox(&mut r.flip, "Обратить направление");
            ui.checkbox(&mut r.preview, "Предпросмотр");
            if !r.error.is_empty() {
                ui.colored_label(Color32::DARK_RED, &r.error);
            }
            let (ok, close) = motion::buttons(ui, "Применить", ready && plan.is_some());
            apply = ok;
            cancel |= close;
        });
        if !open || cancel || switch.is_some() {
            self.assembly.clear();
            self.texture = None;
            if let Some(key) = switch {
                self.solid_action(key);
            }
            return;
        }
        let previous = self.assembly.preview.take();
        if r.next().is_none()
            && (apply || r.preview || sample.is_some())
            && let Some(p) = if apply { plan } else { sample.or(plan) }
        {
            let key = PreviewKey {
                revision: self.doc.revision,
                faces: r.faces,
                pivots: r.pivots,
                flip: r.flip,
                offset: r.offset,
                spin: r.spin,
                kind: r.kind,
                slot: r.slot,
                plan: p,
            };
            // Reuse a stationary pose across hover and text input. Apply always
            // solves afresh, including the user-entered joint name.
            if !apply && sample.is_none() && r.cached.as_ref() == Some(&key) && previous.is_some() {
                self.assembly.preview = previous;
                self.assembly.relationship = Some(r);
                return;
            }
            self.assembly.preview_texture = None;
            match r.trial(&self.doc, p) {
                Ok(d) if apply => {
                    self.change(d);
                    return;
                }
                Ok(d) => {
                    r.error.clear();
                    r.cached = Some(key);
                    self.assembly.preview = Some(Box::new(d));
                    if sample.is_some() {
                        ctx.request_repaint();
                    }
                }
                Err(e) => r.error = e.to_string(),
            }
        } else {
            self.assembly.preview_texture = None;
        }
        self.assembly.relationship = Some(r);
    }
}
