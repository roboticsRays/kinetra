//! Print and simulator exports use a transient design. The assembly and
//! timeline stay in their original pose; orientation is applied to output only.
use super::*;
use eframe::egui::Button;
use serde_json::json;
use solidcraft_engine::{Session, kernel::api::record::brep::Surface};
use std::path::{Path, PathBuf};
const SHAPES: [(&str, &str); 6] = [
    ("auto", "Авто"),
    ("mesh", "Сетка"),
    ("box", "Параллелепипед"),
    ("cylinder", "Цилиндр"),
    ("sphere", "Сфера"),
    ("none", "Нет"),
];
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Face {
    local: [f64; 3],
    normal: [f64; 3],
}
impl Face {
    fn new(part: &Part, h: Hit) -> Result<Self> {
        let pose = assembly::Pose::default().relative(part.spec.component.pose);
        let local = pose.point(h.point);
        let n = Support::pick(part.local(), h.id)
            .map_err(|_| "Для печати нужна плоская грань тела")?
            .frame[2];
        let f = Self { local, normal: n };
        if f.resolve(part)? != h.id {
            return Err("Выберите точку внутри плоской грани".into());
        }
        Ok(f)
    }
    fn resolve(self, part: &Part) -> Result<u32> {
        let geometry = part.pick_geometry()?;
        let point = part.spec.component.pose.point(self.local);
        let mut matched = None;
        let rec = geometry.try_record()?;
        for (i, f) in rec.faces.iter().enumerate() {
            if !matches!(
                f.surface,
                Surface::Plane { .. } | Surface::PlaneThrough { .. }
            ) || geometry.face_normal_at(i, point.into())?.is_none()
            {
                continue;
            }
            if matched.is_some() {
                return Err("Точка на стыке граней. Выберите опору заново".into());
            }
            let n = Support::pick(part.local(), i as u32)?.frame[2];
            if (0..3).any(|j| (n[j] - self.normal[j]).abs() > 1e-6) {
                return Err("Изменилось направление опоры печати".into());
            }
            matched = Some(i as u32);
        }
        matched.ok_or("Опора печати потеряна. Назначьте грань повторно".into())
    }
    fn install(self, p: &Part, s: &mut Session) -> Result<u32> {
        let id = self.resolve(p)?;
        let name = format!("B{}", p.spec.model_id);
        let point = p.spec.component.pose.point(self.local);
        s.execute("body.print_face", &json!({"body":name,"point":point}))?;
        let state = s.execute("body.print_faces", &json!({"bodies":[name]}))?;
        if state["all_set"] != true {
            return Err("Ядро не подтвердило грань печати".into());
        }
        Ok(id)
    }
}
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Settings {
    face: Option<Face>,
    shape: usize,
}
impl Views {
    pub(super) fn validate_production(&self) -> Result<()> {
        if self.production.len() > 100
            || self.production.iter().any(|(id, v)| {
                *id == 0
                    || v.shape >= SHAPES.len()
                    || v.face.is_some_and(|f| {
                        f.local.iter().any(|c| !c.is_finite() || c.abs() > 1e9)
                            || !((f.normal.iter().map(|x| x * x).sum::<f64>() - 1.).abs() < 1e-6)
                    })
            })
        {
            return Err("Проверьте опоры печати и формы столкновений".into());
        }
        Ok(())
    }
}
enum Action {
    Mark,
    Clear,
    Shape(usize),
    Check,
    Save(Format),
}
#[derive(Clone, Copy, PartialEq)]
enum Format {
    Stl,
    ThreeMf,
    Robot,
}
impl Format {
    fn ext(self) -> &'static str {
        match self {
            Self::Stl => "stl",
            Self::ThreeMf => "3mf",
            Self::Robot => "urdf",
        }
    }
}
impl Document {
    fn production_settings(&self, p: &Part) -> Settings {
        self.views
            .production
            .get(&p.spec.model_id)
            .copied()
            .unwrap_or_default()
    }
    fn check_print(&self) -> Result<String> {
        let mut s = workbench::finished_session(self)?;
        let mut out = vec![];
        for (i, p) in self.finished_parts() {
            let status = match self.production_settings(p).face {
                None => "не задана".into(),
                Some(f) => match f.install(p, &mut s) {
                    Ok(id) => format!("грань {}", id + 1),
                    Err(err) => format!("потеряна · {err}"),
                },
            };
            out.push(format!(
                "B{} · {} · {status}",
                p.spec.model_id,
                self.name(i)
            ));
        }
        if out.is_empty() {
            return Err("В документе нет тел".into());
        }
        Ok(out.join("\n"))
    }
    fn export_production(&self, parent: &Path, format: Format) -> Result<PathBuf> {
        if parent.as_os_str().is_empty() || !parent.is_dir() {
            return Err("Укажите существующую папку для экспорта".into());
        }
        self.views.validate_production()?;
        if self.parts.is_empty() {
            return Err("В документе нет тел".into());
        }
        let mut s = if format == Format::Robot {
            workbench::finished_session(self)?
        } else {
            workbench::session(self)?
        };
        let (command, mut params, name) = if format == Format::Robot {
            for (_, p) in self.finished_parts() {
                let shape = SHAPES[self.production_settings(p).shape].0;
                s.execute(
                    "body.collision",
                    &json!({"body":format!("B{}",p.spec.model_id),"shape":shape}),
                )?;
            }
            ("file.export_urdf", json!({}), "assembly".to_owned())
        } else {
            let p = &self.parts[self.selected.ok_or("Выберите тело для печати")?];
            let f = self
                .production_settings(p)
                .face
                .ok_or("Задайте грань печати для выбранного тела")?;
            f.install(p, &mut s)?;
            let name = format!("B{}", p.spec.model_id);
            (
                if format == Format::Stl {
                    "file.export_stl"
                } else {
                    "file.export_3mf"
                },
                json!({"bodies":[name],"lay_on_print_faces":true}),
                name,
            )
        };
        // Isolate generated mesh sidecars and never overwrite an earlier export.
        let parent = std::path::absolute(parent)?;
        let label = if format == Format::Robot {
            "Robot"
        } else {
            "Print"
        };
        let mut n = 1;
        let dir = loop {
            let path = parent.join(format!("{label}-{n:03}"));
            match std::fs::create_dir(&path) {
                Ok(()) => break path,
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists && n < 10000 => n += 1,
                Err(err) => return Err(err.into()),
            }
        };
        let path = dir.join(format!("{name}.{}", format.ext()));
        params["path"] = json!(path);
        if let Err(why) = s.execute(command, &params) {
            let _ = std::fs::remove_dir(&dir);
            return Err(format!("Ошибка экспорта в {} · {why}", dir.display()).into());
        }
        if !path.is_file() || path.metadata()?.len() == 0 {
            return Err("Файл экспорта не создан".into());
        }
        Ok(path)
    }
}
impl Editor {
    pub(super) fn print_shortcut(&mut self) {
        self.nav.production.open = true;
        match self.production_action(Action::Mark, Path::new(".")) {
            Ok(msg) => {
                self.nav.production.result = msg;
                self.nav.production.error = false;
            }
            Err(err) => {
                self.nav.production.result = err.to_string();
                self.nav.production.error = true;
            }
        }
        self.nav.production.revision = self.doc.revision;
    }
    fn production_action(&mut self, action: Action, parent: &Path) -> Result<String> {
        match action {
            Action::Check => return self.doc.check_print(),
            Action::Save(format) => {
                return Ok(format!(
                    "Готово · {}",
                    self.doc.export_production(parent, format)?.display()
                ));
            }
            _ => {}
        }
        let i = self.doc.selected.ok_or("Выберите тело")?;
        let p = &self.doc.parts[i];
        let key = p.spec.model_id;
        let mut v = self.doc.production_settings(p);
        let mut session = workbench::session(&self.doc)?;
        let name = format!("B{key}");
        let msg = match action {
            Action::Mark => {
                let h = self
                    .current_hit()
                    .ok_or("Щёлкните плоскую грань в окне 3D")?;
                let f = Face::new(p, h)?;
                let k = f.install(p, &mut session)?;
                v.face = Some(f);
                format!("Опора печати · {name} · грань {}", k + 1)
            }
            Action::Clear => {
                session.execute("body.print_face", &json!({"body":name}))?;
                v.face = None;
                format!("Опора печати снята · {name}")
            }
            Action::Shape(k) => {
                let (shape, label) = SHAPES.get(k).ok_or("Проверьте форму")?;
                session.execute("body.collision", &json!({"body":name,"shape":shape}))?;
                v.shape = k;
                format!("Форма столкновений · {name} · {label}")
            }
            _ => unreachable!(),
        };
        if v != self.doc.production_settings(p) {
            let mut d = self.doc.clone();
            if v == Settings::default() {
                d.views.production.remove(&key);
            } else {
                d.views.production.insert(key, v);
            }
            d.views.validate_production()?;
            let (last, group, solo) = (self.nav.hit, self.nav.picks.clone(), self.solo);
            self.change(d);
            self.nav.hit = last;
            self.nav.picks = group;
            self.solo = solo;
        }
        Ok(msg)
    }
}
#[derive(Default)]
pub(super) struct Panel {
    movable: bool,
    pub open: bool,
    parent: String,
    initialized: bool,
    result: String,
    error: bool,
    revision: u64,
}
impl Panel {
    pub(super) fn show(&mut self, ctx: &Context, e: &mut Editor) {
        if !self.open {
            return;
        }
        if self.revision != e.doc.revision {
            self.result.clear();
            self.revision = e.doc.revision;
        }
        if !self.initialized {
            self.initialized = true;
            self.parent = Path::new(&e.path)
                .parent()
                .filter(|p| p.is_dir())
                .and_then(|p| p.to_str())
                .unwrap_or(".")
                .into();
        }
        let mut action = None;
        Window::new("Печать и робот")
            .open(&mut self.open)
            .default_width(370.)
            .default_height(420.)
            .movable(self.movable)
            .vscroll(true)
            .show(ctx, |ui| {
                if let Some(i) = e.doc.selected {
                    let p = &e.doc.parts[i];
                    let v = e.doc.production_settings(p);
                    ui.strong(format!("B{} · {}", p.spec.model_id, e.doc.name(i)));
                    ui.label(if v.face.is_some() {
                        "Опора печати задана"
                    } else {
                        "Опора печати не задана"
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Назначить выбранную грань").clicked() {
                            action = Some(Action::Mark);
                        }
                        if ui
                            .add_enabled(v.face.is_some(), Button::new("Снять"))
                            .clicked()
                        {
                            action = Some(Action::Clear);
                        }
                    });
                    ui.label("Форма столкновений в URDF");
                    ui.horizontal_wrapped(|ui| {
                        for (k, &(_, label)) in SHAPES.iter().enumerate() {
                            if ui.selectable_label(k == v.shape, label).clicked() {
                                action = Some(Action::Shape(k));
                            }
                        }
                    });
                } else {
                    ui.label("Выберите тело или плоскую грань.");
                }
                if ui.button("Проверить опоры готовых деталей").clicked()
                {
                    action = Some(Action::Check);
                }
                ui.separator();
                ui.label("Папка для экспорта");
                ui.add(TextEdit::singleline(&mut self.parent).desired_width(f32::INFINITY));
                ui.label("STL и 3MF сохраняют выбранное тело опорой на стол.");
                ui.label("URDF сохраняет готовые детали без подвижных соединений.");
                ui.label("Каждый экспорт создаёт новую подпапку.");
                ui.horizontal_wrapped(|ui| {
                    for (fmt, name) in [
                        (Format::Stl, "STL"),
                        (Format::ThreeMf, "3MF"),
                        (Format::Robot, "URDF"),
                    ] {
                        if ui.button(name).clicked() {
                            action = Some(Action::Save(fmt));
                        }
                    }
                });
                if let Some(a) = action {
                    match e.production_action(a, Path::new(self.parent.trim())) {
                        Ok(msg) => {
                            self.result = msg;
                            self.error = false;
                        }
                        Err(why) => {
                            self.result = why.to_string();
                            self.error = true;
                        }
                    }
                    self.revision = e.doc.revision;
                }
                ui.checkbox(&mut self.movable, "Перемещать окно");
                if self.error {
                    ui.colored_label(ui.colors().error, &self.result);
                } else {
                    ui.label(&self.result);
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> Result<Editor> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-motion.sldrcad"))?;
        let r = Rect::from_min_size(Pos2::ZERO, vec2(520., 400.));
        let h = e.hits_at(r, r.center())?[0];
        e.select_hit(h);
        Ok(e)
    }
    #[test]
    fn production_roundtrip_history_and_selection() -> Result<()> {
        let mut e = setup()?;
        let here = Path::new(".");
        e.production_action(Action::Mark, here)?;
        let name = e.doc.selected.unwrap();
        let k = e.doc.parts[name].spec.model_id;
        e.production_action(Action::Shape(2), here)?;
        assert_eq!(e.doc.views.production[&k].shape, 2);
        e.travel(false);
        assert_eq!(e.doc.views.production[&k].shape, 0);
        e.travel(true);
        assert_eq!(e.doc.file_format(), "solidarcad.sketch/24");
        e.doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        let msg = e.doc.check_print()?;
        assert!(msg.contains("не задана") && msg.contains("грань"), "{msg}");
        e.doc
            .views
            .production
            .get_mut(&k)
            .unwrap()
            .face
            .as_mut()
            .unwrap()
            .local = [200.; 3];
        assert!(e.doc.check_print()?.contains("потеряна"));
        assert!(e.doc.export_production(here, Format::Stl).is_err());
        e.production_action(Action::Clear, here)?;
        assert_eq!(e.doc.views.production[&k].shape, 2);
        e.doc.views.production.get_mut(&k).unwrap().shape = SHAPES.len();
        assert!(e.doc.views.validate().is_err());
        Ok(())
    }
    #[test]
    fn curved_face_cannot_be_a_print_bed() -> Result<()> {
        let mut e = setup()?;
        e.doc = File::load(&home::sample_path("view3d-pipe-result.sldrcad"))?;
        let r = Rect::from_min_size(Pos2::ZERO, vec2(740., 550.));
        let h = e.hits_at(r, r.center())?[0];
        e.select_hit(h);
        let before = e.doc.bytes()?;
        let why = e
            .production_action(Action::Mark, Path::new("."))
            .unwrap_err();
        assert!(why.to_string().contains("плоская"), "{why}");
        assert_eq!(before, e.doc.bytes()?);
        Ok(())
    }
    #[test]
    fn joint_urdf_uses_only_finished_plates() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-tabs-result.sldrcad"))?;
        let dir = std::env::temp_dir().join(format!(
            "solidarcad-joint-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&dir)?;
        let checked = d.check_print()?;
        assert_eq!(checked.lines().count(), 2);
        let path = d.export_production(&dir, Format::Robot)?;
        let xml = std::fs::read_to_string(path)?;
        let mass: f64 = xml
            .split_once("<mass value=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .parse()?;
        // Default kernel density 1.29e-6 kg/mm³.
        assert!((mass - (1908.0 + 4680.96) * 1.29e-6).abs() < 1e-8, "{xml}");
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn production_exports_use_copies() -> Result<()> {
        let mut e = setup()?;
        let dir = std::env::temp_dir().join(format!(
            "solidarcad-outputs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&dir)?;
        for k in 0..SHAPES.len() {
            e.production_action(Action::Shape(k), &dir)?;
        }
        e.production_action(Action::Shape(2), &dir)?;
        e.production_action(Action::Mark, &dir)?;
        let original = e.doc.bytes()?;
        assert!(
            e.doc
                .export_production(Path::new(""), Format::Robot)
                .is_err()
        );
        let path = e.doc.export_production(&dir, Format::Stl)?;
        let bytes = std::fs::read(path)?;
        assert!(bytes.len() > 84 && (bytes.len() - 84) % 50 == 0);
        let mut zmin = f32::INFINITY;
        for tri in bytes[84..].chunks_exact(50) {
            for k in [20, 32, 44] {
                zmin = zmin.min(f32::from_le_bytes(tri[k..k + 4].try_into().unwrap()));
            }
        }
        assert!(zmin.abs() < 1e-5, "{zmin}");
        let path = e.doc.export_production(&dir, Format::ThreeMf)?;
        assert_eq!(&std::fs::read(path)?[..2], b"PK");
        let robot = e.doc.export_production(&dir, Format::Robot)?;
        let xml = std::fs::read_to_string(robot)?;
        assert!(
            xml.contains("<robot") && xml.contains("<collision") && xml.contains("<box"),
            "{xml}"
        );
        assert_eq!(original, e.doc.bytes()?);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
