#![forbid(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod appearance;
use appearance::Themed;
mod editor;
mod view;
use eframe::egui::*;
use solidarcad_contracts::Plate;
use solidcore_tess::{Mesh, MeshTolerance};
use std::io::Write;
use view::Camera;

const INK: Color32 = Color32::from_rgb(18, 40, 77);
const MUTED: Color32 = Color32::from_rgb(85, 107, 141);

struct Model {
    plate: Plate,
    volume: f64,
    mesh: Mesh,
    step: String,
}
fn build(p: Plate) -> Result<Model, Box<dyn std::error::Error>> {
    let (body, volume) = solidarcad_step::build(p)?;
    let (record, _) = body.to_record()?;
    let size = p.width.hypot(p.height).hypot(p.thickness);
    let (plan, stats) = solidcore_tess::plan(&record, &MeshTolerance::display_of(size), size)
        .map_err(|e| format!("{e:?}"))?;
    let (mesh, rejected) = plan.evaluate();
    if !stats.unmeshed.is_empty() || !rejected.is_empty() || mesh.triangles.is_empty() {
        return Err("Не удалось построить все грани".into());
    }
    Ok(Model {
        plate: p,
        volume,
        mesh,
        step: solidarcad_step::step(&body)?,
    })
}

struct Studio {
    model: Model,
    draft: Plate,
    camera: Camera,
    texture: Option<(Camera, [usize; 2], TextureHandle)>,
    message: String,
    error: bool,
    output: String,
}
impl Studio {
    fn new(model: Model) -> Self {
        Self {
            draft: model.plate,
            model,
            camera: Camera::default(),
            texture: None,
            message: "Модель построена".into(),
            error: false,
            output: "Пластина.step".into(),
        }
    }
    fn apply(&mut self) {
        match build(self.draft) {
            Ok(m) => {
                self.model = m;
                self.texture = None;
                self.error = false;
                self.message = "Модель обновлена".into();
            }
            Err(e) => {
                self.error = true;
                self.message = match e.to_string().as_str() {
                    "HoleContact" => {
                        "Отверстия касаются друг друга или края. Измените размеры.".into()
                    }
                    "OutOfRange" => "Размеры должны быть от 0,1 до 2000 мм".into(),
                    _ => format!("Ошибка построения: {e}"),
                };
            }
        }
    }
    fn export(&mut self) {
        let path = std::path::Path::new(self.output.trim());
        if !matches!(
            path.extension().and_then(|v| v.to_str()),
            Some("step" | "stp" | "STEP" | "STP")
        ) {
            self.message = "Укажите файл .step или .stp".into();
            self.error = true;
            return;
        }
        let result = std::fs::File::create_new(path).and_then(|mut f| {
            f.write_all(self.model.step.as_bytes())?;
            f.sync_all()
        });
        self.error = result.is_err();
        self.message = match result {
            Ok(()) => format!(
                "Сохранено: {}",
                path.canonicalize()
                    .unwrap_or_default()
                    .display()
                    .to_string()
                    .trim_start_matches(r"\\?\")
            ),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                "Файл существует. Выберите другое имя.".into()
            }
            Err(e) => e.to_string(),
        }
    }
    fn panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(8., 10.);
        ui.label(RichText::new("Пластина").size(23.).strong().color(ui.colors().ink));
        ui.label(RichText::new("Два сквозных отверстия").color(ui.colors().muted));
        ui.add_space(5.);
        ui.separator();
        ui.label(
            RichText::new("РАЗМЕРЫ  /  мм")
                .size(12.)
                .strong()
                .color(ui.colors().accent),
        );
        Grid::new("dims")
            .min_col_width(86.)
            .spacing([12., 10.])
            .show(ui, |ui| {
                let p = &mut self.draft;
                for (name, v) in [
                    ("Ширина", &mut p.width),
                    ("Высота", &mut p.height),
                    ("Толщина", &mut p.thickness),
                    ("Диаметр Ø", &mut p.diameter),
                    ("Отступ оси", &mut p.inset),
                ] {
                    ui.label(name);
                    ui.add_sized(
                        [108., 30.],
                        DragValue::new(v)
                            .speed(0.1)
                            .range(0.1..=2000.)
                            .max_decimals(3),
                    )
                    .on_hover_text("Щёлкните для ввода или тяните влево и вправо");
                    ui.end_row();
                }
            });
        ui.horizontal(|ui| {
            if ui
                .add_sized(
                    [140., 34.],
                    Button::new(RichText::new("Применить").color(Color32::WHITE)).fill(ui.colors().accent),
                )
                .clicked()
            {
                self.apply();
            }
            if ui
                .add_sized([78., 34.], Button::new("Сброс"))
                .on_hover_text("Вернуть исходную пластину 80 × 50 × 4")
                .clicked()
            {
                self.draft = Plate::SAMPLE;
                self.apply();
            }
        });
        let p = self.model.plate;
        let dirty = self.draft != p;
        if dirty {
            ui.colored_label(ui.colors().muted, "На экране прежние размеры");
        }
        ui.separator();
        ui.label(
            RichText::new("СВОЙСТВА ТЕЛА")
                .size(12.)
                .strong()
                .color(ui.colors().accent),
        );
        ui.label(format!("Межосевое     {:.2} мм", p.width - 2. * p.inset));
        ui.label(format!("Объём             {:.3} мм³", self.model.volume));
        ui.separator();
        ui.label(RichText::new("ЭКСПОРТ STEP").size(12.).strong().color(ui.colors().accent));
        ui.add_sized([226., 28.], TextEdit::singleline(&mut self.output))
            .on_hover_text("Имя файла или полный путь");
        if ui
            .add_enabled(
                !dirty,
                Button::new("Сохранить STEP").min_size(vec2(226., 32.)),
            )
            .clicked()
        {
            self.export();
        }
        ui.colored_label(
            if self.error {
                ui.colors().warning
            } else {
                ui.colors().accent
            },
            &self.message,
        );
    }
    fn canvas(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if response.dragged() {
            let d = response.drag_delta();
            self.camera.rotate(d.x, d.y);
        }
        if response.hovered() {
            let y = ui.input(|i| i.smooth_scroll_delta.y);
            self.camera.scale((y * 0.004).exp());
        }
        if response.double_clicked() {
            self.camera = Camera::default();
        }
        let painter = ui.painter_at(rect);
        let c = rect.center();
        for x in -((rect.width() / 48.) as i32)..=((rect.width() / 48.) as i32) {
            for y in -((rect.height() / 48.) as i32)..=((rect.height() / 48.) as i32) {
                painter.circle_filled(
                    c + vec2(x as f32, y as f32) * 24.,
                    1.,
                    ui.colors().pair(Color32::from_rgb(199, 213, 225), ui.colors().border),
                );
            }
        }
        let factor = (1800. / rect.width().max(rect.height())).min(1.6);
        let size = [
            (rect.width() * factor).max(2.) as usize,
            (rect.height() * factor).max(2.) as usize,
        ];
        if self
            .texture
            .as_ref()
            .is_none_or(|(cam, s, _)| *cam != self.camera || *s != size)
        {
            let image = view::render(&self.model.mesh, self.model.plate, self.camera, size);
            self.texture = Some((
                self.camera,
                size,
                ui.ctx().load_texture("body", image, TextureOptions::LINEAR),
            ));
        }
        if let Some((_, _, tex)) = &self.texture {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        let origin = rect.left_bottom() + vec2(68., -70.);
        for (dir, name, col) in [
            ([1., 0., 0.], "X", Color32::from_rgb(195, 70, 62)),
            ([0., 1., 0.], "Y", ui.colors().accent),
            ([0., 0., 1.], "Z", Color32::from_rgb(35, 103, 193)),
        ] {
            let [x, y, _] = self.camera.project(dir);
            let d = vec2(x, y);
            if d.length() > 0.05 {
                painter.arrow(origin, d * 38., Stroke::new(2., col));
                painter.text(
                    origin + d * 51.,
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(14.),
                    col,
                );
            }
        }
        let p = self.model.plate;
        painter.text(
            rect.left_top() + vec2(20., 18.),
            Align2::LEFT_TOP,
            format!(
                "{} × {} × {} мм    /    2 × Ø{}",
                p.width, p.height, p.thickness, p.diameter
            ),
            FontId::proportional(16.),
            ui.colors().muted,
        );
    }
}
impl Studio {
    fn status(&self, ctx: &Context) {
        TopBottomPanel::bottom("status").frame(Frame::new().fill(ctx.colors().panel).inner_margin(9)).show(ctx,|ui|{
            ui.label(RichText::new("ЛКМ — вращение     •     Колесо — масштаб     •     Двойной щелчок — исходный вид").size(13.).color(ui.colors().muted));
        });
    }

    fn viewport(&mut self, ctx: &Context) {
        CentralPanel::default()
            .frame(Frame::new().fill(ctx.colors().pair(Color32::from_rgb(236, 242, 247), ctx.colors().wash)))
            .show(ctx, |ui| {
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    ui.add_space(12.);
                    for (title, yaw, tilt) in [
                        ("Изометрия", -0.55, 0.84),
                        ("Сверху", 0., 0.),
                        ("Спереди", 0., std::f32::consts::FRAC_PI_2),
                    ] {
                        if ui.add_sized([98., 30.], Button::new(title)).clicked() {
                            self.camera = Camera {
                                yaw,
                                tilt,
                                zoom: 1.,
                                ..Default::default()
                            };
                        }
                    }
                    ui.separator();
                    if ui.button(" − ").clicked() {
                        self.camera.scale(0.8);
                    }
                    if ui
                        .button(format!("{:.0} %", self.camera.zoom * 100.))
                        .on_hover_text("Сбросить масштаб")
                        .clicked()
                    {
                        self.camera.zoom = 1.;
                    }
                    if ui.button(" + ").clicked() {
                        self.camera.scale(1.25);
                    }
                });
                self.canvas(ui);
            });
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if matches!(args.as_slice(), [flag] if flag == "--version") {
        println!("Kinetra {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if let [cmd, target] = args.as_slice()
        && cmd == "--sketch-tools"
    {
        return editor::commands(target);
    }
    if let [cmd, input, selector, mode, target] = args.as_slice()
        && cmd == "--sketch"
    {
        return editor::export_choice(input, selector, mode, target);
    }
    if let [cmd, input, target] = args.as_slice()
        && cmd == "--sketch"
    {
        return editor::export_sketch(input, target);
    }
    if let [cmd, input, target] = args.as_slice()
        && cmd == "--spec"
    {
        return editor::specification(input, target);
    }
    if let [cmd, input, target] = args.as_slice()
        && cmd == "--drawing"
    {
        return editor::draw(input, target);
    }
    if let [cmd, input, target] = args.as_slice()
        && cmd == "--export-components"
    {
        return editor::export_components(input, target);
    }
    if let [cmd, input, name, target] = args.as_slice()
        && cmd == "--export-configuration"
    {
        return editor::export_configuration(input, name, target);
    }
    let model = build(Plate::SAMPLE)?;
    let icon = image::load_from_memory(include_bytes!("../../../assets/ui/kinetra-icon.png"))?
        .into_rgba8();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(IconData {
                width: icon.width(),
                height: icon.height(),
                rgba: icon.into_raw(),
            })
            .with_inner_size(if cfg!(feature = "manual-audit") {
                [1130., 730.]
            } else {
                [1440., 900.]
            })
            .with_min_inner_size(editor::MIN_WORKBENCH),
        ..Default::default()
    };
    eframe::run_native(
        concat!("Кинетра ", env!("CARGO_PKG_VERSION"), " — Параметрическое моделирование"),
        options,
        Box::new(move |cc| {
            editor::theme(&cc.egui_ctx);
            #[cfg(feature = "manual-audit")]
            if args.is_empty() {
                return Ok(Box::new(editor::Manual::new()));
            }
            let mut editor = editor::Editor::new(Studio::new(model));
            if let Some(state) = &cc.wgpu_render_state {
                editor.enable_gpu(state);
            }
            if let [cmd, path] = args.as_slice()
                && cmd == "--edit-sketch"
            {
                editor.open_project(path);
                editor.open_first_sketch();
            }
            if args.first().is_some_and(|s| s=="--simulation") {
                editor.open_simulation(args.get(1).map(String::as_str));
            } else if args.first().is_some_and(|s| s=="--arduino") {
                editor.open_arduino(args.get(1).map(String::as_str));
            } else if let [path] = args.as_slice() && path.ends_with(".ino") {
                editor.open_arduino(Some(path));
            } else if let [path] = args.as_slice() {
                editor.open_project(path);
            }
            if let [cmd, path] = args.as_slice()
                && cmd == "--edit-extrusion"
            {
                editor.open_extrusion(path);
            }
            if let [cmd, path] = args.as_slice()
                && cmd == "--edit-revolution"
            {
                editor.open_revolution(path);
            }
            if let [cmd, path] = args.as_slice()
                && cmd == "--edit-pipe"
            {
                editor.open_pipe(path);
            }
            if let [cmd, path] = args.as_slice()
                && cmd == "--edit-drawing"
            {
                editor.open_drawing(path);
            }
            Ok(Box::new(editor))
        }),
    )?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model_and_camera() {
        let mut app = Studio::new(build(Plate::SAMPLE).unwrap());
        let pixels = |cam| view::render(&app.model.mesh, app.model.plate, cam, [400, 400]).pixels;
        let mut cam = Camera {
            yaw: 0.,
            tilt: 0.,
            zoom: 1.,
            ..Default::default()
        };
        let top = pixels(cam);
        assert!(top[200 * 400 + 200].a() > 0);
        for x in [101, 299] {
            assert_eq!(top[200 * 400 + x].a(), 0);
        }
        cam.rotate(45., 72.);
        let rotated = pixels(cam);
        assert_ne!(top, rotated);
        cam.scale(1.3);
        assert_ne!(rotated, pixels(cam));
        app.draft.width = 24.;
        app.apply();
        assert!(app.error);
        assert_eq!(app.model.plate, Plate::SAMPLE);
        app.draft.width = 100.;
        app.apply();
        assert!(!app.error);
        assert!((app.model.volume - 19773.805329).abs() < 0.001);
        assert!(app.model.step.contains("MANIFOLD_SOLID_BREP"));
    }
}
