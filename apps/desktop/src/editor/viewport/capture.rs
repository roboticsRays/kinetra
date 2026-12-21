//! Presentation uses the regular CAD rasterizer without selection highlights.
//! Guides and panel layout are transient. The finished PNG contains pixels only.
use super::*;

pub(super) struct Capture {
    pub(super) open: bool,
    focus: bool,
    paused: bool,
    browser: bool,
    inspector: bool,
    strip: bool,
    swap: bool,
    stage: usize,
    aspect: usize,
    width: u32,
    height: u32,
    thirds: bool,
    safe: bool,
    center: bool,
    background: Color32,
    alpha: bool,
    exposure: f32,
    query: String,
    path: String,
    texture: Option<TextureHandle>,
    stamp: Option<(
        u64,
        u8,
        Camera,
        [usize; 2],
        f32,
        Color32,
        bool,
        bool,
        Option<usize>,
    )>,
    message: String,
}
impl Default for Capture {
    fn default() -> Self {
        Self {
            open: false,
            focus: false,
            paused: false,
            browser: true,
            inspector: true,
            strip: true,
            swap: false,
            stage: 2,
            aspect: 0,
            width: 1920,
            height: 1080,
            thirds: true,
            safe: false,
            center: false,
            background: Color32::WHITE,
            alpha: false,
            exposure: 1.,
            query: String::new(),
            path: String::new(),
            texture: None,
            stamp: None,
            message: String::new(),
        }
    }
}
const RATIOS: [(&str, u32, u32); 6] = [
    ("16:9", 16, 9),
    ("3:2", 3, 2),
    ("1:1", 1, 1),
    ("4:5", 4, 5),
    ("9:16", 9, 16),
    ("Свой", 0, 0),
];
impl Capture {
    fn dims(&self, limit: usize) -> [usize; 2] {
        let (_, mut w, mut h) = RATIOS[self.aspect];
        if w == 0 {
            w = self.width;
            h = self.height
        }
        let scale = limit as f64 / w.max(h) as f64;
        [w, h].map(|n| (n as f64 * scale).round().max(1.) as usize)
    }
    fn output_size(&self) -> [usize; 2] {
        if self.aspect == 5 {
            [self.width as usize, self.height as usize]
        } else {
            self.dims(self.width as usize)
        }
    }
    pub(super) fn render(&self, e: &Editor, size: [usize; 2]) -> Result<ColorImage> {
        let parts: Vec<_> = e
            .doc
            .parts
            .iter()
            .enumerate()
            .filter(|(i, _)| !e.doc.hidden.contains(i) && (!e.solo || e.doc.selected == Some(*i)))
            .map(|(_, p)| (&p.mesh, false))
            .collect();
        if parts.is_empty() {
            return Err("Нет видимых тел".into());
        }
        let mut img = view::scene_finished(
            &parts,
            Camera {
                zoom: e.camera.zoom * 1.14,
                ..e.camera
            },
            size,
            None,
            None,
            None,
            &e.scene_finishes(true),
        )
        .0;
        for pixel in &mut img.pixels {
            let [r, g, b, a] = pixel.to_array();
            let adjust = |c: u8| (c as f32 * self.exposure).min(a as f32) as u8;
            let col = Color32::from_rgba_premultiplied(adjust(r), adjust(g), adjust(b), a);
            *pixel = if self.alpha {
                col
            } else {
                self.background.blend(col)
            };
        }
        Ok(img)
    }
    fn write(&self, e: &Editor) -> Result<()> {
        use image::ImageEncoder;
        use std::io::Write;
        let path = std::path::Path::new(self.path.trim());
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            return Err("Нужно имя с расширением .png".into());
        }
        let [w, h] = self.output_size();
        let img = self.render(e, [w, h])?;
        let data: Vec<_> = img
            .pixels
            .into_iter()
            .flat_map(|p| p.to_srgba_unmultiplied())
            .collect();
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes).write_image(
            &data,
            w as u32,
            h as u32,
            image::ExtendedColorType::Rgba8,
        )?;
        let mut file = std::fs::File::create_new(path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        Ok(())
    }
    fn panel(&mut self, ui: &mut Ui, e: &mut Editor, browser: bool) {
        if browser {
            ui.strong("Виды документа");
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .desired_width(140.)
                    .hint_text("Найти вид"),
            );
            if ui.button("Главный вид").clicked() {
                e.go_home()
            }
            for (name, cam) in &e.doc.views.named {
                if name.to_lowercase().contains(&self.query.to_lowercase())
                    && ui.button(name).clicked()
                {
                    e.camera = *cam;
                    e.nav.spin = false;
                }
            }
            ui.menu_button("Сохранить вид", |ui| e.named_options(ui));
            ui.separator();
            for (i, (name, yaw, tilt)) in VIEWS.iter().enumerate() {
                if ui.button(*name).clicked() {
                    e.standard_view(i, *yaw, *tilt);
                }
            }
            return;
        }
        match self.stage {
            0 => {
                ui.strong("Стиль");
                for (s, n) in [
                    (Style::Edges, "С рёбрами"),
                    (Style::Shaded, "Закраска"),
                    (Style::Wire, "Каркас"),
                    (Style::Hidden, "Скрытые линии"),
                ] {
                    ui.radio_value(&mut e.camera.style, s, n);
                }
                ui.checkbox(&mut self.alpha, "Прозрачный фон");
                if !self.alpha {
                    ui.color_edit_button_srgba(&mut self.background);
                }
            }
            1 => {
                ui.strong("Освещение");
                ui.checkbox(&mut e.camera.occlusion, "Затенение");
                ui.label("Тень");
                for (v, k) in [
                    (Ground::Off, "Нет"),
                    (Ground::Ellipse, "Эллипс"),
                    (Ground::Projected, "Проекция"),
                ] {
                    ui.radio_value(&mut e.camera.ground, v, k);
                }
                ui.label("Яркость");
                ui.add(Slider::new(&mut self.exposure, 0.2..=2.));
            }
            2 => {
                ui.strong("Пропорции");
                ui.horizontal_wrapped(|ui| {
                    for (i, (name, _, _)) in RATIOS.iter().enumerate() {
                        ui.selectable_value(&mut self.aspect, i, *name);
                    }
                });
                if self.aspect == 5 {
                    ui.label("Высота в пикселях");
                    ui.add(DragValue::new(&mut self.height).range(128..=4096));
                }
                ui.checkbox(&mut self.thirds, "Правило третей");
                ui.checkbox(&mut self.safe, "Безопасная зона");
                ui.checkbox(&mut self.center, "Центр");
                if ui.button("Вписать").clicked() {
                    e.camera.fit();
                }
            }
            _ => {
                ui.strong("PNG");
                ui.label(if self.aspect == 5 {
                    "Ширина"
                } else {
                    "Длинная сторона"
                });
                ui.add(DragValue::new(&mut self.width).range(128..=4096));
                let [w, h] = self.output_size();
                ui.label(format!("{w} × {h}"));
                ui.add(TextEdit::singleline(&mut self.path).desired_width(150.));
                ui.small("Новый файл без направляющих");
                if ui
                    .add_enabled(!self.paused, Button::new("Записать PNG"))
                    .clicked()
                {
                    self.message = match self.write(e) {
                        Ok(()) => format!("Сохранено · {}", self.path),
                        Err(err) => err.to_string(),
                    };
                }
                ui.label(&self.message);
            }
        }
    }
    fn preview(&mut self, ui: &mut Ui, e: &mut Editor, size: Vec2) {
        let size = size.max(vec2(90., 120.));
        let (r, res) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 0., Color32::from_gray(49));
        let dims = self.dims(800);
        let stamp = (
            e.doc.revision,
            e.color_mode(),
            e.camera,
            dims,
            self.exposure,
            self.background,
            self.alpha,
            e.solo,
            e.doc.selected,
        );
        if (!self.paused || self.texture.is_none()) && self.stamp != Some(stamp) {
            self.texture = self.render(e, dims).ok().map(|img| {
                ui.ctx()
                    .load_texture("scene_png", img, TextureOptions::LINEAR)
            });
            self.stamp = Some(stamp);
        }
        let Some(tex) = &self.texture else {
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Нет видимых тел",
                FontId::proportional(14.),
                Color32::WHITE,
            );
            return;
        };
        let d = tex.size_vec2();
        let f = (r.width() / d.x).min(r.height() / d.y);
        let frame = Rect::from_center_size(r.center(), d * f);
        painter.image(
            tex.id(),
            frame,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
        if !self.paused {
            if res.dragged() {
                let delta = res.drag_delta();
                if ui.input(|s| s.modifiers.shift) {
                    let pan = Vec2::from(e.camera.pan) + delta / frame.width().min(frame.height());
                    e.camera.pan = pan.clamp(Vec2::splat(-256.), Vec2::splat(256.)).into()
                } else {
                    e.camera.rotate(delta.x, delta.y)
                }
                ui.ctx().request_repaint();
            }
            if let Some(q) = res.hover_pos() {
                let dy = ui.input(|s| s.smooth_scroll_delta.y);
                if dy != 0. {
                    e.camera.zoom_at(
                        (dy * 0.004).exp(),
                        ((q - frame.center()) / frame.width().min(frame.height())).into(),
                    );
                    ui.ctx().request_repaint();
                }
            }
        }
        let stroke = Stroke::new(1., Color32::from_rgba_unmultiplied(100, 145, 204, 190));
        if self.safe {
            painter.rect_stroke(
                frame.shrink(0.06 * frame.width().min(frame.height())),
                0.,
                stroke,
                StrokeKind::Inside,
            );
        }
        if self.thirds {
            for t in [1. / 3., 2. / 3.] {
                painter.line_segment(
                    [
                        frame.lerp_inside(vec2(0., t)),
                        frame.lerp_inside(vec2(1., t)),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        frame.lerp_inside(vec2(t, 0.)),
                        frame.lerp_inside(vec2(t, 1.)),
                    ],
                    stroke,
                );
            }
        }
        if self.center {
            for v in [vec2(12., 0.), vec2(0., 12.)] {
                painter.line_segment([frame.center() - v, frame.center() + v], stroke);
            }
        }
    }
    pub(super) fn show(&mut self, ctx: &Context, e: &mut Editor) {
        if !self.open {
            return;
        }
        if self.path.is_empty() {
            self.path = e.output_path("-view.png", "Кинетра-вид.png");
        }
        let mut open = true;
        let avail = ctx.screen_rect().size();
        Window::new("Кадр 3D · программный рендер")
            .open(&mut open)
            .default_size((avail * 0.82).min(vec2(1050., 680.)))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (i, name) in ["Стиль", "Свет", "Кадр", "Вывод"].iter().enumerate()
                    {
                        if ui.selectable_label(self.stage == i, *name).clicked() {
                            self.stage = i;
                            self.inspector = true;
                            self.focus = false;
                        }
                    }
                    ui.toggle_value(&mut self.focus, "Только кадр");
                    ui.toggle_value(&mut self.paused, "Пауза");
                    ui.menu_button("Панели", |ui| {
                        ui.checkbox(&mut self.browser, "Список видов");
                        ui.checkbox(&mut self.inspector, "Параметры");
                        ui.checkbox(&mut self.swap, "Поменять стороны");
                        ui.checkbox(&mut self.strip, "Лента кадров");
                    });
                });
                if self.strip && !self.focus {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Кадры");
                        for (n, c) in &e.doc.views.named {
                            if ui.selectable_label(e.camera == *c, n).clicked() {
                                e.camera = *c;
                                e.nav.spin = false;
                            }
                        }
                    });
                }
                let size = ui.available_size();
                let h = size.y.max(200.);
                let mut sides = [
                    self.browser && !self.focus && size.x > 640.,
                    self.inspector && !self.focus,
                ];
                if self.swap {
                    sides.reverse();
                }
                let w = (size.x - sides.iter().filter(|v| **v).count() as f32 * 188.).max(100.);
                ui.horizontal_top(|ui| {
                    for i in 0..3 {
                        if i == 1 {
                            self.preview(ui, e, vec2(w, h));
                        } else if sides[i / 2] {
                            ui.allocate_ui_with_layout(
                                vec2(180., h),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(180.);
                                    ScrollArea::vertical()
                                        .id_salt(("capture", i))
                                        .show(ui, |ui| self.panel(ui, e, (i == 0) != self.swap));
                                },
                            );
                        }
                    }
                });
            });
        self.open = open;
        if !self.open {
            self.texture = None;
            self.stamp = None;
        }
    }
    pub(super) fn toggle(&mut self) {
        self.open = !self.open
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_uses_frame_without_guides() {
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
        e.doc.parts.push(Rc::new(super::super::tests::part()));
        e.doc.selected = Some(0);
        let path = std::env::temp_dir().join(format!(
            "solidarcad-{}-{}.png",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut c = Capture {
            path: path.to_str().unwrap().into(),
            width: 320,
            alpha: true,
            ..Default::default()
        };
        c.write(&e).unwrap();
        assert!(c.write(&e).is_err());
        let img = image::open(&path).unwrap().to_rgba8();
        std::fs::remove_file(path).unwrap();
        assert_eq!(img.dimensions(), (320, 180));
        assert_eq!(img.get_pixel(0, 0)[3], 0);
        assert!(img.pixels().any(|v| v[3] == 255));
        c.aspect = 5;
        c.height = 640;
        assert_eq!(c.dims(320), [160, 320]);
    }
}
