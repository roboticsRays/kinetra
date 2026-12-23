use super::*;
mod finish;
mod cap;
type V = [f64; 3];
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct EdgeKey {
    pub(super) ends: [V; 2],
    pub(super) mid: V,
}
impl EdgeKey {
    pub fn from(m: &Mesh, i: usize) -> Result<Self> {
        let pts = m.edges.get(i).ok_or("Ребро не найдено")?;
        if m.display_only_edges || m.seams.get(i) == Some(&true) || pts.len() < 2 {
            return Err("Нужно геометрическое ребро".into());
        }
        let at = |j: usize| {
            let v = pts[j];
            [v.x, v.y, v.z]
        };
        let ends = [at(0), at(pts.len() - 1)];
        let a = at((pts.len() - 1) / 2);
        let b = at(pts.len() / 2);
        Ok(Self {
            ends,
            mid: std::array::from_fn(|k| (a[k] + b[k]) * 0.5),
        })
    }
    fn locate(&self, m: &Mesh) -> Result<usize> {
        let same = |a: V, b: V| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5);
        let [a, b] = self.ends;
        let mut found = None;
        for i in 0..m.edges.len() {
            if let Ok(e) = Self::from(m, i) {
                let [u, v] = e.ends;
                if same(self.mid, e.mid)
                    && ((same(a, u) && same(b, v)) || (same(a, v) && same(b, u)))
                {
                    if found.is_some() {
                        return Err("Ребро неоднозначно. Выберите его заново".into());
                    }
                    found = Some(i);
                }
            }
        }
        found.ok_or_else(|| {
            "Геометрия ребра изменилась. Удалите обработку и выберите ребро заново".into()
        })
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) enum Layout2 {
    Mirror {
        axis: usize,
        offset: f64,
    },
    Grid {
        nx: usize,
        ny: usize,
        du: f64,
        dv: f64,
    },
    Polar {
        count: usize,
        center: Pt,
        angle: f64,
    },
}
impl Layout2 {
    fn name(&self) -> &'static str {
        match self {
            Self::Mirror { .. } => "Зеркало",
            Self::Grid { .. } => "Массив",
            Self::Polar { .. } => "По кругу",
        }
    }
    fn count(&self) -> usize {
        match *self {
            Self::Mirror { .. } => 2,
            Self::Grid { nx, ny, .. } => nx.saturating_mul(ny),
            Self::Polar { count, .. } => count,
        }
    }
    fn instance(&self, f: &Feature, i: usize) -> Result<Feature> {
        let mut op = f.clone();
        if let Self::Polar { .. } = self
            && op.tool == Tool::Rect
        {
            op.points = op.profile().outline();
            op.tool = Tool::Poly;
        }
        op.rules.clear();
        for p in op
            .points
            .iter_mut()
            .chain(op.book.iter_mut().flat_map(|b| b.frame_mut()))
        {
            match *self {
                Self::Mirror { axis, offset } => {
                    if axis > 1 {
                        return Err("Неверная ось".into());
                    }
                    p[axis] = 2. * offset - p[axis];
                }
                Self::Grid { nx, du, dv, .. } => {
                    p[0] += (i % nx) as f64 * du;
                    p[1] += (i / nx) as f64 * dv;
                }
                Self::Polar {
                    count,
                    center: [x, y],
                    angle,
                } => {
                    let step = if (angle.abs() - 360.).abs() < 1e-8 {
                        count
                    } else {
                        count - 1
                    };
                    let (s, c) = (angle.to_radians() * i as f64 / step as f64).sin_cos();
                    let [u, v] = [p[0] - x, p[1] - y];
                    *p = [x + u * c - v * s, y + u * s + v * c];
                }
            }
        }
        Ok(op)
    }
}
#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub(super) enum SizeMode {
    #[default]
    Single,
    Two,
    Angle,
    Variable,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct FinishSettings {
    pub profile: u8,
    pub radii: Option<[f64;7]>,
    pub setback: f64,
    pub stations: [[f64;2];5],
    pub full: bool,
    pub mode: SizeMode,
    pub second: f64,
    pub angle: f64,
    pub flip: bool,
    pub tangent: bool,
    pub corner: bool,
}
impl Default for FinishSettings {
    fn default() -> Self {
        Self {
            profile: 0,
            radii: None,
            setback: 0.,
            stations: [[0.;2];5],
            full: false,
            mode: SizeMode::Single,
            second: 1.,
            angle: 45.,
            flip: false,
            tangent: false,
            corner: false,
        }
    }
}
impl FinishSettings {
    fn fresh() -> Self {
        Self {
            tangent: true,
            ..Default::default()
        }
    }
    fn treatment(self, round: bool, edge: &EdgeKey) -> Result<solidarcad_step::EdgeTreatment> {
        use solidarcad_step::EdgeTreatment::*;
        Ok(match (round, self.mode) {
            (true, SizeMode::Single) if !self.full && (self.profile!=0 || self.setback>0. || self.radii.is_some()) => Advanced {
                g2:self.profile==1,chord:self.profile==2,setback:self.setback,smooth:self.corner,radii:self.radii,
            },
            (_, SizeMode::Single) => Constant {
                round,
                corner: self.corner,
            },
            (true, SizeMode::Variable) => Variable {
                start: edge.ends[usize::from(self.flip)],
                end_radius: self.second,
                stations:self.stations,
            },
            (false, SizeMode::Two) => TwoDistances {
                second: self.second,
                flip: self.flip,
            },
            (false, SizeMode::Angle) => DistanceAngle {
                degrees: self.angle,
                flip: self.flip,
            },
            _ => return Err("Неверный тип обработки ребра".into()),
        })
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) enum Kind {
    Exclude,
    Model(model3::Op),
    Finish {
        round: bool,
        size: f64,
        edges: Vec<EdgeKey>,
        #[serde(default)]
        options: FinishSettings,
    },
    Repeat {
        source: usize,
        layout: Layout2,
    },
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Detail {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub expressions: [String; 4],
    pub after: usize,
    pub kind: Kind,
}
impl Detail {
    pub fn title(&self) -> String {
        match &self.kind {
            Kind::Exclude => "Исключить тело".into(),
            Kind::Model(op) => op.title(),
            Kind::Finish { round, size, .. } => format!(
                "{} · {} мм",
                if *round {
                    "Скругление"
                } else {
                    "Фаска"
                },
                size
            ),
            Kind::Repeat { source, layout } => {
                format!("{} {} × {}", layout.name(), source + 1, layout.count())
            }
        }
    }
    pub fn run(
        &self,
        spec: &Profile,
        mut body: solidarcad_step::Body,
        mesh: &Mesh,
    ) -> Result<(solidarcad_step::Body, f64)> {
        let mut volume = 0.;
        match &self.kind {
            Kind::Exclude => volume = body.volume(1e-8)?,
            Kind::Model(op) => return op.on_stage(spec, self.id, &body, mesh),
            Kind::Finish {
                round,
                size,
                edges,
                options,
            } => {
                if edges.is_empty() || edges.len() > 64 {
                    return Err("Выберите от 1 до 64 рёбер".into());
                }
                let ids = edges
                    .iter()
                    .map(|e| e.locate(mesh))
                    .collect::<Result<Vec<_>>>()?;
                if *round && options.full {
                    return cap::apply(body, mesh, &ids);
                }
                let actual = *size;
                volume = solidarcad_step::finish_contour(
                    &body,
                    &ids,
                    actual,
                    options.treatment(*round, &edges[0])?,
                    options.tangent,
                )?;
            }
            Kind::Repeat { source, layout } => {
                if spec.suppressed.contains(source) {
                    return Err("Подавлен источник массива".into());
                }
                if *source >= self.after || !(2..=64).contains(&layout.count()) {
                    return Err("Нужна исходная операция и от 2 до 64 экземпляров".into());
                }
                let original = &spec.features[*source];
                for i in 1..layout.count() {
                    let copy = layout.instance(original, i)?;
                    (body, volume) = apply_feature(body, &copy)
                        .map_err(|e| format!("Экземпляр {}: {e}", i + 1))?;
                }
            }
        }
        Ok((body, volume))
    }
}
pub(super) fn apply_feature(
    body: solidarcad_step::Body,
    op: &Feature,
) -> Result<(solidarcad_step::Body, f64)> {
    if !op.depth.is_finite()
        || op.depth < 0.001
        || op.points.len() > 512
        || (op.tool != Tool::Poly && op.points.len() != 2)
    {
        return Err("Проверьте контур и глубину операции".into());
    }
    let (tool, _) = if op.pull.is_some() {
        op.pull_tool()?
    } else if let Some(b) = &op.book {
        b.extrude("XY", 0., if op.cut { -op.depth } else { op.depth })?
    } else {
        solidarcad_step::extrude(
            "XY",
            &op.profile().outline(),
            op.tool == Tool::Circle,
            0.,
            if op.cut { -op.depth } else { op.depth },
        )?
    };
    if let Some(p) = &op.pull && p.has_join_inputs() {
        return p.join_bodies(body, tool, op.frame, op.cut);
    }
    solidarcad_step::combine(body, tool, op.frame, op.cut)
}
#[derive(Default)]
pub(super) struct Controls {
    expressions: [String; 4],
    initial: Option<Kind>,
    folded: [bool; 2],
    error: String,
    pub current: Option<Kind>,
    pub mirror: Option<(usize, f64)>,
    pub slot: Option<usize>,
    pub picked: Vec<usize>,
    from_face: Option<u32>,
    station_handles: [modify::Handle;5],
    angle: u32,
    add: bool,
    holes: bool,
    pub dimension: modify::Handle,
    pub second_dimension: modify::Handle,
    finish: finish::Preview,
    pub pixels: Vec<(usize, usize)>,
}
impl Controls {
    fn select_batch(picked: &mut Vec<usize>, ids: Vec<usize>, append: bool, message: &mut String) {
        if !append {
            picked.clear();
        }
        for k in ids {
            if !picked.contains(&k) {
                picked.push(k);
            }
        }
        // The panel owns the live count. A stale message can contradict it.
        message.clear();
    }
    pub fn picking(&self) -> bool {
        matches!(self.current, Some(Kind::Finish { .. })) && self.slot.is_none()
    }
}
impl Editor {
    fn reset_detail(&mut self) {
        self.controls = Controls::default();
        self.texture = None;
        self.face = None;
        self.message.clear();
    }
    pub(super) fn begin_finish(&mut self, round: bool) {
        if self.doc.selected.is_none_or(|i| !self.in_scene(i)) {
            let Some(i) = (0..self.doc.parts.len()).find(|&i| self.in_scene(i)) else {
                self.message = "Нет видимых тел для обработки".into();
                return;
            };
            self.doc.selected = Some(i);
        }
        if let Some(Kind::Finish {
            round: r, options, ..
        }) = &mut self.controls.current
            && self.controls.slot.is_none()
        {
            if *r != round {
                *options = FinishSettings::fresh();
            }
            *r = round;
            self.shell.hide_right = false;
            self.controls.error.clear();
        } else {
            self.open_detail(
                Kind::Finish {
                    round,
                    options: FinishSettings::fresh(),
                    size: 2.,
                    edges: vec![],
                },
                None,
            );
        }
        self.last_action = Some(if round { "fillet" } else { "chamfer" });
    }
    fn open_detail(&mut self, kind: Kind, slot: Option<usize>) {
        self.cancel_model_tool();
        self.shell.hide_right = false;
        let face = self
            .current_hit()
            .map(|h| h.id)
            .or_else(|| self.face.as_ref().map(|f| f.id));
        self.reset_detail();
        self.controls.from_face = face;
        self.controls.angle = 30;
        self.controls.initial = Some(kind.clone());
        self.controls.current = Some(kind);
        self.controls.slot = slot;
    }
    pub(super) fn detail_bar(&mut self, ui: &mut Ui) {
        if self.draft.is_some() {
            return;
        }
        let n = self
            .doc
            .selected
            .map_or(0, |i| self.doc.parts[i].spec.features.len());
        ui.add_enabled_ui(self.doc.selected.is_some(),|ui|{
       bank(ui,"ОБРАБОТКА",|ui|{
       for (name,round) in [("Скругление",true),("Фаска",false)]{
          let active=matches!(self.controls.current,Some(Kind::Finish{round:r,..}) if r==round);
          if tool(ui,if round{"Round"}else{"Bev"},name,active).clicked(){
             self.begin_finish(round);
          }
       }
       });
       bank(ui,"ПРЕОБРАЗОВАНИЕ",|ui|{
       if tool(ui,"Mir","Отразить тело",self.controls.mirror.is_some()).clicked()&&let Some(i)=self.doc.selected{
          self.cancel_model_tool();
          self.shell.hide_right=false;
          self.reset_detail();
          self.controls.mirror=Some((0,self.mirror_default(i,0)));
       }

       for layout in [Layout2::Mirror{axis:0,offset:0.},Layout2::Grid{nx:2,ny:1,du:15.,dv:15.},Layout2::Polar{count:4,center:[0.;2],angle:360.}]{
          let active=matches!(&self.controls.current,Some(Kind::Repeat{layout:l,..}) if l.name()==layout.name());
          let icon=match &layout{Layout2::Mirror{..}=>"Mir",Layout2::Grid{..}=>"Grid2x2",Layout2::Polar{..}=>"Rotate3d"};
          if ui.add_enabled_ui(n>0,|ui|tool(ui,icon,layout.name(),active)).inner.on_disabled_hover_text("Сначала создайте выступ или вырез на грани").clicked(){
             self.open_detail(Kind::Repeat{source:n-1,layout},None);
          }
       }
       });
    });
    }

    fn mirror_default(&self, i: usize, axis: usize) -> f64 {
        self.doc.parts[i]
            .mesh
            .positions
            .iter()
            .map(|p| [p.x, p.y, p.z][axis])
            .fold(f64::NEG_INFINITY, f64::max)
            + 5.
    }
    fn apply_mirror(&mut self, i: usize, axis: usize, offset: f64) -> Result<()> {
        if self.doc.parts[i].spec.has_model() {
            return Err("Для этой детали используйте отражение в группе Тела".into());
        }
        if self.doc.parts.len() >= 100 {
            return Err("Предел проекта — 100 тел".into());
        }
        let mut mirrored = reflected(&self.doc.parts[i].spec, axis, offset);
        mirrored.component.name = format!("{} · зеркало", self.doc.name(i));
        mirrored.component.code.clear();
        mirrored.component.mates.clear();
        mirrored.component.pose.reflected(axis, offset);
        mirrored.component.fixed = false;
        let p = mirrored.make()?;
        let mut doc = self.doc.clone();
        doc.selected = Some(doc.parts.len());
        doc.parts.push(Rc::new(p));
        self.change(doc);
        self.message = "Зеркальная копия создана".into();
        Ok(())
    }
    fn restore_settings(&mut self, i: usize) {
        if self.controls.mirror.is_some() {
            self.controls.mirror = Some((0, self.mirror_default(i, 0)));
        }
        let ctl = &mut self.controls;
        ctl.error.clear();
        ctl.folded = [false; 2];
        ctl.angle = 30;
        ctl.add = false;
        ctl.holes = false;
        if let Some(k) = ctl.slot {
            if let Some(saved) = self.doc.parts[i].spec.details.get(k) {
                ctl.current = Some(saved.kind.clone());
                ctl.expressions = saved.expressions.clone();
            }
        } else {
            ctl.expressions = Default::default();
            if let Some(Kind::Finish { size, options, .. }) = &mut ctl.current {
                *size = 2.;
                *options = FinishSettings::fresh();
            } else {
                ctl.current = ctl.initial.clone();
            }
        }
    }
    pub(super) fn detail_panel(&mut self, ui: &mut Ui, i: usize) {
        let (glyph, title) = match &self.controls.current {
            Some(Kind::Finish { round: true, .. }) => ("Round", "Скругление"),
            Some(Kind::Finish { round: false, .. }) => ("Bev", "Фаска"),
            Some(Kind::Repeat { layout, .. }) => (
                match layout {
                    Layout2::Mirror { .. } => "Mir",
                    Layout2::Polar { .. } => "Rotate3d",
                    Layout2::Grid { .. } => "Grid2x2",
                },
                layout.name(),
            ),
            _ => ("Mir", "Отразить тело"),
        };
        let mut form = settings::Form::begin(ui, glyph, title, !self.controls.error.is_empty());
        if form.reset {
            self.restore_settings(i);
        }
        form.body(ui, ("detail", title), |ui| self.detail_settings(ui, i));
        self.preview_finish(i, ui.ctx());
        let enabled = (!self.controls.picking() || !self.controls.picked.is_empty())
            && !self.controls.finish.invalid();
        form.finish(ui, enabled, &self.controls.error);
        if form.cancel {
            self.reset_detail();
        } else if form.apply {
            let result = if let Some((axis, offset)) = self.controls.mirror {
                self.apply_mirror(i, axis, offset)
            } else {
                self.apply_detail(i)
            };
            if let Err(e) = result {
                self.controls.error = e.to_string();
                ui.ctx().request_repaint();
            }
        }
    }
    fn detail_settings(&mut self, ui: &mut Ui, i: usize) {
        if let Some((mut axis, mut offset)) = self.controls.mirror {
            if settings::section(ui, "Параметры", &mut self.controls.folded[0]) {
                let old = axis;
                settings::field(ui, "Плоскость", |ui| {
                    settings::combo(
                        ui,
                        "mirror-plane",
                        &mut axis,
                        &[(0, "YZ", true), (1, "XZ", true), (2, "XY", true)],
                    );
                });
                if axis != old {
                    offset = self.mirror_default(i, axis);
                }
                settings::number(
                    ui,
                    ["Смещение X", "Смещение Y", "Смещение Z"][axis],
                    &mut offset,
                    false,
                    false,
                    true,
                );
                self.controls.mirror = Some((axis, offset));
            }
            if settings::section(ui, "Результат", &mut self.controls.folded[1]) {
                ui.label("Независимое тело со своей историей. Копии могут пересекаться.");
            }
            return;
        }
        let spec = &self.doc.parts[i].spec;
        let ctl = &mut self.controls;
        let Some(kind) = ctl.current.as_mut() else {
            return;
        };
        match kind {
            Kind::Model(_) | Kind::Exclude => return,
            Kind::Finish {
                round,
                size,
                edges,
                options,
            } => {
                let mut show = !ctl.finish.hidden;
                if ui.checkbox(&mut show,"Предпросмотр на модели").changed() { ctl.finish.hidden = !show; }
                if *round {
                    if ui.checkbox(&mut options.full,"Полное скругление").changed() {
                        options.mode=SizeMode::Single;
                        options.tangent=!options.full;
                        options.corner=false;
                        options.radii=None;
                        if ctl.slot.is_none(){ctl.picked.clear();}
                        ctl.error.clear();
                    }
                    if options.full {
                        ui.label("Выберите плоский торец между двумя стенками. Для другой пары наведите указатель ближе к общему ребру.");
                        if ctl.picked.len()==2 || ctl.slot.is_some(){
                            ui.colored_label(BLUE,format!("Радиус в середине · {:.3} мм",*size));
                        }
                        return;
                    }
                }
                if settings::section(ui, "Рёбра", &mut ctl.folded[0]) {
                    let n = if ctl.slot.is_none() {
                        ctl.picked.len()
                    } else {
                        edges.len()
                    };
                    settings::field(ui, "Выбор", |ui| {
                        if ctl.slot.is_some() {
                            ui.colored_label(BLUE, format!("Рёбер · {n}"));
                            return;
                        }
                        ui.visuals_mut().widgets.inactive.weak_bg_fill = PALE;
                        ui.visuals_mut().widgets.inactive.bg_stroke =
                            Stroke::new(1., Color32::from_rgb(159, 199, 255));
                        let text = if n == 0 {
                            "Выбрать рёбра".to_owned()
                        } else {
                            format!("Выбрано · {n}")
                        };
                        let clear = if n == 0 { 0. } else { 31. };
                        ComboBox::from_id_salt("edges").width(ui.available_width()-clear).truncate()
                            .selected_text(RichText::new(text).color(BLUE)).show_ui(ui,|ui|{
                        ui.set_max_width(235.);
                        ui.checkbox(&mut ctl.add,"Добавить к выбору");
                        ui.checkbox(&mut ctl.holes,"С отверстиями");
                        ui.horizontal(|ui|{
                            ui.label("Порог");
                            ui.add(DragValue::new(&mut ctl.angle).range(1..=179).suffix("°"));
                        });
                        let edge=ctl.picked.last().copied();
                        let face=ctl.from_face;
                        for (key,label,ready) in [
                            ("select.boundary","Граница грани",face.is_some()),
                            ("select.sharp_edges","Острые рёбра",true),
                            ("select.edge_loop","Замкнутый контур",edge.is_some()),
                            ("select.parallel_edges","Параллельные",edge.is_some()),
                        ] {
                            if ui.add_enabled(ready,Button::new(label)).clicked(){
                                match self.doc.select_edges(i,key,edge,face,ctl.angle,ctl.holes) {
                                    Ok(ids)=>{
                                        options.radii=None;
                                        Controls::select_batch(&mut ctl.picked, ids, ctl.add, &mut self.message);
                                        self.texture=None;ctl.error.clear();
                                    }
                                    Err(err)=>ctl.error=err.to_string()
                                }
                                ui.close_menu();
                            }
                        }
                        ui.small("Для контура и параллельных рёбер щёлкните по ребру.");

                        });
                        if n > 0
                            && ui
                                .add_sized([26., ui.spacing().interact_size.y], Button::new("×"))
                                .on_hover_text("Снять выбор рёбер")
                                .clicked()
                        {
                            Controls::select_batch(
                                &mut ctl.picked,
                                vec![],
                                false,
                                &mut self.message,
                            );
                            options.radii=None;
                            ctl.error.clear();
                            self.texture = None;
                        }
                    });
                    if ctl.slot.is_none() {
                        ui.label(
                            RichText::new(
                                "Выберите рёбра или грань целиком. Повторный щелчок снимает выбор.",
                            )
                            .color(MUTED)
                            .size(13.),
                        );
                    }
                }
                if settings::section(ui, "Параметры", &mut ctl.folded[1]) {
                    settings::field(ui, "Тип", |ui| {
                        if *round {
                            settings::combo(
                                ui,
                                "fillet-mode",
                                &mut options.mode,
                                &[
                                    (SizeMode::Single, "Постоянный радиус", true),
                                    (SizeMode::Variable, "Переменный радиус", true),
                                ],
                            );
                        } else {
                            settings::combo(
                                ui,
                                "chamfer-mode",
                                &mut options.mode,
                                &[
                                    (SizeMode::Single, "Равные отступы", true),
                                    (SizeMode::Two, "Два отступа", true),
                                    (SizeMode::Angle, "Отступ и угол", true),
                                ],
                            );
                        }
                    });
                    if options.mode != SizeMode::Variable {
                        if options.radii.is_none(){ui.checkbox(&mut options.tangent, "Цепочка касательных");}
                    }
                    settings::field(
                        ui,
                        match options.mode {
                            SizeMode::Variable => "В начале",
                            SizeMode::Two => "Отступ 1",
                            SizeMode::Single if *round && options.profile==2 => "Длина хорды",
                            _ if *round => "Радиус",
                            _ => "Отступ",
                        },
                        |ui| {
                            settings::measure(
                                ui,
                                ui.max_rect(),
                                size,
                                true,
                                "мм",
                                1.,
                                0.001..=10000.,
                            );
                        },
                    );
                    match options.mode {
                            SizeMode::Single => {
                            if *round {
                                options.round_options(ui,*size);
                                let n=if ctl.slot.is_some(){edges.len()}else{ctl.picked.len()};
                                if (2..=8).contains(&n) || options.radii.is_some(){
                                    let mut on=options.radii.is_some();
                                    if ui.checkbox(&mut on,"По размеру на каждое ребро").changed(){
                                        options.radii=on.then_some([*size;7]);
                                        if on{options.tangent=false;}
                                    }
                                    if let Some(values)=&mut options.radii{
                                        ui.small("Основной размер относится к первому ребру.");
                                        for (i,v) in values.iter_mut().take(n.saturating_sub(1)).enumerate(){
                                            settings::field(ui,&format!("Ребро {}",i+2),|ui|settings::measure(ui,ui.max_rect(),v,true,"мм",1.,0.001..=10000.));
                                        }
                                    }
                                }
                            }
                            if !*round || options.profile==0 {ui.checkbox(
                                &mut options.corner,
                                if *round {
                                    "Плавный переход в углах"
                                } else {
                                    "Срезать углы"
                                },
                            );}
                        }
                        SizeMode::Variable | SizeMode::Two => {
                            settings::field(
                                ui,
                                if *round {
                                    "В конце"
                                } else {
                                    "Отступ 2"
                                },
                                |ui| {
                                    settings::measure(
                                        ui,
                                        ui.max_rect(),
                                        &mut options.second,
                                        true,
                                        "мм",
                                        1.,
                                        0.001..=10000.,
                                    );
                                },
                            );
                        }
                        SizeMode::Angle => settings::field(ui, "Угол", |ui| {
                            settings::measure(
                                ui,
                                ui.max_rect(),
                                &mut options.angle,
                                true,
                                "°",
                                1.,
                                0.1..=179.9,
                            );
                        }),
                    }
                    if options.mode==SizeMode::Variable {options.station_fields(ui,*size);}
                    if options.mode != SizeMode::Single {
                        ui.checkbox(
                            &mut options.flip,
                            if *round {
                                "Поменять концы"
                            } else {
                                "Поменять стороны"
                            },
                        );
                    }
                }
            }
            Kind::Repeat { source, layout } => {
                if settings::section(ui, "Исходная операция", &mut ctl.folded[0]) {
                    let count = ctl
                        .slot
                        .map(|k| spec.details[k].after)
                        .unwrap_or(spec.features.len());
                    let name = |j: usize| {
                        let f = &spec.features[j];
                        format!("{} {} · {} мм", f.name(), j + 1, f.depth)
                    };
                    settings::field(ui, "Элемент", |ui| {
                        ComboBox::from_id_salt("seed")
                            .width(ui.available_width())
                            .truncate()
                            .selected_text(if *source < count {
                                name(*source)
                            } else {
                                "Выбрать".into()
                            })
                            .show_ui(ui, |ui| {
                                for j in 0..count {
                                    ui.selectable_value(source, j, name(j));
                                }
                            });
                    });
                }
                if settings::section(ui, "Параметры", &mut ctl.folded[1]) {
                    ui.small("Координаты эскиза U, V");
                    match layout {
                        Layout2::Mirror { axis, offset } => {
                            settings::field(ui, "Линия", |ui| {
                                settings::combo(
                                    ui,
                                    "mirror-axis",
                                    axis,
                                    &[(0, "U", true), (1, "V", true)],
                                )
                            });
                            settings::number(ui, "Смещение", offset, false, false, true);
                        }
                        Layout2::Grid { nx, ny, du, dv } => {
                            for (axis, n, step) in [("U", nx, du), ("V", ny, dv)] {
                                settings::count(ui, &format!("Количество {axis}"), n, 1);
                                settings::number(
                                    ui,
                                    &format!("Шаг {axis}"),
                                    step,
                                    false,
                                    false,
                                    true,
                                );
                            }
                        }
                        Layout2::Polar {
                            count,
                            center,
                            angle,
                        } => {
                            settings::count(ui, "Количество", count, 2);
                            settings::field(ui, "Полный угол", |ui| {
                                settings::measure(
                                    ui,
                                    ui.max_rect(),
                                    angle,
                                    false,
                                    "°",
                                    1.,
                                    -360.0..=360.0,
                                )
                            });
                            settings::number(ui, "Центр U", &mut center[0], false, false, true);
                            settings::number(ui, "Центр V", &mut center[1], false, false, true);
                        }
                    }
                    ui.label(format!("Всего с исходной · {}", layout.count()));
                }
            }
        }
        ui.collapsing("Формулы документа", |ui| {
            let fields: &[&str] = match &*kind {
                Kind::Model(_) | Kind::Exclude => &[],
                Kind::Finish { .. } => &["Радиус или фаска"],
                Kind::Repeat { layout, .. } => match layout {
                    Layout2::Grid { .. } => &["Количество U", "Количество V", "Шаг U", "Шаг V"],
                    Layout2::Mirror { .. } => &["Смещение"],
                    Layout2::Polar { .. } => &["Количество", "Угол", "Центр U", "Центр V"],
                },
            };
            for (name, t) in fields.iter().zip(&mut ctl.expressions) {
                settings::field(ui, name, |ui| {
                    ui.add(
                        TextEdit::singleline(t)
                            .desired_width(f32::INFINITY)
                            .hint_text("Формула"),
                    );
                });
            }
        });
    }
    fn detail_spec(&self, i: usize) -> Result<Profile> {
        let mut spec = self.doc.parts[i].spec.clone();
        let mut kind = self.controls.current.clone().ok_or("Выберите операцию")?;
        if let Some(k) = self.controls.slot {
            spec.details[k].expressions = self.controls.expressions.clone();
            spec.details[k].kind = kind;
        } else {
            if let Kind::Finish { edges, .. } = &mut kind {
                *edges = self
                    .controls
                    .picked
                    .iter()
                    .map(|&id| EdgeKey::from(self.doc.parts[i].local(), id))
                    .collect::<Result<Vec<_>>>()?;
            }
            spec.insert_detail(Detail {
                id: 0,
                disabled: false,
                expressions: self.controls.expressions.clone(),
                after: spec.features.len(),
                kind,
            });
        }
        Ok(spec)
    }
    pub(in crate::editor) fn apply_detail(&mut self, i: usize) -> Result<()> {
        self.replace_part(i, self.detail_spec(i)?)
    }
    pub(super) fn replace_part(&mut self, i: usize, spec: Profile) -> Result<()> {
        let part = spec.make()?;
        let mut doc = self.doc.clone();
        doc.parts[i] = Rc::new(part);
        doc.selected = Some(i);
        doc.solve()?;
        self.change(doc);
        self.message = "Операция выполнена".into();
        Ok(())
    }
    pub(super) fn detail_action(&mut self, i: usize, k: usize, remove: bool) -> Result<()> {
        let mut spec = self.doc.parts[i].spec.clone();
        if remove {
            if self.preview_tree_removal([spec.model_id, spec.details[k].id])? {
                return Ok(());
            }
            spec.before_remove(spec.details[k].id);
            spec.details.remove(k);
            self.replace_part(i, spec)
        } else {
            if matches!(spec.details[k].kind, Kind::Exclude) {
                self.toggle_history_step([spec.model_id, spec.details[k].id])?;
                return Ok(());
            }
            self.focus_operation(i);
            if let Kind::Model(op) = spec.details[k].kind.clone() {
                self.edit_model(i, Some(k), op);
                return Ok(());
            }
            self.open_detail(spec.details[k].kind.clone(), Some(k));
            self.controls.expressions = spec.details[k].expressions.clone();
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> Profile {
        Profile {
            tool: Tool::Rect,
            points: vec![[-50., -32.], [50., 32.]],
            depth: 10.,
            ..Default::default()
        }
    }
    #[test]
    fn edge_batch_and_clear_reset_stale_status() {
        let mut picked = vec![3];
        let mut status = "Ошибка выбора".to_owned();
        Controls::select_batch(&mut picked, vec![2, 2, 3], true, &mut status);
        assert!(status.is_empty());
        assert_eq!(picked, [3, 2]);
        status.push_str("Выбрано рёбер · 2");
        Controls::select_batch(&mut picked, vec![], false, &mut status);
        assert!(picked.is_empty() && status.is_empty());
    }
    #[test]
    fn picking_and_chamfer() {
        let mut p = base();
        let b = p.make().unwrap();
        let mut pixels = vec![];
        let (img, _) = view::scene_edges(
            &[(&b.mesh, true)],
            Camera {
                yaw: 0.,
                tilt: 0.,
                zoom: 1.,
                ..Default::default()
            },
            [400, 400],
            None,
            Some((&[], &mut pixels)),
        );
        let pick = pixels
            .iter()
            .min_by_key(|(k, _)| (k % 400).abs_diff(200) + (k / 400).abs_diff(116))
            .unwrap();
        assert!((pick.0 % 400).abs_diff(200) < 2);
        let key = EdgeKey::from(&b.mesh, pick.1).unwrap();
        assert!(key.ends.iter().all(|v| (v[2] - 10.).abs() < 1e-6));
        assert!(img.pixels[pick.0].a() > 0);
        p.details.push(Detail {
            id: 0,
            disabled: false,
            expressions: Default::default(),
            after: 0,
            kind: Kind::Finish {
                round: false,
                options: Default::default(),
                size: 2.,
                edges: vec![key],
            },
        });
        let c = p.make().unwrap();
        assert!((c.volume - 63800.).abs() < 0.001, "{}", c.volume);
        p.depth = 15.;
        assert!(p.make().is_err());
    }
    #[test]
    fn grid_and_link() {
        let mut p = base();
        p.features.push(Feature {
            pull: None,
            id: 0,
            witness: None,
            book: None,
            rules: vec![],
            frame: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 10.]],
            cut: true,
            tool: Tool::Rect,
            points: vec![[-30., -20.], [-26., -14.]],
            depth: 5.,
        });
        p.details.push(Detail {
            id: 0,
            disabled: false,
            expressions: Default::default(),
            after: 1,
            kind: Kind::Repeat {
                source: 0,
                layout: Layout2::Grid {
                    nx: 3,
                    ny: 2,
                    du: 20.,
                    dv: 30.,
                },
            },
        });
        for depth in [5., 3.] {
            p.features[0].depth = depth;
            let b = p.make().unwrap();
            assert!((b.volume - (64000. - 4. * 6. * depth * 6.)).abs() < 0.001);
        }
    }
    #[test]
    fn production_example() {
        let d = File::load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/pattern.sldrcad"
        ))
        .unwrap();
        let p = &d.parts[0];
        if let Some(path) = std::env::var_os("SOLIDARCAD_PATTERN_STEP") {
            std::fs::write(path, p.step().unwrap()).unwrap();
        }
        let pi = std::f64::consts::PI;
        let expected = 64000. - (4. - pi) * 360. - 2. * 11. * 32. * 5. - 6. * pi * 9. * 10.;
        assert!(
            (expected - p.volume).abs() < 0.002,
            "{} vs {expected}",
            p.volume
        );
        let json = serde_json::to_string(&p.spec).unwrap();
        let q: Profile = serde_json::from_str(&json).unwrap();
        assert!((q.make().unwrap().volume - expected).abs() < 0.002);
    }
}
// Reflect the construction, keeping each local basis right-handed by reversing U.
fn reflected(input: &Profile, axis: usize, offset: f64) -> Profile {
    let mut copy = input.clone();
    let axes = [[0, 1, 2], [0, 2, 1], [1, 2, 0]][copy.plane];
    if axes[2] == axis {
        let sign = if copy.plane == 1 { -1. } else { 1. };
        copy.offset = 2. * sign * offset - copy.offset;
        copy.depth = -copy.depth;
    } else {
        let j = usize::from(axes[1] == axis);
        for r in &mut copy.rules {
            r.transform(j, -1., 2. * offset)
        }
        for p in copy
            .points
            .iter_mut()
            .chain(copy.book.iter_mut().flat_map(|b| b.frame_mut()))
        {
            p[j] = 2. * offset - p[j];
        }
    }
    for op in &mut copy.features {
        for row in &mut op.frame[..3] {
            row[axis] *= -1.;
        }
        op.frame[0] = op.frame[0].map(|v| -v);
        op.frame[3][axis] = 2. * offset - op.frame[3][axis];
        for r in &mut op.rules {
            r.transform(0, -1., 0.)
        }
        for p in op
            .points
            .iter_mut()
            .chain(op.book.iter_mut().flat_map(|b| b.frame_mut()))
        {
            p[0] *= -1.;
        }
    }
    for d in &mut copy.details {
        match &mut d.kind {
            Kind::Model(_) | Kind::Exclude => {}
            Kind::Finish { edges, .. } => {
                for key in edges {
                    for q in key.ends.iter_mut().chain([&mut key.mid]) {
                        q[axis] = 2. * offset - q[axis];
                    }
                }
            }
            Kind::Repeat { layout, .. } => match layout {
                Layout2::Grid { du, .. } => *du = -*du,
                Layout2::Mirror { axis, offset } => {
                    if *axis == 0 {
                        *offset = -*offset
                    }
                }
                Layout2::Polar { center, angle, .. } => {
                    center[0] *= -1.;
                    *angle = -*angle;
                }
            },
        }
    }
    copy
}
#[test]
fn mirrored_construction() {
    let d = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/face-demo.sldrcad"
    ))
    .unwrap();
    let b = &d.parts[0];
    for axis in 0..3 {
        let spec = reflected(&b.spec, axis, 100.);
        let part = spec.make().unwrap();
        assert!((b.volume - part.volume).abs() < 0.001);
        assert!(
            part.mesh
                .positions
                .iter()
                .all(|q| [q.x, q.y, q.z][axis] > 150.)
        );
        assert!(reflected(&spec, axis, 100.) == b.spec);
    }
}
