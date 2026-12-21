use super::sample::*;
use super::*;
use serde_json::json;
use solidcraft_engine::{Session, kernel};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct ModelImage {
    png: Vec<u8>,
    width: f64,
    origin: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    pub(in crate::editor) body: Option<u64>,
}
impl ModelImage {
    pub(in crate::editor) fn valid(&self) -> bool {
        self.png.len() < 2_000_000
            && self.png.len() > 24
            && self.png.starts_with(b"\x89PNG\r\n\x1a\n")
            && [16, 20]
                .iter()
                .all(|i| u32::from_be_bytes(self.png[*i..*i + 4].try_into().unwrap()) <= 2048)
            && self.width > 0.
            && self.width <= 1e5
            && self
                .origin
                .iter()
                .chain(&self.x)
                .chain(&self.y)
                .all(|v| v.is_finite() && v.abs() < 1e9)
    }
}
pub(super) struct Form {
    key: &'static str,
    text: String,
    v: [f64; 4],
    count: usize,
    count_y: usize,
    error: String,
    material: usize,
    out: String,
}
const MATERIALS: [(&str, f64, [u8; 3]); 5] = [
    ("Сталь", 7850., [154, 171, 193]),
    ("Алюминий", 2700., [200, 212, 227]),
    ("Латунь", 8500., [201, 153, 80]),
    ("АБС", 1050., [55, 95, 162]),
    ("Пользовательский", 1000., [150, 160, 175]),
];
fn measure(ui: &mut Ui, name: &str, v: &mut f64) {
    ui.horizontal(|ui| {
        ui.label(name);
        ui.add(DragValue::new(v).speed(0.1).max_decimals(4));
    });
}
fn pair(ui: &mut Ui, v: &mut [f64; 4], labels: &[&str]) {
    for (j, name) in labels.iter().enumerate() {
        measure(ui, name, &mut v[j]);
    }
}
impl Editor {
    pub(super) fn solid_images(&self, ui: &Ui, r: Rect, front: bool) {
        if self.doc.views.images.is_empty() {
            return;
        }
        let Some(proj) = self.scene_projection(r) else {
            return;
        };
        let paint = ui.painter_at(r);
        for (i,img) in self.doc.views.images.iter().enumerate()
            .filter(|(_,v)|v.body.is_some()==front && v.valid())
        {
            if !self.doc.views.tree.visible(&format!("image-{i}"),true){continue;}
            let pose = if let Some(id) = img.body {
                let Some((_, b)) = self
                    .doc
                    .parts
                    .iter()
                    .enumerate()
                    .find(|(i, p)| p.spec.model_id == id && self.in_scene(*i))
                else {
                    continue;
                };
                b.spec.component.pose
            } else {
                Default::default()
            };
            let key = Id::new(("cad-overlay", &img.png));
            let t = if let Some(t) = ui.ctx().data(|m| m.get_temp::<TextureHandle>(key)) {
                t
            } else {
                let Ok(png) = image::load_from_memory(&img.png) else {
                    continue;
                };
                let a = png.to_rgba8();
                let t = ui.ctx().load_texture(
                    "overlay",
                    ColorImage::from_rgba_unmultiplied(
                        [a.width() as usize, a.height() as usize],
                        a.as_raw(),
                    ),
                    TextureOptions::LINEAR,
                );
                ui.ctx().data_mut(|m| m.insert_temp(key, t.clone()));
                t
            };
            let mut mesh = eframe::egui::Mesh::with_texture(t.id());
            for (u, v) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
                let q = pose.point(std::array::from_fn(|i| {
                    img.origin[i]
                        + img.width
                            * ((u - 0.5) * img.x[i]
                                + (0.5 - v) * img.y[i] * t.aspect_ratio().recip() as f64)
                }));
                let [x, y, _] = proj.point(q.map(|v| v as f32));
                mesh.vertices.push(eframe::egui::epaint::Vertex {
                    pos: r.min + vec2(x, y),
                    uv: pos2(u as f32, v as f32),
                    color: Color32::from_white_alpha(if front { 240 } else { 128 }),
                });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            paint.add(Shape::mesh(mesh));
        }
    }
    pub(super) fn extra_action(&mut self, key: &'static str) {
        let (o, axes) = self.doc.local_frame();
        let v = match key {
            "ucs" => [o[0], o[1], o[2], 0.],
            "fastener" => [6., 20., 0., 0.],
            "material" => [7850., 0., 0., 0.],
            "eco" => [0., 0., 0., 0.],
            "link" | "study" => [15., 1., 0., 0.],
            "thicken" => [2., 0., 0., 0.],
            "radial" => [360., 0., 0., 0.],
            "array" => [50., 50., 0., 0.],
            "canvas" | "decal" => [60., 0., 0., 0.],
            "simplify" => [10., 0., 0., 0.],
            "arrange" => [5., 0., 0., 0.],
            _ => [40., 24., 12., 0.],
        };
        let text = match key {
            "new" => "Компонент",
            "base" => "Основа",
            "form" => "Форма",
            "auto" => "Перемычка",
            _ => "",
        }
        .into();
        let idx = |a: [f64; 3]| {
            a.iter().position(|v| v.abs() > 0.5).unwrap_or_default()
                + if a.contains(&-1.) { 3 } else { 0 }
        };
        let (count, count_y) = if key == "ucs" {
            (idx(axes[0]), idx(axes[1]))
        } else {
            (3, 1)
        };
        self.sk_ui.solid.extra = Some(Form {
            key,
            text,
            v,
            count,
            count_y,
            error: String::new(),
            material: 0,
            out: String::new(),
        });
    }
    pub(super) fn extra_dialog(&mut self, ctx: &Context) {
        let Some(mut f) = self.sk_ui.solid.extra.take() else {
            return;
        };
        let mut open = true;
        let mut action = false;
        let name = rows()
            .find(|r| r.0.strip_prefix('%') == Some(f.key))
            .map_or("Компонент", |r| r.2);
        let mut remove = None;
        Window::new(name).id(Id::new(("extra",f.key))).open(&mut open).default_width(345.).resizable(false).collapsible(false).vscroll(true).show(ctx,|ui|{
            ui.set_width(344.);
            ui.spacing_mut().item_spacing.y=9.;
            match f.key{
                "ucs"=>{
                    ui.label("Положение начала и ориентация видов");
                    pair(ui,&mut f.v,&["X, мм","Y, мм","Z, мм"]);
                    if let Some(hit)=self.current_hit() && ui.button("Взять точку с выбранной грани").clicked(){f.v[..3].copy_from_slice(&hit.point);}
                    for (t,n) in [("Ось X",&mut f.count),("Ось Y",&mut f.count_y)]{
                        ui.horizontal(|ui|{
                            ui.label(t);
                            for (i,s) in ["X","Y","Z","−X","−Y","−Z"].into_iter().enumerate(){ui.selectable_value(n,i,s);}
                        });
                    }
                    if ui.button("Мировая система").clicked(){f.v=[0.;4];f.count=0;f.count_y=1;}
                }
                "material"=>{
                    ComboBox::from_id_salt("physical").selected_text(MATERIALS[f.material].0).show_ui(ui,|ui|{
                        for (i,(t,rho,_)) in MATERIALS.iter().enumerate(){if ui.selectable_value(&mut f.material,i,*t).changed(){f.v[0]=*rho;}}
                    });
                    measure(ui,"Плотность, кг/м³",&mut f.v[0]);
                    if let Some(i)=self.doc.selected{ui.label(format!("Масса {:.4} кг",self.doc.parts[i].volume*f.v[0]*1e-9));}
                }
                "eco"=>{
                    let mut mass=0.;let mut count=0;
                    for (_,p) in self.doc.finished_parts(){
                        if let Some((_,rho))=self.doc.views.materials.get(&p.spec.model_id){mass+=p.volume*rho*1e-9;count+=1;}
                    }
                    ui.label(format!("Материал назначен для {count} из {} тел. Масса {:.3} кг.",self.doc.finished_parts().count(),mass));
                    measure(ui,"Выбросы на кг, кг CO₂-экв.",&mut f.v[0]);
                    ui.label("Введите коэффициент из декларации поставщика. Учитывается только выпуск материала.");
                    if f.v[0]>0.&&count>0{ui.heading(format!("{:.3} кг CO₂-экв.",mass*f.v[0]));}
                }
                "radial"|"array"=>{
                    ui.add(DragValue::new(&mut f.count).range(2..=100).prefix("Количество  "));
                    if f.key=="radial"{pair(ui,&mut f.v,&["Угол вокруг Z, °","Центр X","Центр Y"]);}else{
                        ui.add(DragValue::new(&mut f.count_y).range(1..=100).prefix("Рядов  "));pair(ui,&mut f.v,&["Шаг X, мм","Шаг Y, мм"]);
                    }
                }
                "link"|"study"=>{
                    let mut units = vec![];
                    for i in self.selected_bodies().into_iter().take(if f.key == "link" { 2 } else { 1 }) {
                        if let Some((kind, unit)) = self.doc.parts[i].spec.driver() {
                            ui.label(format!("{} · {kind} ({})", self.doc.name(i), unit.trim()));
                            units.push(unit);
                        }
                    }
                    if units.is_empty() {
                        ui.label("Выберите подвижный компонент с кинематической парой, углом или расстоянием.");
                    }
                    let label = match units.first().copied() {
                        Some("°") => "Изменение угла, °",
                        Some(_) => "Перемещение, мм",
                        None => "Изменение",
                    };
                    measure(ui,label,&mut f.v[0]);
                    if f.key=="link"{ui.label("Выберите два компонента с Ctrl.");measure(ui,"Отношение ходов",&mut f.v[1]);}
                    if f.key=="study"{ui.add(DragValue::new(&mut f.count).range(2..=24).prefix("Шагов  "));}
                }
                "fastener"=>{ui.label("Цилиндрическая головка и стержень. Точка вставки берётся с выбранной грани.");pair(ui,&mut f.v,&["Диаметр, мм","Длина, мм"]);}
                "thicken"=>{ui.label("Утолщение вдоль нормали выбранной грани.");measure(ui,"Толщина, мм",&mut f.v[0]);}
                "simplify"=>{ui.label("Скрыть компоненты с объёмом меньше порога.");measure(ui,"Объём, мм³",&mut f.v[0]);}
                "arrange"=>{ui.label("Разместить выбранные компоненты вдоль X.");measure(ui,"Зазор, мм",&mut f.v[0]);}
                "auto"=>{ui.label("Выберите два тела с Ctrl для построения цилиндрической перемычки между их центрами.");measure(ui,"Диаметр, мм",&mut f.v[0]);}
                "form"|"new"|"base"=>{ui.text_edit_singleline(&mut f.text);pair(ui,&mut f.v,&["Длина, мм","Ширина, мм","Высота, мм"]);if f.key=="form"{measure(ui,"Смещение вершины, мм",&mut f.v[3]);}}
                "contacts"=>{ui.label("Выберите тела с Ctrl для проверки их взаимных пересечений.");}
                "copy"=>{ui.label("Сопряжения сохранят ссылки на опорные компоненты.");pair(ui,&mut f.v,&["Сдвиг X","Сдвиг Y","Сдвиг Z"]);}
                _=>{
                    if matches!(f.key,"mcmaster"|"traceparts"){
                        ui.hyperlink_to("Открыть каталог в браузере",if f.key=="mcmaster"{"https://www.mcmaster.com/"}else{"https://www.traceparts.com/"});
                        ui.label("Загрузите STEP из каталога, затем укажите файл.");
                    }
                    let ext=match f.key{"board"=>"KiCad (.kicad_pcb) или Gerber","mesh"|"meshbody"=>"STL, OBJ или 3MF с замкнутой сеткой","svg"=>"SVG","dxf"=>"DXF","decal"|"canvas"=>"PNG до 2048 × 2048, не более 2 МБ",_=>"STEP, STP или SLDRCAD"};
                    ui.label(format!("Локальный файл · {ext}"));ui.add(TextEdit::singleline(&mut f.text).hint_text("Путь к файлу").desired_width(f32::INFINITY));
                    if matches!(f.key,"decal"|"canvas"){
                        measure(ui,"Ширина, мм",&mut f.v[0]);
                        if f.key=="canvas"{measure(ui,"Центр X",&mut f.v[1]);measure(ui,"Центр Y",&mut f.v[2]);}
                        if !self.doc.views.images.is_empty() && ui.button("Убрать последнее изображение").clicked(){remove=Some(self.doc.views.images.len()-1);}
                    }
                }
            }
            if !f.error.is_empty(){ui.colored_label(Color32::DARK_RED,&f.error);}
            if !f.out.is_empty(){ui.label(&f.out);}
            ui.separator();
            ui.horizontal(|ui|{
                if f.key!="eco"&&ui.add_sized([155.,34.],Button::new(RichText::new(if matches!(f.key,"study"|"contacts"){"Рассчитать"}else{"Применить"}).color(WHITE)).fill(BLUE)).clicked(){action=true;}
                if ui.add_sized([150.,34.],Button::new("Закрыть")).clicked(){remove=Some(usize::MAX);}
            });
        });
        if let Some(i) = remove {
            if i != usize::MAX {
                let mut doc = self.doc.clone();
                doc.tree_image_removed(i);
                self.change(doc);
            }
            return;
        }
        if action {
            f.error.clear();
            f.out.clear();
            match f.run(self) {
                Ok(()) => open = !f.out.is_empty(),
                Err(err) => f.error = err.to_string(),
            }
        }
        if open {
            self.sk_ui.solid.extra = Some(f);
        }
    }
}

impl Form {
    fn run(&mut self, e: &mut Editor) -> Result<()> {
        let mut doc = e.doc.clone();
        let mut ids = e.selected_bodies();
        if ids.is_empty() && e.current_hit().is_some() {
            ids.push(e.doc.selected.unwrap());
        }
        let selected = || {
            ids.first()
                .copied()
                .ok_or("Выберите компонент в дереве или на модели")
        };
        let [a, b, c, h] = self.v;
        if self.v.iter().any(|v| !v.is_finite() || v.abs() > 1e6) {
            return Err("Проверьте размеры".into());
        }
        let path = std::path::Path::new(self.text.trim().trim_matches('"'));
        match self.key {
            "ucs" => {
                doc.set_local_frame([a, b, c], self.count, self.count_y)?;
                if !e.origin_visible() {
                    e.viewport_action("origin_view");
                }
            }
            "form" | "new" | "base" | "auto" | "fastener" => {
                let mut name = self.text.trim().to_owned();
                let id = doc.next_id();
                let shapes = match self.key {
                    "auto" => {
                        if ids.len() != 2 || a <= 0. {
                            return Err("Нужны два тела и положительный диаметр".into());
                        }
                        let mid = |i: usize| -> Result<[f64; 3]> {
                            let (lo, hi) = doc.parts[i].world_box.ok_or("Нет габаритов")?;
                            Ok(std::array::from_fn(|j| (lo[j] + hi[j]) / 2.))
                        };
                        vec![shaft(mid(ids[0])?, mid(ids[1])?, a / 2.)?]
                    }
                    "fastener" => {
                        if a <= 0. || b <= 0. {
                            return Err("Задайте положительные размеры".into());
                        }
                        name = format!("Винт M{a} × {b}");
                        let hit = e.current_hit();
                        let q = hit.map_or([0.; 3], |h| h.point);
                        let n = hit.and_then(|h| h.normal).unwrap_or([0., 0., 1.]);
                        let end = |d: f64| std::array::from_fn(|j| q[j] + d * n[j]);
                        vec![
                            shaft(end(-b), q, a / 2.)?,
                            shaft(q, end(a * 0.7), a * 0.83)?,
                        ]
                    }
                    _ => {
                        if a <= 0. || b <= 0. || c <= 0. || name.is_empty() {
                            return Err("Укажите имя и положительные размеры".into());
                        }
                        if self.key == "form" {
                            vec![prism(
                                &[(0., 0.), (a, 0.), (a * 0.75 + h, c), (a * 0.25 + h, c)],
                                0.,
                                b,
                            )?]
                        } else {
                            vec![block(0., a, 0., b, 0., c)?]
                        }
                    }
                };
                if self.key=="new" {doc.views.tree.instances.insert(id);}
                doc.parts.push(part(id, &name, shapes)?);
                doc.selected = Some(doc.parts.len() - 1);
            }
            "copy" | "array" | "radial" => {
                let i = selected()?;
                let n = if self.key == "copy" {
                    2
                } else {
                    self.count * self.count_y
                };
                if n + doc.parts.len() > 101 {
                    return Err("В документе допускается до 100 тел".into());
                }
                for k in 1..n {
                    let mut spec = doc.parts[i].spec.clone();
                    let id = doc.next_id();
                    spec.remap_owner(id);
                    spec.model_id = id;
                    let comp = &mut spec.component;
                    comp.name = format!("{} · {}", doc.name(i), k + 1);
                    comp.source = None;
                    comp.fixed = false;
                    if self.key != "copy" {
                        comp.mates.clear();
                    }
                    if self.key == "radial" {
                        let div = if a.abs() == 360. { n } else { n - 1 };
                        comp.pose.rotate(
                            [0., 0., 1.],
                            a.to_radians() * k as f64 / div as f64,
                            [b, c, 0.],
                        );
                    } else {
                        let delta = if self.key == "copy" {
                            [a, b, c]
                        } else {
                            [a * (k % self.count) as f64, b * (k / self.count) as f64, 0.]
                        };
                        for j in 0..3 {
                            comp.pose.t[j] += delta[j];
                        }
                    }
                    doc.parts.push(Rc::new(spec.make()?));
                    doc.selected = Some(doc.parts.len() - 1);
                }
            }
            "arrange" => {
                if ids.len() < 2 || a < 0. {
                    return Err("Выберите два или более компонента и неотрицательный зазор".into());
                }
                let mut x = 0.;
                for &i in &ids {
                    let (lo, hi) = doc.parts[i].world_box.ok_or("Нет габаритов")?;
                    let mut s = doc.parts[i].spec.clone();
                    if s.component.fixed || !s.component.mates.is_empty() {
                        return Err("Размещать можно только свободные компоненты".into());
                    }
                    for j in 0..3 {
                        s.component.pose.t[j] += [x, 0., 0.][j] - lo[j];
                    }
                    x += hi[0] - lo[0] + a;
                    doc.parts[i] = Rc::new(s.make()?);
                }
            }
            "material" => {
                selected()?;
                if !(0.01..=50000.).contains(&a) {
                    return Err("Плотность должна быть от 0,01 до 50 000 кг/м³".into());
                }
                let (t, _, color) = MATERIALS[self.material];
                for &i in &ids {
                    let id = doc.parts[i].spec.model_id;
                    doc.views.materials.insert(id, (t.into(), a));
                    doc.solid_finish(id, color);
                }
            }
            "simplify" => {
                for (i, p) in doc.parts.iter().enumerate() {
                    if p.volume < a && !doc.hidden.contains(&i) {
                        doc.hidden.push(i);
                    }
                }
                if doc.hidden.len() == doc.parts.len() {
                    return Err("Порог скрывает всю модель".into());
                }
                if doc.selected.is_some_and(|i| doc.hidden.contains(&i)) {
                    doc.selected = (0..doc.parts.len()).find(|i| !doc.hidden.contains(i));
                }
            }
            "contacts" => {
                if ids.len() < 2 {
                    return Err("Выберите как минимум два тела".into());
                }
                let mut hits = 0;
                for (k, &i) in ids.iter().enumerate() {
                    for &j in &ids[k + 1..] {
                        let v = solidarcad_step::overlap(&doc.parts[i].body, &doc.parts[j].body)?;
                        if v > 1e-7 {
                            self.out +=
                                &format!("{} × {} · {:.3} мм³\n", doc.name(i), doc.name(j), v);
                            hits += 1;
                        }
                    }
                }
                if hits == 0 {
                    self.out = "Объёмных пересечений нет".into();
                }
                return Ok(());
            }
            "link" | "study" => {
                if self.key == "link" && ids.len() != 2 {
                    return Err("Для связи требуются два компонента".into());
                }
                let unit = doc.parts[selected()?].spec.driver().map_or("", |(_, unit)| unit);
                let steps = if self.key == "study" { self.count } else { 1 };
                for k in 1..=steps {
                    doc = e.doc.clone();
                    let t = a * k as f64 / steps as f64;
                    for (j, &i) in
                        ids.iter()
                            .enumerate()
                            .take(if self.key == "link" { 2 } else { 1 })
                    {
                        let mut spec = doc.parts[i].spec.clone();
                        spec.drive(if j == 0 { t } else { t * b })?;
                        doc.parts[i] = Rc::new(spec.make()?);
                    }
                    doc.solve()?;
                    if self.key == "study" {
                        let hits = doc.collisions();
                        self.out += &format!(
                            "Шаг {k} · {t:.2}{unit} · пересечений {} · ошибок {}\n",
                            hits.iter().filter(|v| v.2.is_ok()).count(),
                            hits.iter().filter(|v| v.2.is_err()).count()
                        );
                    }
                }
                if self.key == "study" {
                    return Ok(());
                }
            }
            "thicken" => {
                if a <= 0. {
                    return Err("Толщина должна быть положительной".into());
                }
                doc = e.direct_trial("offset_face", a, 0, false, false)?;
            }
            "svg" | "dxf" => {
                if !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(self.key))
                {
                    return Err("Проверьте расширение файла".into());
                }
                e.create_sketch();
                let d = e.draft.as_mut().ok_or("Нельзя создать эскиз")?;
                let studio = d.studio.as_mut().ok_or("Нет редактора эскиза")?;
                studio.filename = path.to_string_lossy().to_string();
                if let Err(err) = studio.import(d.spec.book.as_mut().ok_or("Нет эскиза")?)
                {
                    e.draft = None;
                    return Err(err);
                }
                d.sync_studio();
                return Ok(());
            }
            "canvas" | "decal" => {
                let (body, origin, x, y) = if self.key == "decal" {
                    let face = e.face.as_ref().ok_or("Выберите плоскую грань")?;
                    let p = &doc.parts[selected()?];
                    let inv = assembly::Pose::default().relative(p.spec.component.pose);
                    (
                        Some(p.spec.model_id),
                        inv.point(e.current_hit().ok_or("Выберите точку")?.point),
                        face.frame[0],
                        face.frame[1],
                    )
                } else {
                    (None, [b, c, 0.], [1., 0., 0.], [0., 1., 0.])
                };
                if doc.views.images.len() >= 12
                    || !path.is_file()
                    || path.metadata()?.len() > 2_000_000
                {
                    return Err("Проверьте PNG и количество изображений (до 12)".into());
                }
                let img = ModelImage {
                    png: std::fs::read(path)?,
                    width: a,
                    body,
                    origin,
                    x,
                    y,
                };
                if !img.valid() {
                    return Err("Проверьте размеры и формат PNG".into());
                }
                image::load_from_memory(&img.png)?;
                doc.views.images.push(img);
            }
            "mesh" | "meshbody" | "board" | "maker" | "mcmaster" | "traceparts" | "derive"
            | "insert" => {
                if !path.is_file() {
                    return Err("Укажите путь к существующему файлу".into());
                }
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase();
                if ext == "sldrcad" {
                    doc.append_components(
                        File::load(path.to_str().ok_or("Проверьте путь")?)?,
                        None,
                    )?;
                } else {
                    let mut s = Box::new(Session::default());
                    let path = std::path::absolute(path)?;
                    if self.key == "board" {
                        s.execute("file.insert_gerber", &json!({"set":path}))?;
                    } else if matches!(ext.as_str(), "step" | "stp") {
                        s.execute("file.insert_step", &json!({"path":path}))?;
                    } else if matches!(ext.as_str(), "stl" | "obj" | "3mf") {
                        s.execute("file.insert_mesh", &json!({"path":path}))?;
                        let names = s
                            .model
                            .state()
                            .bodies
                            .iter()
                            .map(|b| b.name.to_string())
                            .collect::<Vec<_>>();
                        for name in names {
                            s.execute("mesh.convert", &json!({"body":name}))?;
                        }
                    } else {
                        return Err("Нужен файл STEP, SLDRCAD или замкнутая сетка".into());
                    }
                    s.model.settle_import_checks();
                    let state = s.model.state();
                    if state.bodies.is_empty() {
                        return Err("В файле нет тел".into());
                    }
                    for item in &state.bodies {
                        let data = kernel::Body::from_record(item.body.try_record()?.clone())?;
                        doc.parts
                            .push(part(doc.next_id(), &item.name.to_string(), vec![data])?);
                        doc.selected = Some(doc.parts.len() - 1);
                    }
                }
            }
            _ => return Err("Проверьте команду".into()),
        }
        if doc.parts.len() > 100 {
            return Err("Превышен предел 100 тел".into());
        }
        doc.solve()?;
        e.change(doc);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pair_drives_link_and_study_use_the_same_coordinate() -> Result<()> {
        let menu = solid_rows("%assemble");
        let at = menu.iter().position(|row| row.0 == "%joint").unwrap();
        assert_eq!(&menu[at + 1..at + 3], KINEMATIC_PAIRS);
        assert_eq!(menu.iter().filter(|row| row.0 != "-").count(), 19);
        let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
        e.draft = None;
        e.doc = File::load(&crate::editor::home::sample_path("kinematic-pairs.sldrcad"))?;
        let run = |e: &mut Editor, key, ids, delta, ratio| -> Result<String> {
            e.pick_group(ids);
            e.solid_action(key);
            if key=="drive" {
                e.test_drive_increment(delta)?;
                return Ok(String::new());
            }
            let mut action = e.sk_ui.solid.extra.take().unwrap();
            action.v = [delta, ratio, 0., 0.];
            action.run(e)?;
            Ok(action.out)
        };
        let pose = |e: &Editor, i: usize| e.doc.parts[i].spec.component.pose;
        let (arm, slider) = (pose(&e, 1), pose(&e, 2));
        let report = run(&mut e, "study", vec![2], 2., 0.)?;
        assert!(report.contains("2.00 мм"));
        assert!(pose(&e, 2) == slider);
        run(&mut e, "drive", vec![1], 60., 0.)?;
        assert!(pose(&e, 1) != arm && pose(&e, 2) == slider);
        run(&mut e, "link", vec![1, 2], -60., -0.05)?;
        assert!((pose(&e, 2).t[2] - slider.t[2] - 3.).abs() < 1e-6);
        assert!((pose(&e, 1).t[0] - arm.t[0]).abs() < 1e-6);
        let restored = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert!((restored.parts[2].spec.component.pose.t[2] - slider.t[2] - 3.).abs() < 1e-6);
        e.travel(false);
        assert!(pose(&e, 2) == slider);
        Ok(())
    }

    #[test]
    fn catalogue_order_and_operations() -> Result<()> {
        for (group, count) in [
            (cat::CREATE, 25),
            (cat::MODIFY, 25),
            (cat::ASSEMBLE, 17),
            (cat::CONSTRUCT, 20),
            (cat::INSPECT, 18),
            (cat::INSERT, 12),
        ] {
            assert_eq!(group.iter().filter(|v| v.0 != "-").count(), count);
        }
        let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
        e.draft = None;
        e.doc = Document::default();
        for key in ["hole", "form"] {
            e.solid_action(key);
            assert!(e.model_tool.is_none() && e.sk_ui.solid.extra.is_none());
        }
        for (key, n) in [
            ("new", 1),
            ("material", 1),
            ("array", 3),
            ("radial", 5),
            ("copy", 6),
            ("fastener", 7),
            ("ucs", 7),
        ] {
            e.nav.picks = None;
            e.solid_action(key);
            let mut action = e.sk_ui.solid.extra.take().unwrap();
            if key == "ucs" {
                action.count_y = 0;
                assert!(action.run(&mut e).is_err());
                action.count_y = 2;
                action.v[2] = 15.;
            }
            action.run(&mut e).map_err(|err| format!("{key} · {err}"))?;
            assert_eq!(e.doc.parts.len(), n);
            let loaded = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
            assert_eq!(loaded.parts.len(), n);
            assert!(loaded.parts.iter().all(|p| p.volume > 0.));
            if key == "ucs" {
                assert_eq!(loaded.local_frame().0, [0., 0., 15.]);
                e.travel(false);
                assert_eq!(e.doc.local_frame().0, [0.; 3]);
            }
        }
        Ok(())
    }
}
