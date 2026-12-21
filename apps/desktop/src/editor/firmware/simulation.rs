use super::*;
use solidarcad_firmware::{FIELD, Kind, Robot, Simulation, World};
#[derive(Default)]
pub(super) struct Stage {
    model: Option<Document>,
    pub notice: String,
    arena: bool,
    camera: Camera,
    texture: Option<(Camera, [usize; 2], Vec<u32>, TextureHandle)>,
    tool: usize,
    anchor: Option<Pos2>,
    trail: Vec<solidarcad_firmware::Point>,
}
impl Stage {
    pub fn set_model(&mut self, doc: Document) {
        self.model = Some(doc);
        self.arena = false;
        self.texture = None;
    }
    fn assembly(&mut self, ui: &mut Ui, s: &Scene, sim: Option<&Simulation>) {
        let Some(doc) = &self.model else { return };
        let (r, res) = ui.allocate_exact_size(ui.available_size(), Sense::drag());
        let delta = res.drag_delta();
        if res.dragged_by(PointerButton::Secondary) {
            self.camera.pan[0] += delta.x / r.width().min(r.height()).max(1.);
            self.camera.pan[1] += delta.y / r.width().min(r.height()).max(1.);
        } else if res.dragged() {
            self.camera.rotate(delta.x, delta.y);
        }
        if res.hovered() {
            self.camera
                .scale((ui.input(|i| i.smooth_scroll_delta.y) * 0.002).exp());
        }
        let (size, cam) = motion_frame(r, true, self.camera);
        let mut state = vec![];
        if let Some(sim) = sim {
            for (i, p) in s.parts.iter().enumerate() {
                if p.kind == Kind::Led {
                    state.push(sim.signals.led[i] as u32);
                }
                if p.shaft.is_some() {
                    state.push(
                        if p.kind.dc() {
                            sim.motors[i].angle
                        } else {
                            sim.angles[i]
                        }
                        .to_bits(),
                    );
                }
                if p.kind == Kind::Ws2812b {
                    for &[r, g, b] in sim.pixels(i) {
                        state.push(u32::from_be_bytes([0, r, g, b]));
                    }
                }
            }
        }
        if self
            .texture
            .as_ref()
            .is_none_or(|(c, sz, key, _)| *c != cam || *sz != size || *key != state)
        {
            let electronics = doc.views.modules.meshes(sim.map(|m| (s, m)));
            let mut meshes: Vec<_> = doc
                .parts
                .iter()
                .enumerate()
                .filter(|(i, p)| {
                    !doc.hidden.contains(i) && !doc.join_hidden.contains(&p.spec.model_id)
                })
                .map(|(_, p)| (&p.mesh, false))
                .collect();
            let mut finishes = vec![view::Finish::default(); meshes.len()];
            for (mesh, f) in &electronics {
                meshes.push((mesh, false));
                finishes.push(f.clone());
            }
            let (image, _) = view::scene_finished(&meshes, cam, size, None, None, None, &finishes);
            self.texture = Some((
                cam,
                size,
                state,
                ui.ctx()
                    .load_texture("assembly-live", image, TextureOptions::LINEAR),
            ));
        }
        if let Some((_, _, _, tex)) = &self.texture {
            ui.painter().image(
                tex.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                WHITE,
            );
        }
    }
}
impl Lab {
    pub(super) fn simulation_ui(&mut self, ctx: &Context, refresh: &mut bool, bind: &mut bool) {
        let before = self.scene.clone();
        let stage = &mut self.stage;
        if stage.model.is_none() {
            stage.arena = true;
        }
        SidePanel::right("live-devices").default_width(282.).width_range(235.0..=390.).frame(white(12)).show(ctx,|ui|{
            ScrollArea::vertical().show(ui,|ui|{
                ui.horizontal(|ui|{
                    ui.add_enabled_ui(stage.model.is_some(),|ui|{ui.selectable_value(&mut stage.arena,false,"Сборка 3D");});
                    ui.selectable_value(&mut stage.arena,true,"Полигон");
                });
                if !stage.notice.is_empty(){ui.label(&stage.notice);}
                if let Some(link)=&self.scene.assembly {
                    if ui.button("Обновить вид сборки").on_hover_text(&link.path).clicked(){*refresh=true;}
                }else if ui.button("Привязать к сборке").clicked(){*bind=true;}
                ui.separator();
                if stage.arena { setup(ui,&mut self.scene,&mut stage.tool); }
                else{
                    ui.horizontal(|ui|{
                        if ui.button("Вписать").clicked(){stage.camera=Camera::default();}
                        if ui.button("Сверху").clicked(){stage.camera.look([0.,0.,1.]);}
                    });
                    ui.small("Тяните мышью для вращения, колесо меняет масштаб. Правая кнопка сдвигает вид.");
                }
                ui.separator();
                ui.strong("Устройства");
                let sim=self.sim.as_ref();
                for (i,p) in self.scene.parts.iter_mut().enumerate(){
                    let k=p.kind;
                    let mount=stage.model.as_ref().and_then(|d|{
                        let rack=&d.views.modules;
                        let id=self.scene.assembly.as_ref()?.id;
                        let m=rack.mounts.iter().find(|m|m.circuit==id && p.device==Some(m.device)&&m.kind==bridge::key(k))?;
                        rack.models.get(&m.model)
                    });
                    if !k.dc()&&!k.servo()&&!matches!(k,Kind::Nema17|Kind::Led|Kind::Ws2812b){continue}
                    ui.push_id(i,|ui|{
                        ui.horizontal_wrapped(|ui|{
                            ui.strong(format!("{} · {}",bridge::key(k).to_uppercase(),i+1));
                            if mount.is_none(){ui.small("без STEP");}
                            if k==Kind::Led{
                                let power=sim.map_or(0,|s|s.signals.led[i]);
                                let (r,_)=ui.allocate_exact_size(Vec2::splat(18.),Sense::hover());
                                ui.painter().circle_filled(r.center(),7.,Color32::from_rgb(74+power.min(181),32,35));
                            }else if k.dc(){ui.monospace(format!("{:.0} об/мин",sim.map_or(0.,|s|s.motors[i].rpm)));}
                            else if k.servo()||k==Kind::Nema17{ui.monospace(format!("{:.1}°",sim.map_or(0.,|s|s.angles[i])));}
                        });
                        if k.dc() && stage.arena && self.scene.world.chassis.is_some(){
                            ui.horizontal_wrapped(|ui|{
                                let mut side=p.drive.abs();
                                let mut rev=p.drive<0;
                                ui.selectable_value(&mut side,0,"Свободный");
                                ui.selectable_value(&mut side,1,"Левый");
                                ui.selectable_value(&mut side,2,"Правый");
                                ui.checkbox(&mut rev,"Реверс");
                                p.drive=if rev{-side}else{side};
                            });
                        }
                        if k==Kind::Ws2812b && let Some(s)=sim{
                            ui.horizontal_wrapped(|ui|{for &[r,g,b] in s.pixels(i){
                                let (area,_)=ui.allocate_exact_size(Vec2::splat(11.),Sense::hover());
                                ui.painter().rect_filled(area,2.,Color32::from_rgb(r,g,b));
                            }});
                        }
                        if (k.dc()||k.servo()||k==Kind::Nema17) && let Some(model)=mount && let Ok(g)=model.geometry(){
                            let (mut body,mut axis)=p.shaft.unwrap_or((0,2));
                            ComboBox::from_id_salt("rotor").selected_text(if body==0{"Выбрать тело вала".into()}else{format!("Вал · тело {body}")}).show_ui(ui,|ui|{
                                ui.selectable_value(&mut body,0,"Только индикатор");
                                for (j,piece) in g.pieces.iter().enumerate(){
                                    ui.selectable_value(&mut body,j+1,format!("{} · {}",j+1,piece.name));
                                }
                            });
                            ui.horizontal(|ui|{
                                ui.label("Ось");
                                for (j,label) in ["X","Y","Z"].iter().enumerate(){ui.selectable_value(&mut axis,j,*label);}
                            });
                            p.shaft=(body!=0).then_some((body,axis));
                        }
                        ui.separator();
                    });
                }
                ui.small("Изменения настроек останавливают симуляцию. Сохраните их вместе со схемой.");
            });
        });
        CentralPanel::default()
            .frame(Frame::new().fill(PAPER).inner_margin(12))
            .show(ctx, |ui| {
                if stage.arena {
                    stage.field(ui, &mut self.scene.world, self.sim.as_ref());
                } else {
                    stage.assembly(ui, &self.scene, self.sim.as_ref());
                }
            });
        if before != self.scene {
            if self.scene.check().is_err() {
                self.scene = before;
                self.stage.notice = "Проверьте границы поля и свободное место на старте".into();
            } else {
                self.stage.texture = None;
                self.remember(before);
            }
        }
    }
}

fn setup(ui: &mut Ui, scene: &mut Scene, tool: &mut usize) {
    let w = &mut scene.world;
    if w.chassis.is_none() {
        if ui.add(primary("Настроить шасси")).clicked() {
            w.chassis = Some(Default::default());
            if !w
                .chassis
                .as_ref()
                .unwrap()
                .clear(w.start, w.degrees.to_radians())
            {
                w.start = [500., 300.];
            }
            for (i, m) in scene.parts.iter_mut().filter(|p| p.kind.dc()).enumerate() {
                m.drive = (1 + i % 2) as i8;
            }
        }
        ui.label("Для движения назначьте моторы TT или N20 левому и правому борту.");
        return;
    }
    let c = w.chassis.as_mut().unwrap();
    ui.horizontal(|ui| {
        ui.selectable_value(&mut c.tracks, false, "Колёса");
        ui.selectable_value(&mut c.tracks, true, "Гусеницы");
    });
    Grid::new("drive-sizes").show(ui, |ui| {
        for (label, v, range) in [
            (
                if c.tracks {
                    "Ø звёздочки"
                } else {
                    "Ø колеса"
                },
                &mut c.diameter,
                5.0..=250.,
            ),
            ("Колея", &mut w.gauge, 30.0..=300.),
            ("Длина", &mut c.length, 10.0..=500.),
            ("Ширина", &mut c.width, 10.0..=500.),
        ] {
            ui.label(label);
            ui.add(DragValue::new(v).range(range).suffix(" мм"));
            ui.end_row();
        }
        ui.label("Курс");
        ui.add(
            DragValue::new(&mut w.degrees)
                .range(-360.0..=360.)
                .suffix("°"),
        );
        ui.end_row();
        if c.tracks {
            ui.label("Скольжение");
            ui.add(DragValue::new(&mut c.slip).range(0.0..=0.95).speed(0.01));
            ui.end_row();
        }
    });
    ui.separator();
    ui.strong("Окружение");
    ui.horizontal_wrapped(|ui| {
        for (i, t) in ["Старт", "Блок", "Убрать", "Линия"].iter().enumerate() {
            ui.selectable_value(tool, i, *t);
        }
    });
    ui.small(
        [
            "Щёлкните на поле для переноса старта.",
            "Потяните от одного угла блока к другому.",
            "Щёлкните по препятствию или линии.",
            "Потяните для добавления отрезка трассы.",
        ][*tool],
    );
    ui.horizontal(|ui| {
        if ui.button("Очистить").clicked() {
            c.blocks.clear();
            w.lines.clear();
        }
        if ui.button("Овал").clicked() {
            w.lines = World::default().lines;
        }
    });
}

impl Stage {
    fn field(&mut self, ui: &mut Ui, w: &mut World, sim: Option<&Simulation>) {
        let start = Robot::at_start(w);
        let bot = sim.map_or(&start, |s| &s.robot);
        ui.horizontal_wrapped(|ui| {
            ui.strong("Полигон · 1000 × 600 мм");
            ui.monospace(format!(
                "X {:.0}    Y {:.0}    {:.1}°    путь {:.0} мм",
                bot.pos[0],
                bot.pos[1],
                bot.angle.to_degrees().rem_euclid(360.),
                bot.travel
            ));
            if bot.blocked {
                ui.colored_label(Color32::from_rgb(186, 72, 33), "Контакт");
            }
        });
        let (space, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let scale = (space.width() / FIELD[0])
            .min(space.height() / FIELD[1])
            .max(0.001);
        let rect = Rect::from_center_size(space.center(), vec2(FIELD[0], FIELD[1]) * scale);
        let res = ui.interact(rect, ui.id().with("arena"), Sense::click_and_drag());
        let pos = |[x, y]: [f32; 2]| rect.min + vec2(x, y) * scale;
        let world = |p: Pos2| -> [f32; 2] { ((rect.clamp(p) - rect.min) / scale).into() };
        let paint = ui.painter().with_clip_rect(rect);
        paint.rect_filled(rect, 4., WHITE);
        for x in 0..=20 {
            paint.vline(
                pos([x as f32 * 50., 0.]).x,
                rect.y_range(),
                Stroke::new(1., WASH),
            );
        }
        for y in 0..=12 {
            paint.hline(
                rect.x_range(),
                pos([0., y as f32 * 50.]).y,
                Stroke::new(1., WASH),
            );
        }
        for line in &w.lines {
            paint.add(Shape::line(
                line.iter().copied().map(pos).collect(),
                Stroke::new(w.width * scale, INK),
            ));
        }
        if let Some(c) = &mut w.chassis {
            for &[x, y, a, b] in &c.blocks {
                let r = Rect::from_center_size(pos([x, y]), vec2(a, b) * scale);
                paint.rect_filled(r, 2., Color32::from_rgb(197, 114, 49));
                paint.rect_filled(r.shrink(3.), 2., Color32::from_rgb(252, 186, 97));
            }
            if let Some(p) = res.interact_pointer_pos().or_else(|| {
                res.drag_stopped()
                    .then(|| ui.input(|i| i.pointer.latest_pos()))
                    .flatten()
            }) {
                let end = world(p);
                if res.clicked() && self.tool == 0 {
                    w.start = end;
                }
                if res.clicked() && self.tool == 2 {
                    if let Some(i) = c.blocks.iter().rposition(|&[x, y, a, b]| {
                        (x - end[0]).abs() <= a / 2. && (y - end[1]).abs() <= b / 2.
                    }) {
                        c.blocks.remove(i);
                    } else if let Some(i) = w.lines.iter().rposition(|l| {
                        l.windows(2).any(|s| {
                            solidarcad_firmware::distance(end, s[0], s[1]) <= w.width * 0.5
                        })
                    }) {
                        w.lines.remove(i);
                    }
                }
                if res.drag_started() {
                    self.anchor = ui.input(|i| i.pointer.press_origin());
                }
                if matches!(self.tool, 1 | 3)
                    && let Some(a) = self.anchor
                {
                    let start = world(a);
                    if self.tool == 1 {
                        let r = Rect::from_two_pos(pos(start), pos(end));
                        paint.rect_stroke(r, 2., Stroke::new(2., BLUE), StrokeKind::Inside);
                        if res.drag_stopped() && r.width().min(r.height()) >= 5. * scale {
                            let [x, y] = world(r.center());
                            c.blocks.push([x, y, r.width() / scale, r.height() / scale]);
                        }
                    } else {
                        paint.line_segment(
                            [pos(start), pos(end)],
                            Stroke::new(w.width * scale, BLUE),
                        );
                        if res.drag_stopped() && start != end {
                            w.lines.push(vec![start, end]);
                        }
                    }
                }
            }
        }
        if res.drag_stopped() {
            self.anchor = None;
        }
        if sim.is_none() || sim.is_some_and(|s| s.millis < 2) {
            self.trail.clear();
        }
        if self
            .trail
            .last()
            .is_none_or(|&q| pos(q).distance(pos(bot.pos)) > 2.)
        {
            if self.trail.len() >= 2000 {
                self.trail.drain(..500);
            }
            self.trail.push(bot.pos);
        }
        if self.trail.len() > 1 {
            paint.add(Shape::line(
                self.trail.iter().copied().map(pos).collect(),
                Stroke::new(2., BLUE),
            ));
        }
        let (a, b, tracks) = w.chassis.as_ref().map_or((60., 50., false), |c| {
            (c.length * 0.5, c.width * 0.5, c.tracks)
        });
        let at = |x, y| pos(bot.local(x, y));
        let panel = |x: f32, y: f32, hx: f32, hy: f32, color| {
            paint.add(Shape::convex_polygon(
                vec![
                    at(x - hx, y - hy),
                    at(x + hx, y - hy),
                    at(x + hx, y + hy),
                    at(x - hx, y + hy),
                ],
                color,
                Stroke::NONE,
            ));
        };
        panel(
            0.,
            0.,
            a,
            b,
            if bot.blocked {
                Color32::from_rgb(194, 74, 45)
            } else {
                BLUE
            },
        );
        for sign in [-1., 1.] {
            let y = sign * b * 0.84;
            if tracks {
                panel(0., y, a, b * 0.16, INK);
                for i in 0..12 {
                    panel((i as f32 - 5.5) * a / 6., y, 1.5, b * 0.14, MUTED);
                }
            } else {
                for x in [-0.62, 0.62] {
                    panel(x * a, y, a * 0.25, b * 0.16, INK);
                }
            }
        }
        paint.add(Shape::convex_polygon(
            vec![at(a * 0.7, 0.), at(0., b * 0.36), at(0., -b * 0.36)],
            WHITE,
            Stroke::NONE,
        ));
        for (probe, v) in bot.probes(w).into_iter().zip(bot.sensors) {
            paint.circle_filled(pos(probe), 3., if v > 511 { GREEN } else { WHITE });
        }
        paint.rect_stroke(rect, 4., Stroke::new(1., LINE), StrokeKind::Inside);
    }
}
