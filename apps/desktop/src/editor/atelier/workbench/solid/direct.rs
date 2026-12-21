use super::*;
type Ref = (usize, [f64; 3]);
const BORDER: Color32 = Color32::from_rgb(196, 214, 241);
const TINT: Color32 = Color32::from_rgb(244, 248, 255);

pub(super) struct Edit {
    key: &'static str,
    rev: u64,
    refs: Vec<Ref>,
    hit: Option<(usize, u32, [f64; 3])>,
    input: String,
    direction: usize,
    round: bool,
    chain: bool,
    preview: bool,
    folded: [bool; 3],
    drag: f64,
    dragging: bool,
    delay: PreviewDelay,
    trial: Option<Box<Document>>,
    dirty: bool,
    error: String,
}
impl Edit {
    pub(super) fn title(&self) -> (&'static str, &'static str) {
        match self.key {
            "offset_face" => ("face", "Смещение грани"),
            "shell" => ("shell", "Оболочка"),
            _ => ("angled", "Вспомогательная геометрия"),
        }
    }
    fn new(key: &'static str, rev: u64) -> Self {
        Self {
            key,
            rev,
            refs: vec![],
            hit: None,
            input: match key {
                "shell" => "0,00",
                "plane.at_angle" => "35,0",
                k if k.ends_with("along_path") => "0,50",
                _ => "20,00",
            }
            .into(),
            direction: 0,
            round: false,
            chain: true,
            preview: true,
            folded: [false; 3],
            drag: 0.,
            dragging: false,
            delay: PreviewDelay::default(),
            trial: None,
            dirty: true,
            error: String::new(),
        }
    }
    fn shape(&self) -> bool {
        matches!(self.key, "shell" | "offset_face")
    }
    fn kinds(&self) -> &'static [u8] {
        match self.key {
            "plane.at_angle" | "axis.edge" | "point.center" | "plane.along_path"
            | "point.along_path" => b"e",
            "plane.two_edges" | "point.two_edges" => b"ee",
            "point.edge_plane" | "plane.perpendicular" => b"ef",
            "plane.midplane" | "axis.two_planes" => b"ff",
            "point.three_planes" => b"fff",
            "plane.three_points" => b"vvv",
            "axis.two_points" => b"vv",
            "point.vertex" => b"v",
            _ => b"f",
        }
    }
    fn kind(&self) -> u8 {
        self.kinds()[self.refs.len().min(self.kinds().len() - 1)]
    }
    fn full(&self) -> bool {
        self.refs.len() == self.kinds().len()
    }
    pub(super) fn prompt(&self) -> &'static str {
        if !self.full() {
            match self.kind() {
                b'e' => "Выберите ребро на модели",
                b'v' => "Выберите вершину на модели",
                _ => "Выберите грань на модели",
            }
        } else if self.shape() {
            "Потяните стрелку или введите размер"
        } else {
            "Измените параметры построения"
        }
    }
    fn number(&self) -> Option<f64> {
        self.input
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && v.abs() < 1e6)
    }
    fn set(&mut self, v: f64) {
        let text = format!("{v:.2}").replace('.', ",");
        if text != self.input {
            self.input = text;
            self.dirty = true;
        }
    }
    fn update(&mut self, e: &mut Editor, ctx: &Context) {
        let hit = e.current_hit().map(|h| (h.body, h.id, h.point));
        if hit != self.hit {
            self.hit = hit;
            self.dirty = true;
            if self.full() || hit.is_none() {
                self.refs.clear();
            }
            if let Some((i, id, p)) = hit {
                let selected = match self.kind() {
                    b'e' => e.snap_datum(
                        i,
                        p,
                        id,
                        match self.key {
                            "point.center" => "construct.point.center",
                            "plane.along_path" => "construct.plane.along_path",
                            "point.along_path" => "construct.point.along_path",
                            _ => "construct.axis.edge",
                        },
                    ),
                    b'v' => e.snap_datum(i, p, id, "construct.point.vertex"),
                    _ => Some(p),
                };
                if let Some(q) = selected {
                    self.refs.push((i, q));
                }
            }
        }
        if !self.dirty {
            return;
        }
        if self.delay.defer(ctx, self.dragging) {
            if self.trial.take().is_some() {
                e.texture = None;
            }
            self.error.clear();
            return;
        }
        self.trial = None;
        self.error.clear();
        self.dirty = false;
        e.texture = None;
        if !self.full() {
            return;
        }
        let Some(v) = self.number() else {
            self.error = "Введите конечное числовое значение".into();
            return;
        };
        if self.key == "shell" && v <= 0. {
            self.error = "Укажите толщину больше нуля".into();
            return;
        }
        if self.key == "offset_face" && v == 0. {
            self.error = "Укажите ненулевое расстояние".into();
            return;
        }
        let result = if self.shape() {
            e.direct_trial(self.key, v, self.direction, self.chain, self.round)
        } else {
            e.datum_trial(self.key, &self.refs, v)
        };
        match result {
            Ok(d) => self.trial = Some(Box::new(d)),
            Err(err) => self.error = err.to_string(),
        }
    }
}
impl Editor {
    pub(in crate::editor) fn stop_direct(&mut self) {
        if self.sk_ui.solid.direct.take().is_some() {
            self.texture = None;
        }
    }
    pub(in crate::editor) fn start_direct(&mut self, key: &'static str) {
        self.cancel_model_tool();
        self.controls = Controls::default();
        self.sk_ui.solid.properties = false;
        self.nav.filter = viewport::PickFilter::Face;
        self.sk_ui.solid.edge = false;
        if !matches!(key, "shell" | "offset_face" | "plane.offset") {
            self.face = None;
            self.nav.hit = None;
        }
        self.sk_ui.solid.direct = Some(Edit::new(key, self.doc.revision));
        self.message.clear();
        self.texture = None;
    }
    pub(in crate::editor) fn trial_body(&self, i: usize) -> Option<&Rc<Part>> {
        let edit = self.sk_ui.solid.direct.as_ref()?;
        if !edit.shape()
            || !edit.preview
            || edit.rev != self.doc.revision
            || Some(i) != self.doc.selected
        {
            return None;
        }
        edit.trial.as_ref()?.parts.get(i)
    }
    pub(in crate::editor) fn trial_finish(&self, part: &Part, style: &mut view::Finish) {
        let Some(d) = self.sk_ui.solid.direct.as_ref() else {
            return;
        };
        let Some(hit) = self.current_hit() else {
            return;
        };
        let Some(n) = hit.normal else { return };
        let dist = if d.key == "offset_face" {
            d.number().unwrap_or_default()
        } else {
            0.
        };
        let mesh = &part.mesh;
        if d.key == "shell" {
            style.base = Some([55, 106, 187, 255]);
        }
        for (tri, id) in mesh.triangles.iter().zip(&mesh.tri_face) {
            if tri.iter().all(|i| {
                let p = mesh.positions[*i as usize];
                let v = (p.x as f64 - hit.point[0]) * n[0]
                    + (p.y as f64 - hit.point[1]) * n[1]
                    + (p.z as f64 - hit.point[2]) * n[2];
                (v - dist).abs() < 0.0001
            }) {
                style.faces.insert(*id, [21, 119, 255, 255]);
            }
        }
    }
    pub(in crate::editor) fn direct_datum(&self) -> bool {
        self.sk_ui.solid.direct.as_ref().is_some_and(|d| !d.shape())
    }
    pub(super) fn direct_panel(&mut self, ui: &mut Ui) {
        let Some(mut d) = self.sk_ui.solid.direct.take() else {
            return;
        };
        if d.rev != self.doc.revision {
            self.texture = None;
            return;
        }
        d.update(self, ui.ctx());
        let a = ui.available_rect_before_wrap();
        let x = a.left() + 17.;
        let w = a.width() - 34.;
        let small = a.height() < 610.;
        let head = if small { 44. } else { 60. };
        let foot = if small { 55. } else { 74. };
        let y = a.top() + head / 2.;
        let (g, title) = d.title();
        solid_icon(ui, g, pos2(x + 11., y), 22.);
        left(
            ui,
            pos2(x + 32., y),
            title,
            if w < 295. && !d.shape() {
                12.
            } else if !d.shape() {
                14.5
            } else {
                17.
            },
            true,
            INK,
        );
        if ib(
            ui,
            centered(pos2(a.right() - 67., y), 30.),
            "RotateCcw",
            "reset-op",
            "Сбросить параметры",
            false,
            16.,
        )
        .clicked()
        {
            d = Edit::new(d.key, d.rev);
            self.face = None;
            self.nav.hit = None;
            self.texture = None;
        }
        let mut close = ib(
            ui,
            centered(pos2(a.right() - 28., y), 30.),
            "X",
            "close-op",
            "Закрыть",
            false,
            17.,
        )
        .clicked();
        let bottom = a.bottom() - foot;
        for yy in [a.top() + head, bottom] {
            ui.painter().hline(a.x_range(), yy, Stroke::new(1., LINE));
        }
        let mut area = Rect::from_min_max(
            pos2(a.left(), a.top() + head + 1.),
            pos2(a.right(), bottom - 1.),
        );
        if !d.error.is_empty() {
            let err = if d.error.chars().count() > 68 {
                format!("{}…", d.error.chars().take(65).collect::<String>())
            } else {
                d.error.clone()
            };
            area.max.y -= 51.;
            ui.put(
                box_at(x, bottom - 49., w, 47.),
                Label::new(
                    RichText::new(err)
                        .color(Color32::from_rgb(208, 45, 68))
                        .font(font(ui, 13., false)),
                )
                .wrap(),
            )
            .on_hover_text(&d.error);
        }
        ui.scope_builder(UiBuilder::new().max_rect(area),|ui|{
            ui.set_clip_rect(area);ui.spacing_mut().item_spacing=Vec2::ZERO;
            ScrollArea::vertical().id_salt(("direct",d.key)).show(ui,|ui|{
                ui.set_width(w+34.);
                let mut form=Form{ui,x,w,y:0.,small};
                form.y=form.ui.min_rect().top();
                if d.shape(){form.solid(&mut d,self);}else{form.datum(&mut d,self);}
                if form.section("Отображение",&mut d.folded[2]){
                    if form.checkbox("Предпросмотр",&mut d.preview){self.texture=None;}
                    let tip=match d.key{
                        "shell"=>"Выбранная грань станет проёмом. Задайте толщину стенок корпуса.",
                        "offset_face"=>"Тяните стрелку вдоль нормали к грани. Для точной настройки удерживайте Shift.",
                        _ if d.full()=>"Синей линией отмечена выбранная опора.",
                        _ if d.kind()==b'e'=>"Выберите ребро на модели. Опорные плоскости пересекаются в начале координат.",
                        _=>d.prompt()
                    };
                    let galley=form.ui.painter().layout(tip.into(),font(form.ui,13.,false),MUTED,w-49.);
                    let r=form.next(galley.size().y+28.);form.ui.painter().rect_filled(r,6.,TINT);solid_icon(form.ui,"Info",r.min+vec2(20.,21.),16.);
                    form.ui.painter().galley(r.min+vec2(38.,12.),galley,MUTED);
                }
                form.ui.set_min_height(form.y-form.ui.min_rect().top()+10.);
            });
        });
        d.update(self, ui.ctx());
        let apply = d.trial.is_some();
        let mut commit = false;
        for (i, t) in ["Применить", "Отмена"].into_iter().enumerate() {
            let a = box_at(
                x + (w + 8.) / 2. * i as f32,
                bottom + (foot - 38.) / 2.,
                (w - 8.) / 2.,
                38.,
            );
            let res = hit(ui, a, ("direct-button", i), i == 1 || apply);
            if i == 0 {
                ui.painter().rect_filled(
                    a,
                    6.,
                    if apply {
                        BLUE
                    } else {
                        Color32::from_rgb(232, 238, 246)
                    },
                );
            } else {
                outline(ui, a, 6., if res.hovered() { PALE } else { WHITE }, BORDER);
            }
            center(
                ui,
                a.center(),
                t,
                14.,
                true,
                if i == 1 {
                    BLUE
                } else if apply {
                    WHITE
                } else {
                    MUTED
                },
            );
            if res.clicked() {
                if i == 0 {
                    commit = true;
                } else {
                    close = true;
                }
            }
        }
        if close {
            self.texture = None;
        } else if commit && apply {
            self.change(*d.trial.take().unwrap());
            self.texture = None;
            if self.doc.revision == d.rev {
                d.error = self.message.clone();
                self.sk_ui.solid.direct = Some(d);
            } else {
                self.message = format!("{title} · готово");
            }
        } else {
            self.sk_ui.solid.direct = Some(d);
        }
    }
}
struct Form<'a> {
    ui: &'a mut Ui,
    x: f32,
    w: f32,
    y: f32,
    small: bool,
}
impl Form<'_> {
    fn next(&mut self, h: f32) -> Rect {
        let r = box_at(self.x, self.y, self.w, h);
        self.y += h + if self.small { 5. } else { 9. };
        r
    }
    fn section(&mut self, t: &str, fold: &mut bool) -> bool {
        let r = self.next(if self.small { 34. } else { 46. });
        left(self.ui, r.left_center() + vec2(0., 3.), t, 15., true, INK);
        chev(self.ui, r.right_center() - vec2(9., 0.), !*fold, INK);
        if hit(self.ui, r, ("fold", t), true).clicked() {
            *fold ^= true;
        }
        !*fold
    }
    fn line(&mut self) {
        self.y += if self.small { 3. } else { 10. };
        self.ui.painter().hline(
            self.x - 17. ..=self.x + self.w + 17.,
            self.y,
            Stroke::new(1., LINE),
        );
        self.y += 4.;
    }
    fn field(&mut self, name: &str) -> Rect {
        let mut r = self.next(if self.small { 32. } else { 36. });
        left(
            self.ui,
            r.left_center(),
            name,
            if self.w < 300. { 12. } else { 13.5 },
            false,
            MUTED,
        );
        r.min.x += if self.w < 300. { 96. } else { 115. };
        r
    }
    fn checkbox(&mut self, t: &str, v: &mut bool) -> bool {
        let a = self.next(26.);
        let b = centered(a.left_center() + vec2(8., 0.), 16.);
        outline(
            self.ui,
            b,
            4.,
            if *v { BLUE } else { WHITE },
            if *v { BLUE } else { BORDER },
        );
        if *v {
            check(self.ui, b.center(), WHITE);
        }
        left(
            self.ui,
            a.left_center() + vec2(25., 0.),
            t,
            13.5,
            false,
            NAVY,
        );
        if hit(self.ui, a, t, true).clicked() {
            *v ^= true;
            return true;
        }
        false
    }
    fn choice(&mut self, name: &str, items: &[&str], sel: &mut usize) -> bool {
        let a = self.field(name);
        outline(self.ui, a, 6., WHITE, BORDER);
        let old = *sel;
        let res = hit(self.ui, a, ("option", name), true);
        left(
            self.ui,
            a.left_center() + vec2(10., 0.),
            items[old],
            if self.w < 300. { 11.5 } else { 13.5 },
            false,
            INK,
        );
        chev(self.ui, a.right_center() - vec2(16., 0.), false, NAVY);
        let id = res.id.with("list");
        if res.clicked() {
            self.ui.memory_mut(|m| m.toggle_popup(id));
        }
        popup_below_widget(self.ui, id, &res, PopupCloseBehavior::CloseOnClick, |ui| {
            for (j, t) in items.iter().enumerate() {
                ui.selectable_value(sel, j, *t);
            }
        });
        old != *sel
    }
    fn choose_ref(&mut self, d: &mut Edit, e: &mut Editor) {
        let t = match d.key {
            "shell" => "Грани / тело",
            "offset_face" => "Грани",
            _ => match d.kind() {
                b'e' => "Ребро",
                b'v' => "Вершина",
                _ => "Грань",
            },
        };
        let mut r = self.field(t);
        if !d.refs.is_empty() {
            let x = centered(r.right_center() - vec2(17., 0.), 33.);
            r.max.x -= 39.;
            outline(self.ui, x, 5., WHITE, BORDER);
            if ib(self.ui, x, "X", "clear-ref", "Очистить выбор", false, 14.).clicked()
            {
                e.clear_model_selection();
                d.refs.clear();
                d.hit = None;
                d.dirty = true;
            }
        }
        outline(
            self.ui,
            r,
            5.,
            if d.full() || d.refs.is_empty() {
                PALE
            } else {
                TINT
            },
            Color32::from_rgb(163, 202, 255),
        );
        solid_icon(
            self.ui,
            "MousePointer2",
            r.left_center() + vec2(20., 0.),
            16.,
        );
        let label = if d.refs.is_empty() {
            "Выбрать".into()
        } else if d.kinds().len() > 1 {
            format!("{} из {}", d.refs.len(), d.kinds().len())
        } else {
            match d.kind() {
                b'e' => "1 ребро",
                b'v' => "1 вершина",
                _ => "1 грань",
            }
            .into()
        };
        left(
            self.ui,
            r.left_center() + vec2(36., 0.),
            &label,
            13.5,
            false,
            BLUE,
        );
        if hit(self.ui, r, "pick-ref", true).clicked() {
            e.nav.filter = viewport::PickFilter::Face;
            if d.full() {
                e.clear_model_selection();
            }
        }
        for &(i, _) in &d.refs {
            let a = self.next(36.);
            self.ui.painter().rect_filled(a, 6., TINT);
            solid_icon(self.ui, "box", a.left_center() + vec2(19., 0.), 16.);
            let mut s = e.doc.name(i);
            while width(self.ui, &s, 13., false) > a.width() - 46. {
                s.pop();
            }
            left(
                self.ui,
                a.left_center() + vec2(36., 0.),
                &s,
                13.,
                false,
                NAVY,
            );
        }
    }
    fn dimension(&mut self, d: &mut Edit, t: &str, unit: &str, reverse: bool) {
        let mut r = self.field(t);
        if reverse {
            let b = centered(r.right_center() - vec2(17., 0.), 34.);
            r.max.x -= 39.;
            outline(self.ui, b, 5., WHITE, BORDER);
            if ib(
                self.ui,
                b,
                "UnfoldVertical",
                "reverse-dir",
                "Изменить направление",
                false,
                17.,
            )
            .clicked()
            {
                d.set(-d.number().unwrap_or_default());
            }
        }
        outline(self.ui, r, 5., WHITE, BORDER);
        number(self.ui, d, r, "panel", unit, true);
        for j in 0..2 {
            let b = box_at(
                r.right() - 23.,
                r.top() + j as f32 * r.height() / 2.,
                23.,
                r.height() / 2.,
            );
            if ib(
                self.ui,
                b,
                if j == 0 { "ChevronUp" } else { "ChevronDown" },
                ("spin", j),
                "Изменить значение",
                false,
                11.,
            )
            .clicked()
            {
                let step = if unit == "" {
                    0.05
                } else if self.ui.input(|s| s.modifiers.shift) {
                    0.1
                } else {
                    1.
                };
                d.set(d.number().unwrap_or_default() + if j == 0 { step } else { -step });
            }
        }
    }
    fn solid(&mut self, d: &mut Edit, e: &mut Editor) {
        let shell = d.key == "shell";
        if self.section("Выбор", &mut d.folded[0]) {
            self.choose_ref(d, e);
            if shell {
                d.dirty |= self.checkbox("Цепочка касательных", &mut d.chain);
            }
        }
        self.line();
        if self.section("Параметры", &mut d.folded[1]) {
            if shell {
                let r = self.field("Тип оболочки");
                outline(self.ui, r, 5., WHITE, LINE);
                for (j, t) in ["Острые", "С радиусом"].iter().enumerate() {
                    let b = box_at(
                        r.left() + 3. + r.width() / 2. * j as f32,
                        r.top() + 3.,
                        r.width() / 2. - 6.,
                        r.height() - 6.,
                    );
                    let on = d.round == (j == 1);
                    if on {
                        outline(self.ui, b, 4., PALE, BORDER);
                    }
                    if self.w > 300. {
                        let glyph = if j == 0 { "hollow" } else { "softer" };
                        solid_icon(self.ui, glyph, b.left_center() + vec2(12., 0.), 15.);
                    }
                    center(
                        self.ui,
                        b.center() + vec2(if self.w > 300. { 10. } else { 0. }, 0.),
                        t,
                        if self.w > 300. { 12.5 } else { 11. },
                        on,
                        if on { BLUE } else { NAVY },
                    );
                    if hit(self.ui, b, ("round", j), true).clicked() {
                        d.round = j == 1;
                        d.dirty = true;
                    }
                }
                d.dirty |= self.choice(
                    "Направление",
                    &["Внутрь", "Наружу", "В обе стороны"],
                    &mut d.direction,
                );
                self.dimension(d, "Толщина", "мм", false);
            } else {
                if self.choice(
                    "Тип смещения",
                    &["Автоматически", "Наружу", "Внутрь"],
                    &mut d.direction,
                ) && d.direction != 0
                {
                    d.set(
                        d.number().unwrap_or_default().abs()
                            * if d.direction == 1 { 1. } else { -1. },
                    );
                }
                self.dimension(d, "Расстояние", "мм", true);
            }
        }
        self.line();
    }
    fn datum(&mut self, d: &mut Edit, e: &mut Editor) {
        let list = ["plane.", "axis.", "point."];
        let index = list.iter().position(|p| d.key.starts_with(p)).unwrap_or(0);
        let mut next = index;
        if self.section("Тип геометрии", &mut d.folded[0]) {
            let r = self.next(38.);
            outline(self.ui, r, 5., WHITE, LINE);
            for (j, (g, t)) in [
                ("plane3", "Плоскость"),
                ("axis3", "Ось"),
                ("point", "Точка"),
            ]
            .into_iter()
            .enumerate()
            {
                let b = box_at(
                    r.left() + 3. + r.width() / 3. * j as f32,
                    r.top() + 3.,
                    r.width() / 3. - 6.,
                    r.height() - 6.,
                );
                if index == j {
                    outline(self.ui, b, 5., PALE, BORDER);
                }
                solid_icon(self.ui, g, b.left_center() + vec2(13., 0.), 16.);
                center(
                    self.ui,
                    b.center() + vec2(10., 0.),
                    t,
                    if self.w > 300. { 13. } else { 11. },
                    index == j,
                    if index == j { BLUE } else { NAVY },
                );
                if hit(self.ui, b, ("geom", j), true).clicked() {
                    next = j;
                }
            }
            let options = cat::CONSTRUCT
                .iter()
                .filter(|r| r.0.trim_start_matches('%').starts_with(list[next]))
                .collect::<Vec<_>>();
            let mut method = options.iter().position(|r| r.0[1..] == *d.key).unwrap_or(0);
            let labels = options.iter().map(|r| short(&r.0[1..])).collect::<Vec<_>>();
            if self.choice("Метод", &labels, &mut method) || next != index {
                *d = Edit::new(&options[method].0[1..], d.rev);
                e.clear_model_selection();
            }
        }
        self.line();
        if self.section("Опорная геометрия", &mut d.folded[1]) {
            self.choose_ref(d, e);
            if d.full() {
                match d.key {
                    "plane.at_angle" => self.dimension(d, "Угол", "°", true),
                    "plane.offset" => self.dimension(d, "Расстояние", "мм", true),
                    k if k.ends_with("along_path") => self.dimension(d, "Доля пути", "", false),
                    _ => {}
                }
            }
        }
        self.line();
    }
}
fn short(k: &str) -> &'static str {
    match k {
        "plane.at_angle" => "Под углом",
        "plane.offset" => "Смещённая",
        "plane.tangent" => "Касательная",
        "plane.midplane" => "Средняя",
        "plane.perpendicular" => "Перпендикулярная",
        "plane.two_edges" => "Через два ребра",
        "plane.three_points" => "Через три точки",
        "axis.through_cylinder" => "По поверхности",
        "axis.normal_to_face" => "Нормаль к грани",
        "axis.two_planes" => "По плоскостям",
        "axis.two_points" => "Через две точки",
        "axis.edge" => "Вдоль ребра",
        "point.vertex" => "В вершине",
        "point.two_edges" => "По двум рёбрам",
        "point.three_planes" => "По трём плоскостям",
        "point.center" => "Центр",
        "point.edge_plane" => "Ребро и плоскость",
        _ => "Вдоль траектории",
    }
}
fn number(ui: &mut Ui, d: &mut Edit, r: Rect, id: &str, unit: &str, spin: bool) {
    let x = r.left() + if spin { 8. } else { 24. };
    let to = r.right() - if spin { 24. } else { 1. };
    let b = box_at(x, r.top() + 3., to - x - 28., r.height() - 6.);
    let f = font(ui, if spin { 14. } else { 16. }, !spin);
    let res = ui.put(
        b,
        TextEdit::singleline(&mut d.input)
            .id_source(("direct", id))
            .margin(1)
            .font(f)
            .text_color(if spin { INK } else { BLUE })
            .horizontal_align(if spin { Align::Min } else { Align::Center })
            .vertical_align(Align::Center)
            .frame(false),
    );
    if res.changed() {
        d.dirty = true;
    }
    center(ui, pos2(to - 15., r.center().y), unit, 12., false, MUTED);
}

impl Editor {
    pub(super) fn direct_overlay(&mut self, ui: &mut Ui, r: Rect) {
        let Some(proj) = self.scene_projection(r) else {
            return;
        };
        let xy = |p: [f64; 3]| {
            let [x, y, _] = proj.point(p.map(|v| v as f32));
            r.min + vec2(x, y)
        };
        let p = ui.painter_at(r);
        let hit = self.current_hit();
        if self.sk_ui.solid.edge
            && let Some(h) = hit
            && let Ok(body) = self.doc.parts[h.body].pick_geometry()
        {
            let at = xy(h.point);
            let mut best = None;
            let mut min = f32::INFINITY;
            for (faces, pts) in body.edge_faces_and_points() {
                if !faces.contains(&h.id) || pts.len() < 2 {
                    continue;
                }
                let path = pts.iter().map(|q| xy([q.x, q.y, q.z])).collect::<Vec<_>>();
                let dist = path
                    .windows(2)
                    .map(|s| {
                        let d = s[1] - s[0];
                        let t = (at - s[0]).dot(d) / d.length_sq().max(1e-8);
                        at.distance(s[0] + d * t.clamp(0., 1.))
                    })
                    .fold(f32::INFINITY, f32::min);
                if dist < min {
                    min = dist;
                    let len = pts
                        .windows(2)
                        .map(|s| {
                            let (a, b) = (s[0], s[1]);
                            (a.x - b.x).hypot(a.y - b.y).hypot(a.z - b.z)
                        })
                        .sum::<f64>();
                    best = Some((path, len));
                }
            }
            if let Some((path, len)) = best {
                let c = path[path.len() / 2];
                p.add(Shape::line(path.clone(), Stroke::new(4.5, WHITE)));
                p.add(Shape::line(path, Stroke::new(2.5, BLUE)));
                let galley = p.layout_no_wrap(format!("≈ {len:.2} мм"), font(ui, 13., true), BLUE);
                let a = Rect::from_center_size(c - vec2(0., 18.), galley.size());
                p.rect_filled(a.expand(4.), 3., WHITE);
                p.galley(a.min, galley, BLUE);
            }
        }
        let show = self.origin_visible() || self.direct_datum();
        let scale = proj.scale.max(0.001);
        let amber = Color32::from_rgb(248, 148, 20);
        let plane = |o: [f64; 3], a: [f64; 3], b: [f64; 3], w: f64, h: f64, thick: f32| {
            let pts = [(-w, h), (w, h), (w, -h), (-w, -h)]
                .map(|(x, y)| xy(std::array::from_fn(|i| o[i] + x * a[i] + y * b[i])));
            p.add(Shape::convex_polygon(
                pts.to_vec(),
                Color32::from_rgba_unmultiplied(255, 182, 54, if thick > 1.5 { 78 } else { 47 }),
                Stroke::new(thick, amber),
            ));
            pts[0]
        };
        if show {
            let (origin, dirs) = self.doc.local_frame();
            let free=(r.bottom()-xy(origin).y-if r.height()<600.{53.}else{74.}).max(32.);
            let l=(r.height()*0.14).min(108.).min(free*0.78) as f64 / scale as f64;
            for (i, j, t) in [(0, 1, "XY"), (0, 2, "XZ"), (1, 2, "YZ")] {
                let c = plane(origin, dirs[i], dirs[j], l, l, 1.1);
                p.text(
                    c,
                    Align2::LEFT_TOP,
                    t,
                    font(ui, 13., true),
                    Color32::from_rgb(166, 89, 0),
                );
            }
            for (axis, name, color) in [
                (0, "X", Color32::from_rgb(249, 68, 93)),
                (1, "Y", GREEN),
                (2, "Z", BLUE),
            ] {
                let a = xy(std::array::from_fn(|i| {
                    origin[i] + dirs[axis][i] * l * 1.35
                }));
                let b = xy(std::array::from_fn(|i| origin[i] - dirs[axis][i] * l));
                p.extend(Shape::dashed_line(&[a, b], Stroke::new(1.6, color), 7., 4.));
                p.text(a, Align2::CENTER_BOTTOM, name, font(ui, 14., true), color);
            }
            p.circle(xy(origin), 4., BLUE, Stroke::new(1.5, WHITE));
        }
        let Some(d) = &mut self.sk_ui.solid.direct else {
            return;
        };
        if !d.shape() {
            if d.preview
                && let Some(trial) = &d.trial
            {
                if d.key.starts_with("plane.") {
                    if let Some([a,b,_,o]) = trial.last_plane_patch() {
                        let w = (r.width() * 0.17).min(130.) as f64 / scale as f64;
                        plane(o, a, b, w, w * 0.68, 2.);
                    }
                } else {
                    trial.paint_datum_preview(&p, r, self.camera, false, None);
                }
            }
            if let Some(h) = hit
                && d.kind() == b'e'
                && let Ok(body) = self.doc.parts[h.body].pick_geometry()
            {
                let mark = d.refs.last().map(|(_, q)| xy(*q));
                for (faces, pts) in body.edge_faces_and_points() {
                    if !faces.contains(&h.id) || pts.len() < 2 {
                        continue;
                    }
                    let path = pts.iter().map(|q| xy([q.x, q.y, q.z])).collect::<Vec<_>>();
                    let selected = mark.is_some_and(|m| {
                        path.windows(2).any(|s| {
                            Rect::from_two_pos(s[0], s[1]).expand(2.).contains(m)
                                && ((s[1] - s[0]).normalized().rot90().dot(m - s[0])).abs() < 2.
                        })
                    });
                    p.add(Shape::line(path.clone(), Stroke::new(4., WHITE)));
                    p.add(Shape::line(
                        path,
                        Stroke::new(
                            2.4,
                            if selected {
                                BLUE
                            } else {
                                Color32::from_rgb(117, 204, 255)
                            },
                        ),
                    ));
                }
            }
            for (i, q) in &d.refs {
                if self.doc.parts.get(*i).is_some() {
                    p.circle(xy(*q), 4., BLUE, Stroke::new(1., WHITE));
                }
            }
            return;
        }
        let Some(h) = hit else { return };
        let Some(n) = h.normal else { return };
        let shell = d.key == "shell";
        let mut start = xy(h.point);
        let delta = xy(std::array::from_fn(|i| h.point[i] + n[i] * 10.)) - start;
        let dir = if shell || delta.length() < 0.5 {
            vec2(0., -1.)
        } else {
            delta.normalized()
        };
        let v = d.number().unwrap_or_default();
        if !shell && d.preview && (d.trial.is_some() || d.delay.pending()) {
            start += delta * (v as f32 / 10.);
        }
        if d.preview && d.delay.pending() {
            // Trace the selected boundary without rebuilding the entire solid.
            let mesh = &self.doc.parts[h.body].mesh;
            let shift = if shell {
                Vec2::ZERO
            } else {
                delta * (v as f32 / 10.)
            };
            for (edge, faces) in mesh.edges.iter().zip(&mesh.edge_faces) {
                if !faces.contains(&h.id) || edge.len() < 2 {
                    continue;
                }
                let line = edge
                    .iter()
                    .map(|q| xy([q.x, q.y, q.z]) + shift)
                    .collect::<Vec<_>>();
                if !shell {
                    let a = line[0];
                    p.line_segment([a - shift, a], Stroke::new(1.3, BLUE));
                }
                p.add(Shape::line(line, Stroke::new(2., BLUE)));
            }
            if shell && v > 0. {
                let end = start + vec2(0., v as f32 * scale);
                p.line_segment([start, end], Stroke::new(2., BLUE));
                p.line_segment(
                    [end - vec2(6., 0.), end + vec2(6., 0.)],
                    Stroke::new(2., BLUE),
                );
            }
        }
        let dir = if !shell && v < 0. { -dir } else { dir };
        let tip = start + dir * if shell { 76. } else { 101. };
        let side = dir.rot90();
        let b = tip - dir * 45.;
        let c = tip - dir * 22.;
        let arrow = [
            b + side * 6.,
            c + side * 6.,
            c + side * 13.,
            tip,
            c - side * 13.,
            c - side * 6.,
            b - side * 6.,
            b + side * 6.,
        ];
        p.extend(Shape::dashed_line(
            &[start, b],
            Stroke::new(1.5, WHITE),
            4.,
            3.,
        ));
        p.circle(start, 4.7, BLUE, Stroke::new(1.6, WHITE));
        p.add(Shape::convex_polygon(
            vec![arrow[0], arrow[1], arrow[5], arrow[6]],
            BLUE,
            Stroke::NONE,
        ));
        p.add(Shape::convex_polygon(
            arrow[2..=4].to_vec(),
            BLUE,
            Stroke::NONE,
        ));
        p.add(Shape::line(arrow.to_vec(), Stroke::new(2.5, WHITE)));
        let drag = ui
            .interact(
                Rect::from_two_pos(tip, b).expand(13.),
                ui.id().with("direct-grip"),
                Sense::drag(),
            )
            .on_hover_cursor(CursorIcon::Grab);
        d.dragging = drag.dragged();
        if drag.drag_started() {
            d.drag = v;
        }
        if drag.dragged() {
            let precision = ui.input(|s| s.modifiers.shift);
            let factor = if precision { 0.1 } else { 1. };
            let dv = drag
                .drag_delta()
                .dot(if v < 0. && !shell { -dir } else { dir })
                / if shell {
                    scale
                } else {
                    (delta.length() / 10.).max(scale * 0.25)
                };
            d.drag += dv as f64 * factor;
            let unit = if precision {
                100.
            } else if self.sk_ui.solid.free {
                10.
            } else {
                1.
            };
            d.set(((d.drag * unit).round() / unit).max(if shell { 0. } else { -1e5 }));
            if d.number() != Some(v) {
                self.nav.motion_until = ui.input(|s|s.time) + 0.12;
                ui.ctx().request_repaint();
            }
        }
        let x = (tip.x + if shell { 164. } else { 50. })
            .min(r.right() - 151.)
            .max(r.left() + 6.);
        let y = (if shell { start.y + 14. } else { tip.y + 16. })
            .clamp(r.top() + 24., r.bottom() - 26.);
        let a = box_at(x, y - 18., 136., 36.);
        p.extend(Shape::dashed_line(
            &[tip, a.left_center()],
            Stroke::new(1., BLUE),
            4.,
            3.,
        ));
        outline(ui, a, 7., WHITE, BLUE);
        solid_icon(ui, "Ruler", a.left_center() + vec2(13., 0.), 14.);
        number(ui, d, a, "inline", "мм", false);
    }
}

#[cfg(test)]
impl Editor {
    pub(in crate::editor) fn test_error(&self) -> String {
        self.sk_ui.solid.direct.as_ref().map_or_else(
            || self.message.clone(),
            |d| format!("{} {:?}", d.error, d.refs),
        )
    }
}
