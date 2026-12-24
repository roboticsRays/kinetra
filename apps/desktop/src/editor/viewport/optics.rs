//! Direction changes use the same command as the native navigator. The
//! application stores tilt from +Z and a normalised pan, the engine uses
//! elevation above XY and a world-space target.
use super::*;
use serde_json::{Value, json};
use std::f64::consts::FRAC_PI_2;

type Frame = [[i8; 3]; 3];
const WORLD: Frame = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

fn in_frame(cam: Camera, b: Frame) -> Camera {
    let coordinates = |index: usize| b.map(|axis| cam.project(axis.map(|v| v as f32))[index]);
    let mut res = cam;
    let [x, y, z] = coordinates(2);
    res.tilt = x.hypot(y).atan2(z);
    res.yaw = if x.hypot(y) < 1e-6 {
        0.
    } else {
        (-x).atan2(-y)
    };
    res.roll = 0.;
    let [a, b, _] = res.project(coordinates(1).map(|v| -v));
    res.roll = -a.atan2(-b);
    res
}

fn turn(camera: Camera, axes: Option<Frame>, mut request: Value) -> Result<Camera> {
    solidcraft_engine::cmd::install(&[("cam", solidcraft_engine_cam::COMMANDS)]);
    let basis = axes.unwrap_or(WORLD);
    let inverse = std::array::from_fn(|i| basis.map(|axis| axis[i]));
    let local = in_frame(camera, basis);
    let pitch = (FRAC_PI_2 - local.tilt as f64).clamp(-FRAC_PI_2, FRAC_PI_2);
    request["camera"] =
        json!({"yaw":local.yaw,"pitch":pitch,"roll":local.roll,"target":[0,0,0],"distance":200.});
    let response = solidcraft_engine::Session::default().execute("view.navigate", &request)?;
    let angle = |k: &str| {
        response["camera"][k]
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or("Некорректный угол камеры")
    };
    let next = Camera {
        yaw: angle("yaw")? as f32,
        tilt: (FRAC_PI_2 - angle("pitch")?) as f32,
        roll: angle("roll")? as f32,
        ..camera
    };
    Ok(in_frame(next, inverse))
}

pub(in crate::editor) struct Settings {
    folded: [bool; 3],
    direction: [f64; 3],
    focal: f32,
    lens: Lens,
    fit: bool,
    pivot: bool,
    error: String,
}

impl Editor {
    pub(super) fn camera_button(&mut self, ui: &mut Ui) {
        if ui.button("Направление и объектив…").clicked() {
            self.open_optics();
            ui.close_menu();
        }
    }

    pub(in crate::editor) fn open_optics(&mut self) {
        self.nav.spin = false;
        self.nav.motion = None;
        self.shell.hide_right = false;
        self.nav.optics = Some(self.camera_settings());
    }
    fn camera_settings(&self) -> Settings {
        let axes = self.doc.views.axes.unwrap_or(WORLD);
        let dir = in_frame(self.camera, axes).project_axes().map(|p| {
            let v = p[2] as f64;
            if v.abs() < 1e-6 { 0. } else { v }
        });
        Settings {
            folded: [false; 3],
            direction: dir,
            focal: self.camera.focal_mm,
            lens: self.camera.lens,
            fit: false,
            pivot: false,
            error: String::new(),
        }
    }
    pub(super) fn turn_camera(&mut self, request: Value) {
        match turn(self.camera, self.doc.views.axes, request) {
            Ok(next) => {
                self.nav.spin = false;
                self.camera = next;
                self.texture = None;
            }
            Err(err) => self.message = err.to_string(),
        }
    }
    fn apply_optics(&mut self, form: &Settings) -> Result<()> {
        let d = form.direction;
        let length = d[0].hypot(d[1]).hypot(d[2]);
        if !length.is_finite() || length <= 1e-10 || length > 2. {
            return Err("Длина вектора должна быть больше нуля и не больше 2".into());
        }
        let mut next = turn(self.camera, self.doc.views.axes, json!({"direction":d}))?;
        next.lens = form.lens;
        next.focal_mm = form.focal;
        if form.fit {
            next.fit();
        } else if form.pivot {
            let at = self
                .selected_surface()
                .ok_or("Выберите точку на грани")?
                .point
                .map(|x| x as f32);
            let (r, _) = self.nav.scene_frame.ok_or("Нет области модели")?;
            let old = self.scene_projection(r).ok_or("Нет видимых тел")?;
            let new = self
                .projection_with_camera(r, next)
                .ok_or("Нет видимых тел")?;
            let (a, b) = (old.point(at), new.point(at));
            let size = r.width().min(r.height());
            for k in 0..2 {
                next.pan[k] += (a[k] - b[k]) / size;
            }
        }
        if !next.valid() {
            return Err("Проверьте параметры камеры".into());
        }
        self.camera = next;
        self.nav.spin = false;
        self.texture = None;
        Ok(())
    }

    pub(in crate::editor) fn optics_panel(&mut self, ui: &mut Ui) {
        let Some(mut f) = self.nav.optics.take() else {
            return;
        };
        let mut form =
            settings::Form::begin(ui, "Orbit", "Направление и объектив", !f.error.is_empty());
        if form.reset {
            f = self.camera_settings();
        }
        form.body(ui, "lens", |ui| {
            if settings::section(ui, "Направление", &mut f.folded[0]) {
                ui.small("От модели к камере в осях вида");
                settings::field(ui, "Вид", |ui| {
                    let options = [
                        ("Спереди", [0., -1., 0.]),
                        ("Сверху", [0., 0., 1.]),
                        ("Справа", [1., 0., 0.]),
                        ("Изометрия", [1., -1., 1.]),
                    ];
                    let normalized = |d: [f64; 3]| {
                        let m = d.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
                        d.map(|c| c / m.max(1e-9))
                    };
                    let selected = options
                        .iter()
                        .find(|(_, d)| {
                            normalized(f.direction)
                                .iter()
                                .zip(d)
                                .all(|(a, b)| (a - b).abs() < 1e-5)
                        })
                        .map_or("Произвольно", |v| v.0);
                    ComboBox::from_id_salt("view-preset")
                        .width(ui.available_width())
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            for (title, v) in options {
                                if ui.selectable_label(title == selected, title).clicked() {
                                    f.direction = v;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    let w = (ui.available_width() / 3. - 26.).max(32.);
                    for (axis, d) in ["X", "Y", "Z"].into_iter().zip(&mut f.direction) {
                        ui.colored_label(ui.colors().muted, axis);
                        ui.add_sized(
                            [w, ui.spacing().interact_size.y],
                            DragValue::new(d).speed(0.01).max_decimals(6),
                        );
                    }
                });
            }
            if settings::section(ui, "Объектив", &mut f.folded[1]) {
                settings::field(ui, "Проекция", |ui| {
                    settings::combo(
                        ui,
                        "lens-type",
                        &mut f.lens,
                        &[
                            (Lens::Parallel, "Ортогональная", true),
                            (Lens::Perspective, "Перспективная", true),
                            (Lens::Hybrid, "Ортогональная на гранях", true),
                        ],
                    )
                });
                ui.add_enabled_ui(f.lens != Lens::Parallel, |ui| {
                    let mut mm = f.focal as f64;
                    settings::field(ui, "Фокусное", |ui| {
                        settings::measure(ui, ui.max_rect(), &mut mm, true, "мм", 1., 18.0..=300.)
                    });
                    f.focal = mm as f32;
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - 4. * ui.spacing().item_spacing.x) / 5.;
                        for mm in [24., 35., 50., 85., 135.] {
                            if ui
                                .add_sized(
                                    [width, ui.spacing().interact_size.y],
                                    Button::new(format!("{mm}")).selected(f.focal == mm),
                                )
                                .clicked()
                            {
                                f.focal = mm;
                            }
                        }
                    });
                    ui.small("Короткая сторона кадра при 1× равна 24 мм.");
                    if ui.button("Вернуть объектив").clicked() {
                        f.focal = Camera::default().focal_mm;
                    }
                });
            }
            if settings::section(ui, "Кадрирование", &mut f.folded[2]) {
                if ui.checkbox(&mut f.fit, "Вписать модель").changed() && f.fit {
                    f.pivot = false;
                }
                let point = self.selected_surface().is_some();
                if !point {
                    f.pivot = false;
                }
                if ui
                    .add_enabled(
                        point,
                        Checkbox::new(&mut f.pivot, "Удерживать выбранную точку на экране"),
                    )
                    .changed()
                    && f.pivot
                {
                    f.fit = false;
                }
            }
        });
        form.finish(ui, true, &f.error);
        if form.cancel {
            return;
        }
        if form.apply {
            match self.apply_optics(&f) {
                Ok(()) => return,
                Err(err) => {
                    f.error = err.to_string();
                    ui.ctx().request_repaint();
                }
            }
        }
        self.nav.optics = Some(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2 as QUARTER, FRAC_PI_4 as EIGHTH};

    fn assert_same_basis(a: Camera, b: Camera) {
        for (u, v) in a
            .project_axes()
            .into_iter()
            .flatten()
            .zip(b.project_axes().into_iter().flatten())
        {
            assert!((u - v).abs() < 2e-5, "{a:?} {b:?}");
        }
    }

    #[test]
    fn native_turns_match_cli_and_preserve_local_axes() -> Result<()> {
        let front = Camera::default().turned(0., QUARTER);
        // SolidCraft CLI 0.63, camera [yaw,pitch,roll]=[0,0,0].
        let right = turn(front, None, json!({"action":"right","degrees":45}))?;
        assert_same_basis(right, front.turned(-EIGHTH, QUARTER));
        let clockwise = turn(front, None, json!({"action":"clockwise"}))?;
        assert_same_basis(
            clockwise,
            Camera {
                roll: QUARTER,
                ..front
            },
        );
        let iso = turn(front, None, json!({"direction":[1,-1,1]}))?;
        assert_same_basis(iso, Camera::default());
        let local = [[0, 1, 0], [0, 0, 1], [1, 0, 0]];
        let inv = std::array::from_fn(|i| local.map(|a| a[i]));
        for a in [
            front,
            iso,
            clockwise,
            front.turned(1.2, 0.),
            front.turned(-0.2, 3.8),
        ] {
            assert_same_basis(in_frame(in_frame(a, local), inv), a);
            let custom = turn(a, Some(local), json!({"direction":[0,0,1]}))?;
            assert!(custom.project([1., 0., 0.])[2] > 0.99999);
            let mut rotation = a;
            for _ in 0..4 {
                rotation = turn(rotation, Some(local), json!({"action":"up"}))?;
            }
            assert_same_basis(rotation, a);
        }
        Ok(())
    }

    #[test]
    fn focal_length_project_pick_and_pivot_roundtrip() -> Result<()> {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = File::load(&home::sample_path("view3d-rays.sldrcad"))?;
        let old: Camera = serde_json::from_value(json!({"zoom":1.0}))?;
        assert_eq!(old.focal_mm, Camera::default().focal_mm);
        for dpi in [1., 1.5, 2.] {
            let r = Rect::from_min_size(pos2(100., 120.), vec2(870., 510.) / dpi);
            e.nav.scene_frame = Some((r, dpi));
            e.camera = Camera::default().turned(0., 0.);
            let pos = r.center() + vec2(3., 4.);
            let h = e.hits_at(r, pos)?[0];
            e.select_hit(h);
            let initial = e.doc.bytes()?;
            let q = h.point.map(|v| v as f32);
            let mut form = Settings {
                folded: [false; 3],
                direction: [0., 0., 0.],
                lens: Lens::Perspective,
                focal: 35.,
                fit: false,
                pivot: true,
                error: String::new(),
            };
            let original = e.camera;
            for bad in [[0., 0., 0.], [1., 2., 3.], [0., f64::NAN, 0.]] {
                form.direction = bad;
                assert!(e.apply_optics(&form).is_err());
                assert_eq!(e.camera, original);
            }
            form.direction = [1., -1., 1.];
            let mut previous = None;
            for focal in [18., 35., 85., 300.] {
                form.focal = focal;
                e.apply_optics(&form)?;
                let p = e.scene_projection(r).unwrap();
                let [x, y, _] = p.point(q);
                assert!((r.min + vec2(x, y)).distance(pos) < 0.002);
                let (o, d) = p.ray([x, y]);
                let distance = (0..3).map(|k| (h.point[k] - o[k]) * d[k]).sum::<f64>();
                for k in 0..3 {
                    assert!((o[k] + d[k] * distance - h.point[k]).abs() < 1e-4)
                }
                assert!(previous.is_none_or(|v| distance > v));
                previous = Some(distance);
            }
            form.fit = true;
            form.pivot = false;
            e.apply_optics(&form)?;
            assert_eq!(e.camera.pan, [0., 0.]);
            assert_eq!(e.camera.zoom, 1.);
            assert!(initial == e.doc.bytes()?);
        }
        e.doc.views.save(None, "300 мм", e.camera)?;
        let reopened = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert_eq!(reopened.views.named["300 мм"].focal_mm, 300.);
        Ok(())
    }
}
