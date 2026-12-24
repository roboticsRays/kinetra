//! Offline captures of the application's real egui paint lists. No native input,
//! system display settings or persistent project files are used by this test.
use super::*;
use eframe::egui::{ImageData, TextureId, epaint::Primitive};
use image::{Rgb, RgbImage};
use std::collections::HashMap;
use std::path::Path;
mod sizing;
mod themes;
mod contours;
mod modify;
mod movement;
mod axes;
mod plane_support;
mod project_geometry;
mod project_sketches;
mod assembly_drag;
mod dimension_formula;
mod team_guide;
mod parameter_guide;
mod assembly_guide;

#[derive(Default)]
struct Atlas(HashMap<TextureId, ([usize; 2], Vec<Color32>)>);
impl Atlas {
    fn apply(&mut self, out: &FullOutput) {
        for (id, delta) in &out.textures_delta.set {
            let [w, h] = delta.image.size();
            let pixels = match &delta.image {
                ImageData::Color(c) => c.pixels.clone(),
                ImageData::Font(f) => f.srgba_pixels(None).collect(),
            };
            if let Some([x, y]) = delta.pos {
                let ([width, _], target) = self.0.get_mut(id).unwrap();
                for j in 0..h {
                    let start = (y + j) * *width + x;
                    target[start..start + w].copy_from_slice(&pixels[j * w..(j + 1) * w]);
                }
            } else {
                self.0.insert(*id, ([w, h], pixels));
            }
        }
    }
    fn save(&self, ctx: &Context, out: FullOutput, [width, height]: [u32; 2], file: &Path) {
        let pp = out.pixels_per_point;
        let mut img = RgbImage::from_pixel(width, height, Rgb([245, 246, 247]));
        let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
        for clip in ctx.tessellate(out.shapes, pp) {
            let Primitive::Mesh(mesh) = clip.primitive else {
                continue;
            };
            let Some(([tw, th], pixels)) = self.0.get(&mesh.texture_id) else {
                panic!("missing atlas")
            };
            let region = clip.clip_rect.intersect(Rect::from_min_size(
                Pos2::ZERO,
                vec2(width as f32, height as f32) / pp,
            ));
            for tri in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize]);
                let u = b.pos - a.pos;
                let v = c.pos - a.pos;
                let det = cross(u, v);
                if det.abs() < 1e-8 {
                    continue;
                }
                let r = region.intersect(Rect::from_points(&[a.pos, b.pos, c.pos]));
                for y in
                    (r.top() * pp).floor() as u32..((r.bottom() * pp).ceil() as u32).min(height)
                {
                    for x in
                        (r.left() * pp).floor() as u32..((r.right() * pp).ceil() as u32).min(width)
                    {
                        let q = pos2((x as f32 + 0.5) / pp, (y as f32 + 0.5) / pp) - a.pos;
                        let s = cross(q, v) / det;
                        let t = cross(u, q) / det;
                        let l = 1. - s - t;
                        if s < 0. || t < 0. || l < 0. {
                            continue;
                        }
                        let uv = a.uv + (b.uv - a.uv) * s + (c.uv - a.uv) * t;
                        let tx = ((uv.x * *tw as f32) as usize).min(*tw - 1);
                        let ty = ((uv.y * *th as f32) as usize).min(*th - 1);
                        let tex = pixels[ty * tw + tx].to_array();
                        let mix = |i: usize| {
                            tex[i] as f32
                                * (a.color[i] as f32 * l
                                    + b.color[i] as f32 * s
                                    + c.color[i] as f32 * t)
                                / 255.
                        };
                        let pixel = img.get_pixel_mut(x, y);
                        let k = 1. - mix(3) / 255.;
                        for i in 0..3 {
                            pixel[i] = (mix(i) + k * pixel[i] as f32).round() as u8;
                        }
                    }
                }
            }
        }
        img.save(file).unwrap();
    }
}

use super::super::samples::setup;
#[path = "../../firmware/acceptance.rs"]
mod arduino;
const SCALES: [(u32, [u32; 2]); 3] = [(100, [1440, 900]), (150, [1440, 930]), (200, [1920, 1240])];

struct Workbench {
    capture: Option<Atlas>,
    ctx: Context,
    editor: Editor,
    pp: f32,
    screen: Rect,
    time: f64,
    index: usize,
}
impl Workbench {
    fn new(index: usize, pct: u32, size: [u32; 2]) -> Self {
        let ctx = Context::default();
        theme(&ctx);
        let pp = pct as f32 / 100.;
        Self {
            capture: None,
            ctx,
            editor: setup(index),
            pp,
            screen: Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32) / pp),
            time: 0.,
            index,
        }
    }
    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        let mut input = RawInput {
            screen_rect: Some(self.screen),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        self.time += 0.1;
        if let Some(Event::Key { modifiers, .. }) = input.events.first() {
            input.modifiers = *modifiers;
        }
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(self.pp);
        let out = self.ctx.run(input, |ctx| self.editor.workbench(ctx));
        if let Some(atlas) = &mut self.capture {
            atlas.apply(&out);
        }
        assert!((out.pixels_per_point - self.pp).abs() < 0.01);
        out
    }
    fn save_frame(&mut self, label: &str, pct: u32, size: [u32; 2]) {
        if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
            let out = self.frame(vec![]);
            std::fs::create_dir_all(&base).unwrap();
            self.capture.as_ref().unwrap().save(
                &self.ctx,
                out,
                size,
                &Path::new(&base).join(format!("{label}-{pct}.png")),
            );
        }
    }
    fn visible(&self, out: &FullOutput, needle: &str) -> Pos2 {
        let mut fallback = None;
        for s in out.shapes.iter().rev() {
            let Shape::Text(t) = &s.shape else { continue };
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            if !s
                .clip_rect
                .intersect(self.screen)
                .expand(1.)
                .contains_rect(rect)
            {
                continue;
            }
            if t.galley.text() == needle {
                return rect.center();
            }
            if t.galley.text().contains(needle) {
                fallback.get_or_insert(rect.center());
            }
        }
        fallback.unwrap_or_else(|| {
            for s in &out.shapes {
                if let Shape::Text(t) = &s.shape
                    && t.galley.text().contains(needle)
                {
                    eprintln!(
                        "{} {:?} clip {:?}",
                        t.galley.text(),
                        t.galley.rect.translate(t.pos.to_vec2()),
                        s.clip_rect
                    );
                }
            }
            panic!(
                "SK-{:02} at {}x, missing or clipped: {needle}",
                self.index, self.pp
            )
        })
    }
    fn click(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }]);
        }
        self.frame(vec![]);
    }
    fn key(&mut self, key: Key, ctrl: bool) {
        let modifiers = Modifiers {
            command: ctrl,
            ctrl,
            ..Default::default()
        };
        self.frame(
            [true, false]
                .into_iter()
                .map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                })
                .collect(),
        );
        self.frame(vec![]);
    }
    fn d(&self) -> &Draft {
        self.editor.draft.as_ref().unwrap()
    }
    fn a(&self) -> &Studio2 {
        self.d().studio.as_ref().unwrap()
    }
    fn b(&self) -> &Book {
        self.d().spec.book.as_ref().unwrap()
    }
    fn point(&self, x: f32, y: f32) -> Pos2 {
        self.a().canvas_origin + vec2(x, -y) * self.d().zoom
    }
    fn operate(&mut self, out: &FullOutput) {
        let tap = |w: &mut Self, s: &str| w.click(w.visible(out, s));
        match self.index {
            1 | 2 => {
                if self.index == 1 {
                    self.visible(out, "Прежний контур");
                    assert!(self.b().resolve(&self.a().scene.profiles).is_err());
                }
                let i = if self.index == 1 { 0 } else { 1 };
                tap(self, &format!("{:.3} мм²", self.a().scene.areas[i]));
                assert_eq!(self.b().selected(&self.a().scene), Some(i));
            }
            3 | 16 => {
                let before = self.editor.doc.parts[0].volume;
                let saved = self.editor.doc.sketches.len();
                assert_eq!(self.a().scene.profiles.len(), 1);
                assert!(!out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if matches!(t.galley.text(),"Выдавливание"|"Выдавить"|"Вырезать"|"Добавить"))));
                tap(self, "Завершить эскиз");
                assert!(self.editor.draft.is_none(), "{}", self.editor.message);
                assert_eq!(self.editor.doc.sketches.len(), saved + 1);
                assert!(self.editor.doc.sketches[saved].mount.is_some());
                assert_eq!(self.editor.doc.parts[0].volume, before);
                let cut = self.index == 3;
                let mut hit = |name: &str| {
                    let frame = self.frame(vec![]);
                    self.click(self.visible(&frame, name));
                };
                hit("Выдавливание");
                hit("Все");
                hit("Авто · Присоединить");
                if cut {
                    hit("Вырезать");
                    for _ in 0..2 {
                        let r = self
                            .ctx
                            .read_response(Id::new("pull_reverse"))
                            .unwrap()
                            .rect;
                        self.click(r.center());
                    }
                } else {
                    hit("Присоединить");
                }
                let frame = self.frame(vec![]);
                self.click(self.visible(&frame, "Применить"));
                let after = self.editor.doc.parts[0].volume;
                assert!(
                    if self.index == 3 {
                        after < before
                    } else {
                        after > before
                    },
                    "{}",
                    self.editor.message
                );
                self.key(Key::Z, true);
                assert_eq!(self.editor.doc.parts[0].volume, before);
                self.key(Key::Y, true);
                assert_eq!(self.editor.doc.parts[0].volume, after);
            }
            4 | 22 => {
                let count = self.a().scene.lines.len();
                assert_eq!(count, if self.index == 4 { 3 } else { 400 });
                self.key(Key::Z, true);
                assert!(self.a().scene.lines.is_empty());
                self.key(Key::Y, true);
                assert_eq!(self.a().scene.lines.len(), count);
            }
            5 => {
                self.visible(out, "Раньше");
                self.visible(out, "Позже");
                tap(self, "До обработок");
                assert!(
                    self.editor.project.stage_preview.is_some(),
                    "{}",
                    self.editor.message
                );
            }
            6 | 7 => {
                self.visible(out, "Комментарий");
                if self.index == 7 {
                    self.visible(out, "Цикл параметров");
                }
                tap(self, "Перестроить всё");
                let valid = self.index == 6;
                assert_eq!(self.editor.parameter_panel.is_none(), valid);
                let expected = if valid { 50000. } else { 25600. };
                assert!((self.editor.doc.parts[0].volume - expected).abs() < 1e-4);
            }
            8 | 9 => {
                let driven = self.index == 8;
                let id = self.a().scene.dimension_ids[0].clone();
                self.visible(out, "Ø30");
                tap(
                    self,
                    if driven {
                        "Сделать управляющим"
                    } else {
                        "Сделать справочным"
                    },
                );
                assert_eq!(
                    self.a().scene.dimension_roles.get(&id),
                    Some(&!driven),
                    "{}",
                    self.a().report
                );
            }
            10 => {
                assert!(self.a().scene.status.ends_with('0'));
                let show = self.a().show;
                tap(self, "Зависимости");
                assert_ne!(self.a().show, show);
            }
            11 => {
                self.visible(out, "Уже задано");
                assert!(self.a().feedback.duplicate);
                let auto = self.a().palette.auto;
                tap(self, "Применять при выборе");
                assert_ne!(self.a().palette.auto, auto);
            }
            12 | 14 => {
                let id = if self.index == 12 { "l1" } else { "l3" };
                self.click(self.point(5., if self.index == 12 { -12. } else { 12. }));
                assert_eq!(self.a().picks, [id]);
                if self.index == 12 {
                    let selected = self.frame(vec![]);
                    self.visible(&selected, "Тип линии");
                    self.visible(&selected, "l1 · Вспомогательная");
                }
            }
            13 => {
                let magnet = self.a().magnet;
                tap(self, "Привязки");
                assert_ne!(self.a().magnet, magnet);
            }
            15 => {
                assert_eq!(
                    self.a().scene.lines.iter().filter(|l| l.projected).count(),
                    4
                );
                tap(self, projection::LINK_LABEL);
                assert!(!self.a().associative);
                assert_eq!(self.b().links.len(), 4);
            }
            17 => {
                self.visible(out, "После применения");
                self.key(Key::Enter, false);
                assert_eq!(self.a().scene.lines.len(), 4, "{}", self.a().report);
            }
            18 => {
                tap(self, "Сверху");
                assert_eq!(self.a().forms.rotation, [0., std::f64::consts::FRAC_PI_2]);
            }
            19 => {
                self.visible(out, "Записать SVG / DXF");
                self.visible(out, "Выбранные области");
                tap(self, "cm");
                assert_eq!(self.a().exchange.units, 1);
            }
            20 => {
                self.visible(out, "Записать SVG / DXF");
                tap(self, "Проверить файл");
                assert!(
                    self.a().report.contains("80.0000 × 40.0000"),
                    "{}",
                    self.a().report
                );
                assert_eq!(self.a().scene.lines.len(), 1);
                let inspected = self.frame(vec![]);
                self.click(self.visible(&inspected, "Вставить"));
                assert_eq!(self.a().scene.lines.len(), 6);
                assert_eq!(self.a().report, "Добавлено");
                self.key(Key::Z, true);
                assert_eq!(self.a().scene.lines.len(), 1);
                assert!(self.a().report.is_empty(), "{}", self.a().report);
            }
            21 => {
                tap(self, "Вернуться");
                assert!(!self.editor.recovery.prompt);
                assert_eq!(self.a().xy.len(), 2);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn escape_closes_save_and_menu_before_discarding_unfinished_arc() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(21, pct, size);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let points = w.a().xy.clone();
        w.key(Key::Escape, false);
        assert!(!w.editor.recovery.prompt);
        assert_eq!(w.a().xy, points);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Файл"));
        let out = w.frame(vec![]);
        w.visible(&out, "Сохранить черновик");
        w.key(Key::Escape, false);
        assert_eq!(w.a().tool, "arc.three_point");
        assert_eq!(w.a().xy, points);
        w.key(Key::Escape, false);
        assert_eq!(w.a().tool, "@select");
        assert!(w.a().xy.is_empty());
    }
}

#[test]
fn file_feedback_tracks_the_current_path_and_settings() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(19, pct, size);
        let studio = w.editor.draft.as_mut().unwrap().studio.as_mut().unwrap();
        studio.filename = "one.svg".into();
        studio.report = "Записано".into();
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        assert_eq!(w.a().report, "Записано");
        w.click(w.visible(&out, "one.svg"));
        w.key(Key::A, true);
        w.frame(vec![Event::Paste("two.dxf".into())]);
        assert_eq!(w.a().filename, "two.dxf");
        assert!(w.a().report.is_empty());
        w.frame(vec![]);
        w.frame(vec![Event::Text("x".into())]);
        assert_eq!(w.a().filename, "two.dxfx");
        w.editor
            .draft
            .as_mut()
            .unwrap()
            .studio
            .as_mut()
            .unwrap()
            .report = "Файл существует".into();
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "cm"));
        assert_eq!(w.a().exchange.units, 1);
        assert!(w.a().report.is_empty());
    }
}

#[test]
fn preview_and_rebuild_agree_on_units_and_reference_renames() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(6, pct, size);
        w.editor.parameter_panel.as_mut().unwrap()[0].expression = "30 deg".into();
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        w.visible(&out, "вместо длины указан угол");
        // The same expression may also appear in a diagnostic or preview.
        // Hit the actual editor cell at each DPI, retaining real pointer input.
        let variable = w.editor.parameter_panel.as_ref().unwrap()[0].id;
        let cell = w.ctx
            .read_response(Id::new(("document_parameter", variable, "expression")))
            .expect("expression cell");
        assert!(w.screen.contains(cell.rect.center()));
        w.click(cell.rect.center());
        w.key(Key::A, true);
        w.frame(vec![Event::Paste("4 in".into())]);
        w.frame(vec![]);
        w.frame(vec![Event::Text(" ".into())]);
        assert_eq!(
            w.editor.parameter_panel.as_ref().unwrap()[0].expression,
            "4 in "
        );
        let rows = w.editor.parameter_panel.as_mut().unwrap();
        rows[0].name = "Width".into();
        rows[0].expression = "4 in".into();
        let out = w.frame(vec![]);
        w.visible(&out, "50.8000");
        w.click(w.visible(&out, "Перестроить всё"));
        assert!(w.editor.parameter_panel.is_none());
        assert!((w.editor.doc.parts[0].volume - 101.6 * 50.8 * 10.16).abs() < 1e-4);
    }
}

#[test]
fn adjacent_point_ids_are_legible_during_candidate_selection() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(14, pct, size);
        let mut d = sketch();
        for points in [[[-20., -10.], [20., -10.]], [[-20., -9.6], [-10., 9.]]] {
            add(
                &mut d,
                "line",
                json!({"points":points, "infer":false,"connect":false}),
            );
        }
        d.studio.as_mut().unwrap().begin_selection();
        w.editor.draft = Some(d);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        // Keep both starts inside the 9 pt hit radius even on a large display.
        let d = w.editor.draft.as_mut().unwrap();
        d.zoom = 6.;
        d.pan = Vec2::ZERO;
        w.frame(vec![]);
        let at = w.point(-20., -9.6);
        assert!(w.point(-20., -10.).distance(at) < 9.);
        w.click(at);
        assert_eq!(w.a().picks, ["l2.start"]);
        w.key(Key::Tab, false);
        let out = w.frame(vec![Event::PointerMoved(at)]);
        let label = |needle: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == needle && s.clip_rect.contains(at) => {
                        let r = t.galley.rect.translate(t.pos.to_vec2());
                        assert!(s.clip_rect.expand(1.).contains_rect(r));
                        Some(r.center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {needle} at {pct}% zoom {}", w.d().zoom))
        };
        let p = label("l1.start");
        let q = label("l2.start");
        assert!((p.y - q.y).abs() >= 12.);

        // A marquee selects both endpoints of each curve in entity order.
        // The two close labels then have a distant label between them.
        w.editor
            .draft
            .as_mut()
            .unwrap()
            .studio
            .as_mut()
            .unwrap()
            .picks = ["l1.start", "l1.end", "l2.start", "l2.end", "l1"]
            .map(String::from)
            .to_vec();
        let out = w.frame(vec![Event::PointerMoved(Pos2::ZERO)]);
        let mut labels = Vec::new();
        for shape in &out.shapes {
            if let Shape::Text(t) = &shape.shape
                && shape.clip_rect.contains(at)
                && w.a().picks.iter().any(|id| id == t.galley.text())
            {
                let area = t.galley.rect.translate(t.pos.to_vec2());
                if t.galley.text() == "l1" {
                    assert!((area.center().x - w.point(0., -10.).x).abs() < 24.);
                }
                assert!(labels.iter().all(|other| !area.intersects(*other)));
                assert!(out.shapes.iter().any(|s| matches!(&s.shape,
                    Shape::Rect(r) if r.rect.contains(area.center())
                        && r.fill == crate::appearance::Themed::colors(&w.ctx).panel.gamma_multiply(220. / 255.)
                )));
                labels.push(area);
            }
        }
        assert_eq!(labels.len(), 5);
    }
}

#[test]
fn parameter_feedback_expires_on_edit_and_ids_fit_at_canvas_edge() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(7, pct, size);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        w.operate(&out);
        assert!(w.editor.message.contains("Цикл"));
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "+ Параметр"));
        assert_eq!(w.editor.parameter_panel.as_ref().unwrap().len(), 3);
        assert!(w.editor.message.is_empty());

        let mut w = Workbench::new(14, pct, size);
        let mut d = sketch();
        add(
            &mut d,
            "line",
            json!({"points":[[0,0],[20,10]], "infer":false}),
        );
        let a = d.studio.as_mut().unwrap();
        a.begin_selection();
        a.ids = true;
        w.editor.draft = Some(d);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        let clip = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == "l1.end" => Some(s.clip_rect),
                _ => None,
            })
            .expect("endpoint label");
        let delta = clip.right_top() + vec2(-15., 12.) - w.point(20., 10.);
        w.editor.draft.as_mut().unwrap().pan += delta;
        let out = w.frame(vec![]);
        assert!(w.visible(&out, "l1.end").x < w.point(20., 10.).x);
    }
}

#[test]
fn fit_decodes_the_dimension_offset_from_a_displaced_circle() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(9, pct, size);
        let mut d = sketch();
        add(
            &mut d,
            "rectangle.two_point",
            json!({"p0":[-40,0],"p1":[0,20]}),
        );
        add(
            &mut d,
            "circle.center",
            json!({"center":[-20,10],"radius":6}),
        );
        add(
            &mut d,
            "dimension",
            json!({"entities":["c1"],"type":"diameter","value":12}),
        );
        add(
            &mut d,
            "dimension_tolerance",
            json!({"dimension":"d1","tolerance":{"plus":0.2,"minus":0.1}}),
        );
        add(
            &mut d,
            "dimension_text",
            json!({"dimension":"d1","at":[-52,38]}),
        );
        d.studio.as_mut().unwrap().begin_selection();
        w.editor.draft = Some(d);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.editor.draft.as_mut().unwrap().fit();
        let out = w.frame(vec![]);
        let center = w.visible(&out, "Ø12 +0,2 / −0,1 мм");
        assert!(
            center.distance(w.point(-52., 38.)) < 2.,
            "{pct}% {center:?}"
        );
    }
}

#[test]
fn fit_includes_remote_dimension_and_cancel_clears_failed_edit() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(9, pct, size);
        let mut d = sketch();
        add(
            &mut d,
            "parameters.add",
            json!({"name":"Bore","expression":"12 mm"}),
        );
        add(&mut d, "circle.center", json!({"center":[0,0],"radius":6}));
        add(
            &mut d,
            "dimension",
            json!({"entities":["c1"],"type":"diameter","value":"Bore","text_at":[42,34]}),
        );
        add(
            &mut d,
            "dimension_tolerance",
            json!({"dimension":"d1","tolerance":{"plus":0.2,"minus":0.1}}),
        );
        d.studio.as_mut().unwrap().begin_selection();
        w.editor.draft = Some(d);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.editor.draft.as_mut().unwrap().fit();
        let out = w.frame(vec![]);
        let text = "Ø12 +0,2 / −0,1 мм";
        let from = w.visible(&out, text);
        let to = w.point(-3., 12.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let count = w.b().ops.len();
        // A fast diagonal drag can cross the edge of the label in the
        // same native frame as the press. The canvas must not marquee.
        w.frame(vec![
            Event::PointerMoved(from),
            button(from, true),
            Event::PointerMoved(to),
        ]);
        w.frame(vec![Event::PointerMoved(to)]);
        w.frame(vec![button(to, false)]);
        let out = w.frame(vec![]);
        assert_eq!(w.b().ops.len(), count + 1, "first dimension drag at {pct}%");
        assert!(w.visible(&out, text).distance(to) < 3.);

        // A whole gesture, or just its motion and release, can fit in one frame.
        for (start, end, split) in [(to, from, false), (from, to, true)] {
            let count = w.b().ops.len();
            let mut events = vec![Event::PointerMoved(start), button(start, true)];
            if split {
                w.frame(std::mem::take(&mut events));
            }
            events.extend([Event::PointerMoved(end), button(end, false)]);
            w.frame(events);
            let out = w.frame(vec![]);
            assert_eq!(
                w.b().ops.len(),
                count + 1,
                "fast label at {pct}%, split={split}"
            );
            assert!(w.visible(&out, text).distance(end) < 3.);
        }

        let before = w.b().clone();
        w.editor
            .draft
            .as_mut()
            .unwrap()
            .studio
            .as_mut()
            .unwrap()
            .editing = Some(("d1".into(), "Bore / 0".into()));
        w.frame(vec![]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Перестроить"));
        assert!(!w.a().report.is_empty());
        assert!(w.a().editing.is_some());
        w.frame(vec![]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Bore / 0"));
        w.key(Key::A, true);
        w.frame(vec![Event::Text("1".into())]);
        w.frame(vec![]);
        w.frame(vec![Event::Text("2".into())]);
        assert_eq!(w.a().editing.as_ref().unwrap().1, "12");
        assert!(w.a().report.is_empty() && w.a().conflicts.is_empty());
        assert!(&before == w.b());
        w.key(Key::A, true);
        w.frame(vec![Event::Paste("Bore / 0".into())]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Перестроить"));
        assert!(!w.a().report.is_empty());
        w.frame(vec![]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Отмена"));
        assert!(w.a().editing.is_none());
        assert!(w.a().report.is_empty() && w.a().conflicts.is_empty());
        assert!(&before == w.b());
    }
}

#[test]
fn fast_endpoint_drag_is_one_edit_and_must_start_on_canvas() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(14, pct, size);
        let mut d = sketch();
        add(
            &mut d,
            "line",
            json!({"points":[[-20,-10],[20,-10]],"infer":false}),
        );
        d.studio.as_mut().unwrap().begin_selection();
        w.editor.draft = Some(d);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let from = w.point(-20., -10.);
        let to = w.point(-12., -3.);
        for (start, split) in [(pos2(14., from.y), false), (from, false), (from, true)] {
            let mut events = vec![Event::PointerMoved(start), button(start, true)];
            if split {
                w.frame(std::mem::take(&mut events));
            }
            events.extend([Event::PointerMoved(to), button(to, false)]);
            w.frame(events);
            w.frame(vec![]);
            if start == from {
                assert_eq!(w.b().ops.len(), 2, "endpoint at {pct}% split={split}");
                let p = w
                    .a()
                    .scene
                    .points
                    .iter()
                    .find(|p| p.0 == "l1.start")
                    .unwrap()
                    .1;
                assert!(dist(p, [-12., -3.]) < 0.01, "{p:?}");
                w.key(Key::Z, true);
            }
            assert_eq!(w.b().ops.len(), 1);
        }
    }
}

#[test]
fn coincident_icon_does_not_cover_the_point_id() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(10, pct, size);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let pos = w.point(0., 0.);
        let out = w.frame(vec![Event::PointerMoved(pos)]);
        let rect = |name| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == name && s.clip_rect.contains(pos) => {
                        Some(t.galley.rect.translate(t.pos.to_vec2()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {name}"))
        };
        assert!(!rect("origin").intersects(rect("●")));
    }
}

#[test]
fn search_and_advanced_form_submit_once_and_preserve_undo() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(13, pct, size);
        w.editor.draft = Some(super::super::samples::sketch());
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.key(Key::S, false);
        w.frame(vec![]);
        let pos = w.frame(vec![Event::Paste(
            r#"sketch.circle.center {"center":[20,2],"radius":5}"#.into(),
        )]);
        w.visible(&pos, "Применить (Enter)");
        w.key(Key::Enter, false);
        w.frame(vec![]);
        assert_eq!(w.b().ops.len(), 1, "{} {}", pct, w.a().report);
        assert!((w.a().scene.areas[0] - 25. * std::f64::consts::PI).abs() < 0.001);
        let out = w.frame(vec![]);
        let text = w.visible(&out, "center\":");
        w.click(text);
        w.key(Key::A, true);
        w.frame(vec![Event::Paste(
            r#"{"center":[-20,2],"radius":4}"#.into(),
        )]);
        w.frame(
            [true, false]
                .into_iter()
                .map(|pressed| Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed,
                    modifiers: Modifiers::SHIFT,
                    repeat: false,
                })
                .collect(),
        );
        assert!(w.a().raw.ends_with('\n'), "{}", w.a().raw);
        assert_eq!(w.b().ops.len(), 1);
        w.key(Key::Enter, false);
        w.frame(vec![]);
        assert_eq!(w.b().ops.len(), 2, "{} {}", pct, w.a().report);
        w.key(Key::Z, true);
        assert_eq!(w.b().ops.len(), 1);
        w.key(Key::S, false);
        w.frame(vec![]);
        w.frame(vec![Event::Text("Окружность".into())]);
        w.key(Key::Enter, false);
        assert_eq!(w.a().tool, "circle.center");
    }
}

fn empty_sketch_panel() -> Workbench {
    let mut w = Workbench::new(13, 100, [1440, 900]);
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    w.editor.doc = Document::default();
    w.editor.draft = Some(super::super::samples::sketch());
    w.editor
        .draft
        .as_mut()
        .unwrap()
        .studio
        .as_mut()
        .unwrap()
        .begin_selection();
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w
}

#[test]
fn sketch_ribbon_edit_and_use_a_pinned_command() {
    let mut w = empty_sketch_panel();
    let tap = |w: &mut Workbench, label: &str| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, label));
    };
    tap(&mut w, "СОЗДАНИЕ");
    w.save_frame("toolbar-menu", 100, [1440, 900]);
    let out = w.frame(vec![]);
    w.visible(&out, "Размер эскиза");
    w.key(Key::Escape, false);
    tap(&mut w, "Настроить панель");
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Отрезок");
    tap(&mut w, "Отрезок от середины");
    let out = w.frame(vec![]);
    let midpoint = w.visible(&out, "Отрезок от середины");
    let rank = w.visible(&out, "4");
    assert!(
        (rank.y - midpoint.y).abs() < 3.,
        "rank {rank:?}, tool {midpoint:?}"
    );
    w.click(rank + vec2(31., 0.));
    let out = w.frame(vec![]);
    assert!((w.visible(&out, "3").y - midpoint.y).abs() < 3.);
    w.save_frame("toolbar-edit", 100, [1440, 900]);
    tap(&mut w, "Применить");
    assert!(!w.editor.sk_ui.popup());
    let out = w.frame(vec![]);
    let group = w.visible(&out, "СОЗДАНИЕ");
    w.click(group + vec2(31., -33.));
    assert_eq!(w.a().tool, "line.midpoint");
    tap(&mut w, "Настроить панель");
    w.frame(vec![]);
    tap(&mut w, "По умолчанию");
    tap(&mut w, "Отмена");
    w.key(Key::Escape, false);
    w.click(group + vec2(31., -33.));
    assert_eq!(w.a().tool, "line.midpoint");
    assert!(w.b().ops.is_empty());
}

#[test]
fn sketch_ribbon_line_buttons_edit_future_and_selected_in_one_undo() {
    let mut w = empty_sketch_panel();
    let style = |w: &mut Workbench, i: usize| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "∞") - vec2((3 - i) as f32 * 34., 0.));
        assert_eq!(w.a().line_style().0, Some(i), "{}", w.a().report);
    };
    style(&mut w, 2);
    w.key(Key::L, false);
    w.click(w.point(-23., -10.));
    w.click(w.point(22., 14.));
    assert!(w.a().scene.lines[0].axis, "{}", w.a().report);
    w.key(Key::Escape, false);
    let id = w.a().scene.lines[0].id.clone();
    w.editor
        .draft
        .as_mut()
        .unwrap()
        .studio
        .as_mut()
        .unwrap()
        .picks = vec![id];
    style(&mut w, 3);
    assert!(w.a().scene.lines[0].infinite && !w.a().scene.lines[0].axis);
    style(&mut w, 1);
    assert!(w.a().scene.lines[0].guide && !w.a().scene.lines[0].infinite);
    w.save_frame("toolbar-guide", 100, [1440, 900]);
    style(&mut w, 0);
    assert!(!w.a().scene.lines[0].guide);
    assert_eq!(w.a().palette.style, 2);
    w.b().validate().unwrap();
    w.key(Key::Z, true);
    assert!(w.a().scene.lines[0].guide);
    w.key(Key::Z, true);
    assert!(w.a().scene.lines[0].infinite);
    w.key(Key::Y, true);
    assert!(!w.a().scene.lines[0].infinite && w.a().scene.lines[0].guide);
}

#[test]
fn sketch_ribbon_midpoint_and_mixed_curve_selection() {
    let mut b = Book::default();
    let mut a = Studio2::new(Tool::Poly);
    a.choose("line.midpoint");
    a.set_line_style(&mut b, 2);
    a.point(&mut b, [12., 10.]);
    a.point(&mut b, [23., 20.]);
    assert!(a.scene.lines[0].axis, "{}", a.report);
    a.choose("circle.center");
    a.set_line_style(&mut b, 1);
    a.point(&mut b, [52., 0.]);
    a.point(&mut b, [63., 0.]);
    assert!(a.scene.lines[1].guide, "{}", a.report);
    a.begin_selection();
    a.picks = a.scene.lines.iter().map(|l| l.id.clone()).collect();
    assert_eq!(a.line_style(), (None, false));
    a.set_line_style(&mut b, 0);
    assert!(a.scene.lines.iter().all(|l| !l.guide && !l.axis));
    assert_eq!(a.picks.len(), 2);
    b.validate().unwrap();
}

#[test]
fn sketch_ribbon_construction_dashes_continue_across_short_segments() {
    let ctx = Context::default();
    let pts: Vec<_> = (0..=33).map(|i| pos2(i as f32, 10.)).collect();
    let out = ctx.run(RawInput::default(), |ctx| {
        display::auxiliary(&ctx.debug_painter(), &pts, false, false, Color32::BLUE);
    });
    let ink: f32 = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::LineSegment { points, .. } => Some(points[0].distance(points[1])),
            _ => None,
        })
        .sum();
    assert_eq!(ink, 21.);
}

#[test]
fn x_toggles_future_and_selected_geometry_without_stealing_dimension_text() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(13, pct, size);
        w.editor.draft = Some(super::super::samples::sketch());
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.key(Key::L, false);
        w.key(Key::X, false);
        assert!(w.a().guide);
        assert_eq!(w.a().palette.style, 1);
        assert!(w.b().ops.is_empty());
        w.click(w.point(0., 0.));
        w.frame(vec![Event::Text("x".into())]);
        assert_eq!(w.a().dims[0], "x");
        w.key(Key::Backspace, false);
        w.frame(vec![Event::Text("25".into())]);
        w.key(Key::Tab, false);
        w.frame(vec![Event::Text("30".into())]);
        w.key(Key::Enter, false);
        assert!(w.a().scene.lines[0].guide);
        w.key(Key::Escape, false);
        w.key(Key::X, false);
        assert!(!w.a().guide);
        let id = w.a().scene.lines[0].id.clone();
        w.editor
            .draft
            .as_mut()
            .unwrap()
            .studio
            .as_mut()
            .unwrap()
            .picks = vec!["origin".into(), id];
        w.key(Key::X, false);
        assert!(!w.a().scene.lines[0].guide, "{}", w.a().report);
        assert_eq!(w.b().ops.last().unwrap().0, "construction");
        w.key(Key::Z, true);
        assert!(w.a().scene.lines[0].guide);
        w.key(Key::Y, true);
        assert!(!w.a().scene.lines[0].guide);
    }
}

#[test]
fn rejected_search_keeps_focus_and_leaves_the_sketch_intact() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(13, pct, size);
        w.editor.draft = Some(super::super::samples::sketch());
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.key(Key::S, false);
        w.frame(vec![]);
        for query in [
            "solid.box {}",
            r#"sketch.insert_svg {"path":"no-file.svg"}"#,
            r#"point {"point":[1,2]} {}"#,
            r#"point {"point":"#,
        ] {
            w.key(Key::A, true);
            w.frame(vec![Event::Paste(query.into())]);
            w.key(Key::Enter, false);
            let out = w.frame(vec![]);
            w.visible(&out, "Укажите одну команду");
            assert!(w.b().ops.is_empty());
        }
        w.key(Key::A, true);
        w.frame(vec![Event::Paste(r#"point {"point":[1,2]}"#.into())]);
        w.key(Key::Enter, false);
        w.frame(vec![]);
        assert_eq!(w.b().ops.len(), 1);
    }
}

#[test]
fn line_continuation_does_not_cover_dimensions_or_snap_hint() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(13, pct, size);
        w.editor.draft = Some(super::super::samples::sketch());
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.key(Key::L, false);
        let origin = w.point(0., 0.);
        w.click(origin);
        w.frame(vec![Event::Text("25".into())]);
        w.key(Key::Tab, false);
        w.frame(vec![Event::Text("30".into())]);
        // A click continues a line chain with the typed dimensions. Enter now
        // completes the whole command and dismisses its settings.
        w.click(w.point(12., -18.));
        assert!(w.a().continuation, "{pct}% {}", w.a().report);
        w.frame(vec![]);
        let out = w.frame(vec![Event::PointerMoved(origin)]);
        let labels = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) if s.clip_rect.contains(origin) => {
                    Some((t.galley.text(), t.galley.rect.translate(t.pos.to_vec2())))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let live = labels
            .iter()
            .find(|(t, _)| t.contains("мм  ") && t.ends_with('°'))
            .unwrap_or_else(|| panic!("{pct}% {labels:?}"));
        for expected in ["25 мм", "30°", "Начало координат ·", "origin"] {
            let (text, area) = labels
                .iter()
                .find(|(t, _)| t.starts_with(expected))
                .unwrap_or_else(|| panic!("{pct}% missing {expected} in {labels:?}"));
            assert!(
                !live.1.intersects(*area),
                "{pct}% {live:?} overlaps {text} {area:?}"
            );
        }
    }
}

#[test]
fn live_length_and_angle_fit_near_the_top_right_corner() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(13, pct, size);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        let clip = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().contains("Отрезок   /") => {
                    Some(s.clip_rect)
                }
                _ => None,
            })
            .unwrap();
        w.click(w.point(0., 24.));
        let out = w.frame(vec![Event::PointerMoved(
            clip.right_top() + vec2(-11., 11.),
        )]);
        let r = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t)
                    if t.galley.text().contains("мм  ") && t.galley.text().ends_with('°') =>
                {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .expect("live angle");
        assert!(clip.contains_rect(r), "{pct}% {r:?} outside {clip:?}");
    }
}

#[test]
fn live_boxes_accept_keys_tab_backtab_undo_and_replay() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(13, pct, size);
        w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
        w.editor.draft = Some(super::super::samples::sketch());
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.key(Key::R, false);
        w.click(w.point(0., 0.));
        let out = w.frame(vec![Event::PointerMoved(w.point(-23., 15.))]);
        w.visible(&out, "Ширина");
        w.visible(&out, "Высота");
        w.frame(vec![Event::Text("30,5".into())]);
        w.key(Key::Tab, false);
        w.frame(vec![Event::Text("17".into())]);
        assert_eq!(
            w.a().dims,
            ["30,5", "17", ""],
            "{pct}% {:?}",
            w.ctx.memory(|m| m.focused())
        );
        w.frame(vec![Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            modifiers: Modifiers::SHIFT,
            repeat: false,
        }]);
        w.frame(vec![]);
        let out = w.frame(vec![Event::Text("40".into())]);
        assert_eq!(w.a().dims, ["40", "17", ""]);
        assert!(!out.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t) if t.galley.text().contains("мм  ") && t.galley.text().ends_with('°'))));
        w.save_frame("typing", pct, size);
        w.key(Key::Enter, false);
        assert_eq!(
            w.b().ops.len(),
            1,
            "{pct}% {} {}",
            w.a().report,
            w.a().entry.error
        );
        assert_eq!(w.a().scene.dimension_roles.len(), 2);
        assert!((w.a().scene.areas[0] - 680.).abs() < 1e-5);
        w.save_frame("solved", pct, size);
        assert!(
            w.a()
                .scene
                .points
                .iter()
                .any(|p| dist(p.1, [-40., 17.]) < 1e-5)
        );
        w.key(Key::Z, true);
        assert!(w.a().scene.lines.is_empty());
        w.key(Key::Y, true);
        assert_eq!(w.a().scene.dimension_roles.len(), 2);
        let reopened: Book = serde_json::from_slice(&serde_json::to_vec(w.b()).unwrap()).unwrap();
        let solid = reopened.extrude("XY", 0., 3.).unwrap();
        assert!((solid.1 - 2040.).abs() < 1e-5);
        w.key(Key::C, false);
        w.click(w.point(16., 30.));
        w.frame(vec![Event::Text("0".into())]);
        w.key(Key::Enter, false);
        assert_eq!(w.b().ops.len(), 1);
        assert_eq!(w.a().xy.len(), 1);
        w.save_frame("invalid", pct, size);
        w.key(Key::Backspace, false);
        w.frame(vec![Event::Text("12".into())]);
        w.key(Key::Enter, false);
        assert_eq!(w.b().ops.len(), 2, "{}", w.a().report);
        assert_eq!(w.a().scene.dimension_roles.len(), 3);
    }
}

#[test]
fn typed_length_follows_cursor_without_dimensioning_the_next_segment() {
    let mut w = Workbench::new(13, 100, [1360, 820]);
    w.editor.draft = Some(super::super::samples::sketch());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w.key(Key::L, false);
    w.editor
        .draft
        .as_mut()
        .unwrap()
        .studio
        .as_mut()
        .unwrap()
        .chain = true;
    w.click(w.point(0., 0.));
    w.frame(vec![Event::Text("25".into())]);
    w.click(w.point(48., 36.));
    assert_eq!(w.a().scene.dimension_roles.len(), 1, "{}", w.a().report);
    assert!(dist(w.a().xy[0], [20., 15.]) < 1e-4);
    assert!(w.a().dims.iter().all(|v| v.is_empty()));
    w.click(w.point(24., 35.));
    assert_eq!(w.a().scene.dimension_roles.len(), 1);
    w.key(Key::Escape, false);
    assert!(w.a().xy.is_empty());
}

#[test]
fn tangent_references_then_type_radius() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(13, pct, size);
        w.editor.draft = Some(super::super::samples::sketch());
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.key(Key::R, false);
        w.click(w.point(-30., -20.));
        w.click(w.point(30., 20.));
        assert_eq!(w.a().scene.lines.len(), 4, "{}", w.a().report);
        w.editor
            .draft
            .as_mut()
            .unwrap()
            .studio
            .as_mut()
            .unwrap()
            .choose("circle.two_tangent");
        w.frame(vec![]);
        w.click(w.point(-30., 5.));
        w.click(w.point(10., -20.));
        assert_eq!(w.a().picks.len(), 2, "{}", w.a().report);
        w.frame(vec![Event::PointerMoved(w.point(-20., -10.))]);
        w.frame(vec![Event::Text("8".into())]);
        w.key(Key::Enter, false);
        assert_eq!(
            w.a().scene.dimension_roles.len(),
            1,
            "{} / {}",
            w.a().report,
            w.a().entry.error
        );
        assert!(
            w.a()
                .scene
                .points
                .iter()
                .any(|p| dist(p.1, [-22., -12.]) < 1e-4)
        );
        assert_eq!(
            w.a()
                .scene
                .rules
                .iter()
                .filter(|r| r.1 == "Tangent")
                .count(),
            2
        );
    }
}
#[test]
fn sketch_face_single_click_and_mounted_background() -> Result<()> {
    let size = [1440, 900];
    let mut w = Workbench::new(3, 100, size);
    w.capture = Some(Atlas::default());
    w.editor.draft = None;
    let mut block = w.editor.doc.parts[0].spec.clone();
    let mut pose = assembly::Pose::default();
    pose.rotate([0., 1., 0.], 0.32, [0.; 3]);
    pose.rotate([0., 0., 1.], 0.42, [0.; 3]);
    pose.t = [8., 7., 3.];
    block.component.pose = pose;
    let mut boss = Profile {
        model_id: 2,
        tool: Tool::Circle,
        points: vec![[32., 4.], [39., 4.]],
        depth: 16.,
        ..Default::default()
    };
    boss.component.pose = pose;
    let mut hidden = boss.clone();
    hidden.model_id = 3;
    hidden.points = vec![[30., -12.], [34., -12.]];
    let mut doc = w.editor.doc.clone();
    doc.parts = vec![
        Rc::new(block.make()?),
        Rc::new(boss.make()?),
        Rc::new(hidden.make()?),
    ];
    doc.hidden = vec![2];
    doc.selected = Some(1);
    w.editor.change(doc);
    assert_eq!(w.editor.doc.parts.len(), 3, "{}", w.editor.message);
    w.editor.camera.zoom = 1.27;
    w.editor.camera.pan = [0.012, -0.02];
    let camera = w.editor.camera;
    w.frame(vec![]);
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "СОЗДАНИЕ"));
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Создать эскиз"));
    assert!(w.editor.picking_plane);
    assert_eq!(w.editor.camera, camera);
    let r = w.editor.nav.scene_frame.unwrap().0;
    let origin = pose.point([0., 0., 10.]);
    let [x, y, _] = w
        .editor
        .scene_projection(r)
        .unwrap()
        .point(origin.map(|v| v as f32));
    let at = r.min + vec2(x, y);
    w.frame(vec![Event::PointerMoved(at)]);
    w.save_frame("face-picker", 100, size);
    assert_eq!(w.editor.doc.selected, Some(1));
    w.click(at);
    assert!(!w.editor.picking_plane);
    assert_eq!(w.d().index, Some(0));
    assert!(w.d().on_face.is_some());
    assert!(w.a().scene.lines.is_empty());
    let frame = w.d().world_frame(&w.editor.doc);
    for (a, b) in frame[3].into_iter().zip(origin) {
        assert!((a - b).abs() < 1e-6);
    }
    let verify = |w: &Workbench| {
        let b = w.d().backdrop.as_ref().unwrap();
        let ([width, height], pixels) = &w.capture.as_ref().unwrap().0[&b.image.id()];
        let covered = |x, y| {
            let pt = w
                .d()
                .screen(pos2(*width as f32 * 0.5, *height as f32 * 0.5), [x, y]);
            pixels[pt.x as usize + pt.y as usize * width].a() != 0
        };
        assert!(covered(-19., 19.) && covered(19., -19.));
        assert!(covered(32., 4.), "visible neighbour");
        assert!(!covered(30., -12.), "hidden neighbour");
        assert!(!covered(23., 0.), "gap between bodies");
    };
    verify(&w);
    w.save_frame("face-background", 100, size);
    let d = w.editor.draft.as_mut().unwrap();
    d.zoom *= 0.7;
    d.pan += vec2(16., 21.);
    add(d, "circle.center", json!({"center":[-6,5],"radius":8}));
    w.frame(vec![]);
    verify(&w);
    w.save_frame("face-sketch", 100, size);
    w.editor.finish_sketch();
    assert!(w.editor.draft.is_none(), "{}", w.editor.message);
    assert_eq!(w.editor.doc.sketches.len(), 1, "{}", w.editor.message);
    let k = 0;
    assert_eq!(w.editor.doc.sketches[k].mount, Some(frame));
    w.editor.edit_saved_sketch(k);
    w.frame(vec![]);
    assert_eq!(w.d().world_frame(&w.editor.doc), frame);
    assert!(w.d().backdrop.is_some());
    Ok(())
}

#[test]
fn sketch_face_all_six_sides_of_a_block() {
    for axis in 0..3 {
        for sign in [-1., 1.] {
            let mut w = Workbench::new(3, 100, [1100, 750]);
            w.editor.draft = None;
            let mut direction = [0.; 3];
            direction[axis] = sign;
            w.editor.camera.look(direction);
            w.editor.choose_plane();
            w.frame(vec![]);
            let r = w.editor.nav.scene_frame.unwrap().0;
            w.click(r.center());
            let face = w.d().on_face.as_ref().expect("expected the frontmost face");
            let [_, _, normal, origin] = face.support.frame;
            assert!((normal[axis] - f64::from(sign)).abs() < 1e-6);
            let coordinate = if axis == 2 {
                5. + 5. * f64::from(sign)
            } else {
                20. * f64::from(sign)
            };
            assert!((origin[axis] - coordinate).abs() < 1e-6);
            assert!(w.d().backdrop.is_some());
        }
    }
}

#[test]
fn sketch_face_rejects_cylinder_wall_and_keeps_origin_planes() -> Result<()> {
    let mut w = Workbench::new(3, 150, [1800, 1200]);
    w.editor.draft = None;
    let cylinder = Profile {
        tool: Tool::Circle,
        points: vec![[0., 0.], [15., 0.]],
        depth: 40.,
        ..Default::default()
    };
    w.editor.doc.parts = vec![Rc::new(cylinder.make()?)];
    w.editor.camera.look([0., -1., 0.]);
    w.editor.choose_plane();
    w.frame(vec![]);
    let r = w.editor.nav.scene_frame.unwrap().0;
    w.click(r.center());
    assert!(w.editor.draft.is_none() && w.editor.picking_plane);
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "YZ  Справа"));
    assert_eq!(w.d().spec.plane, 2);
    assert!(w.d().on_face.is_none() && w.d().backdrop.is_some());
    Ok(())
}

#[test]
fn create_on_planes_pick_region_in_view_and_reopen_operation() {
    for (pct, size) in SCALES {
        for plane in 0..3 {
            let mut w = Workbench::new(3, pct, size);
            w.editor.draft = None;
            w.editor.doc = Document::default();
            let hit = |w: &mut Workbench, label: &str| {
                w.frame(vec![]);
                let out = w.frame(vec![]);
                w.click(w.visible(&out, label));
            };
            hit(&mut w, "Создать эскиз");
            let out = w.frame(vec![]);
            let pos = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.pos.y > 190. && t.galley.text() == PLANES[plane] => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .expect("Плоскость в 3D");
            w.click(pos);
            assert_eq!(w.d().spec.plane, plane);
            hit(&mut w, "СОЗДАНИЕ");
            hit(&mut w, "Прямоугольник");
            hit(&mut w, "По двум точкам");
            w.click(w.point(-12., -8.));
            w.frame(vec![Event::PointerMoved(w.point(10., 6.))]);
            w.frame(vec![
                Event::Text("24".into()),
                Event::Key {
                    key: Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
                Event::Text("16".into()),
                Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
            ]);
            assert_eq!(w.a().scene.dimension_roles.len(), 2, "{}", w.a().report);
            assert!((w.a().scene.areas[0] - 384.).abs() < 1e-5);
            hit(&mut w, "Завершить эскиз");
            assert!(w.editor.draft.is_none(), "{}", w.editor.message);
            assert!(w.editor.doc.parts.is_empty());
            hit(&mut w, "Выдавливание");
            let out = w.frame(vec![]);
            let center = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == "Выберите замкнутые области" => {
                        Some(s.clip_rect.center())
                    }
                    _ => None,
                })
                .expect("Выбор области");
            w.click(center);
            hit(&mut w, "Применить");
            assert_eq!(
                w.editor.doc.parts.len(),
                1,
                "{} / {pct}% · {}",
                PLANES[plane],
                w.editor.message
            );
            assert_eq!(w.editor.doc.parts[0].spec.plane, plane);
            hit(&mut w, "Выдавливание 1");
            assert!(w.editor.pull.is_some());
            w.key(Key::Escape, false);
            assert!(w.editor.pull.is_none());
            assert_eq!(w.editor.doc.parts.len(), 1);
        }
    }
}

#[test]
fn audit_dpi_controls() {
    let mut failed = Vec::new();
    for (pct, size) in SCALES {
        for index in 1..=22 {
            if std::panic::catch_unwind(|| {
                let mut w = Workbench::new(index, pct, size);
                for _ in 0..3 {
                    w.frame(vec![]);
                }
                let out = w.frame(vec![]);
                w.operate(&out);
            })
            .is_err()
            {
                failed.push((index, pct));
            }
        }
    }
    assert!(failed.is_empty(), "Failed SK and scale: {failed:?}");
}

#[test]
#[ignore = "Visual inspection of 66 full workbench frames"]
fn audit_dpi_frames() {
    let base =
        std::env::var_os("SKETCH_QA_DIR").expect("Set SKETCH_QA_DIR to a fresh output directory");
    let base = Path::new(&base);
    std::fs::create_dir_all(base).unwrap();
    for (pct, size) in SCALES {
        for index in 1..=22 {
            let mut w = Workbench::new(index, pct, size);
            if index == 20 {
                // Use the fixture basename on the sheet, keeping local paths private.
                w.editor
                    .draft
                    .as_mut()
                    .unwrap()
                    .studio
                    .as_mut()
                    .unwrap()
                    .filename = "ezdxf-r2010-plate.dxf".into();
            }
            let mut atlas = Atlas::default();
            for frame in 0..4 {
                let out = w.frame(vec![]);
                atlas.apply(&out);
                if frame == 3 {
                    let path = base.join(format!("sk-{index:02}-{pct}.png"));
                    println!("{}", path.display());
                    atlas.save(&w.ctx, out, size, &path);
                }
            }
        }
    }
}

#[test]
fn extrusion_grip_updates_body_and_undo() {
    for (pct, size, plane) in [
        (100, [1680, 1000], 0),
        (150, [1440, 930], 1),
        (200, [1920, 1240], 2),
    ] {
        let mut w = Workbench::new(3, pct, size);
        w.capture = Some(Atlas::default());
        w.editor.cylinder_example(plane);
        for _ in 0..4 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        w.visible(&out, "Расстояние");
        w.visible(&out, "Применить");
        w.save_frame("extrude", pct, size);
        if plane == 0
            && let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE")
        {
            let apply = w.visible(&out, "Применить");
            w.click(apply);
            let path = Path::new(&base).join("cylinder.sldrcad");
            std::fs::write(&path, w.editor.doc.bytes().unwrap()).unwrap();
            w.frame(vec![]);
            w.save_frame("cylinder", pct, size);
            w.editor.open_extrusion(path.to_str().unwrap());
            for _ in 0..3 {
                w.frame(vec![]);
            }
            w.save_frame("edit", pct, size);
            w.editor.cylinder_example(plane);
            for _ in 0..3 {
                w.frame(vec![]);
            }
        }
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let pt = w.editor.pull.as_ref().unwrap().handle_positions[0].unwrap();
        let [x, y, _] = w.editor.camera.project_axes()[[2, 1, 0][plane]];
        let dir = vec2(x, y).normalized() * if plane == 1 { -1. } else { 1. };
        let end = pt - dir * 38.;
        let cam = w.editor.camera;
        w.frame(vec![Event::PointerMoved(pt)]);
        w.frame(vec![button(pt, true)]);
        for n in 1..=4 {
            w.frame(vec![Event::PointerMoved(pt.lerp(end, n as f32 / 4.))]);
        }
        w.frame(vec![button(end, false)]);
        assert_eq!(cam, w.editor.camera);
        w.frame(vec![]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Применить"));
        assert!(w.editor.pull.is_none());
        let d = w.editor.doc.parts[0].spec.depth;
        assert!(
            d > 0. && d < 79.,
            "Arrow did not change extrusion depth at {pct}%: {d}"
        );
        assert!(
            (w.editor.doc.parts[0].volume / (2500. * std::f64::consts::PI * d) - 1.).abs() < 1e-6
        );
        w.save_frame("model", pct, size);
        w.editor.travel(false);
        assert!(w.editor.doc.parts.is_empty());
    }
}

mod operations_bench;
mod gpu_bench;

#[test]
fn automatic_extrusion_crosses_sketch_without_releasing_arrow() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(3, 100, size);
    w.capture = Some(Atlas::default());
    let tap = |w: &mut Workbench, label: &str| {
        w.frame(vec![]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, label));
    };
    tap(&mut w, "Завершить эскиз");
    let volume = w.editor.doc.parts[0].volume;
    let camera = w.editor.camera;
    if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(
            Path::new(&base).join("pull-start.sldrcad"),
            w.editor.doc.bytes()?,
        )?;
    }
    tap(&mut w, "Выдавливание");
    tap(&mut w, "Все");
    let out = w.frame(vec![]);
    w.visible(&out, "Авто · Присоединить");
    w.save_frame("65-pull-join", 100, size);
    let at = w.editor.pull.as_ref().unwrap().handle_positions[0].unwrap();
    let [x, y, _] = camera.project_axes()[2];
    let across = at - vec2(x, y).normalized() * 230.;
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    w.frame(vec![Event::PointerMoved(at)]);
    w.frame(vec![button(at, true)]);
    for (end, label) in [
        (across, "Авто · Вырезать"),
        (at, "Авто · Присоединить"),
        (across, "Авто · Вырезать"),
    ] {
        w.frame(vec![Event::PointerMoved(end)]);
        w.frame(vec![]);
        let out = w.frame(vec![]);
        w.visible(&out, label);
        w.visible(&out, "В одну сторону");
        let pull = w.editor.pull.as_ref().unwrap();
        assert!(pull.dragging());
        assert!(pull.handle_positions[0].unwrap().distance(end) < 2.);
        assert_eq!(w.editor.doc.parts[0].volume, volume);
    }
    w.frame(vec![button(across, false)]);
    w.frame(vec![]);
    w.save_frame("66-pull-cut", 100, size);
    assert_eq!(w.editor.camera, camera);
    tap(&mut w, "Применить");
    let cut = &w.editor.doc.parts[0];
    assert!(cut.volume < volume && cut.spec.features.last().unwrap().cut);
    assert_eq!(w.editor.doc.parts.len(), 1);
    let bytes = w.editor.doc.bytes()?;
    if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&base).join("pull-cut.sldrcad"), &bytes)?;
    }
    w.editor.travel(false);
    assert_eq!(w.editor.doc.parts[0].volume, volume);
    w.editor.travel(true);
    assert_eq!(w.editor.doc.bytes()?, bytes);
    Ok(())
}

#[test]
fn automatic_extrusion_offset_and_explicit_component() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(3, 100, size);
    w.capture = Some(Atlas::default());
    w.editor.draft = None;
    w.editor.open_extrusion(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/plate-pull.sldrcad"
    ));
    let tap = |w: &mut Workbench, label: &str| {
        w.frame(vec![]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, label));
    };
    tap(&mut w, "Все");
    tap(&mut w, "Авто · Присоединить");
    tap(&mut w, "Новый компонент");
    let reverse = w.ctx.read_response(Id::new("pull_reverse")).unwrap().rect;
    w.click(reverse.center());
    let out = w.frame(vec![]);
    w.visible(&out, "Новый компонент");
    w.visible(&out, "Имя");
    w.click(reverse.center());
    tap(&mut w, "Новый компонент");
    tap(&mut w, "Автоматически");
    tap(&mut w, "Плоскость эскиза");
    tap(&mut w, "Смещение");
    let out = w.frame(vec![]);
    let zero = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "0,00" => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).center())
            }
            _ => None,
        })
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("Смещение");
    w.click(zero);
    w.key(Key::A, true);
    w.frame(vec![Event::Text("6".into())]);
    w.key(Key::Enter, false);
    let out = w.frame(vec![]);
    w.visible(&out, "Авто · Новое тело");
    w.save_frame("67-pull-body", 100, size);
    tap(&mut w, "Применить");
    assert_eq!(w.editor.doc.parts.len(), 2);
    let part = &w.editor.doc.parts[1];
    assert!(part.spec.component.group.is_empty());
    assert!((part.body()?.bounds()?.0[2] - 16.).abs() < 1e-6);
    Ok(())
}

#[test]
fn extrusion_panel_directions_and_preview() {
    let mut w = Workbench::new(3, 100, [1680, 1100]);
    w.editor.cylinder_example(0);
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let tap = |w: &mut Workbench, text: &str| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, text));
    };
    let handles = |w: &Workbench| w.editor.pull.as_ref().unwrap().handle_positions;
    tap(&mut w, "Предпросмотр");
    assert_eq!(handles(&w), [None, None]);
    tap(&mut w, "Предпросмотр");
    assert!(handles(&w)[0].is_some());
    tap(&mut w, "В одну сторону");
    tap(&mut w, "В две стороны");
    assert!(handles(&w).iter().all(Option::is_some));
    tap(&mut w, "В две стороны");
    tap(&mut w, "Симметрично");
    assert!(handles(&w).iter().all(Option::is_some));
    tap(&mut w, "Плоскость эскиза");
    tap(&mut w, "Смещение");
    let out = w.frame(vec![]);
    let at = w.visible(&out, "0,0");
    w.click(at);
    w.key(Key::A, true);
    w.frame(vec![Event::Text("3,5".into())]);
    w.key(Key::Enter, false);
    tap(&mut w, "Применить");
    let part = &w.editor.doc.parts[0];
    let params = part.spec.pull.as_ref().unwrap();
    assert_eq!(params.taper, 3.5);
    assert_eq!(part.spec.depth, 80.);
    assert_eq!(part.spec.offset, -40.);
    tap(&mut w, "Изменить выдавливание");
    assert!(handles(&w).iter().all(Option::is_some));
    tap(&mut w, "Отмена");
    assert_eq!(w.editor.doc.parts[0].spec.pull.as_ref().unwrap().taper, 3.5);
}

#[test]
fn inspector_reference() {
    for (pct, size) in [
        (100, [1680, 1000]),
        (150, [2160, 1350]),
        (200, [1920, 1240]),
    ] {
        let mut w = Workbench::new(3, pct, size);
        w.capture = Some(Atlas::default());
        w.editor.cylinder_example(0);
        for _ in 0..4 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        w.save_frame("extrusion", pct, size);
        for text in [
            "Профиль",
            "Параметры",
            "Расстояние",
            "Результат",
            "Отмена",
            "Применить",
        ] {
            w.visible(&out, text);
        }
        let apply = w.visible(&out, "Применить");
        w.click(apply);
        assert!(w.editor.pull.is_none());
        assert_eq!(w.editor.doc.parts.len(), 1);
        w.editor.begin_finish(true);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.save_frame("fillet", pct, size);
        let out = w.frame(vec![]);
        w.visible(&out, "Радиус");
        w.click(w.visible(&out, "Отмена"));
        assert!(w.editor.controls.current.is_none());
        w.editor.shell.hide_right = true;
        w.editor.last_action = Some("cylinder");
        w.editor.repeat_model();
        assert!(!w.editor.shell.hide_right);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.save_frame("primitive", pct, size);
        let out = w.frame(vec![]);
        let apply = w.visible(&out, "Применить");
        assert!(apply.x > w.screen.width() * 0.7);
        let at = w.visible(&out, "Параметры");
        w.click(at);
        for _ in 0..2 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        assert_eq!(w.visible(&out, "Применить"), apply);
        w.click(at);
        let out = w.frame(vec![]);
        let radius = w.visible(&out, "Радиус");
        let margin = if w.screen.height() < 770. { 9. } else { 14. };
        let step = pos2(w.screen.right() - margin - 11., radius.y - 5.);
        w.click(step);
        let changed = w.frame(vec![]);
        w.visible(&changed, "11,00");
        let reset = pos2(
            w.screen.right() - margin - 51.,
            w.visible(&changed, "Положение").y
                - if w.screen.height() < 770. {
                    25.
                } else if w.screen.height() < 910. {
                    47.
                } else {
                    54.
                },
        );
        w.click(reset);
        let reset_frame = w.frame(vec![]);
        w.visible(&reset_frame, "10,00");
        w.editor.open_optics();
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let optics = w.frame(vec![]);
        w.save_frame("camera", pct, size);
        w.visible(&optics, "Проекция");
        w.click(w.visible(&optics, "Отмена"));
        assert!(w.editor.nav.optics.is_none());
        assert!(w.editor.model_tool.is_some());
        w.frame(vec![]);
        w.click(apply);
        assert!(w.editor.model_tool.is_some(), "Для цилиндра ещё не выбрана опора");
        assert_eq!(w.editor.doc.parts.len(), 1);
        let numeric = w.frame(vec![]);
        w.click(w.visible(&numeric, "Задать координатами"));
        w.frame(vec![]);
        w.click(apply);
        assert!(w.editor.model_tool.is_none(), "{}", w.editor.message);
        assert_eq!(w.editor.doc.parts.len(), 2);
    }
}

fn flange_sketch() -> Draft {
    use super::super::samples::{add, sketch};
    let mut d = sketch();
    let s = 18_f64 / 55.;
    let c = (1. - s * s).sqrt();
    for (x, r) in [(0., 24.), (0., 18.), (-55., 6.), (55., 6.)] {
        add(&mut d, "circle.center", json!({"center":[x,0.],"radius":r}));
    }
    for k in [-1., 1.] {
        add(
            &mut d,
            "arc.three_point",
            json!({"start":[-32.*s,k*32.*c],"through":[0.,32.*k],"end":[32.*s,k*32.*c]}),
        );
        let end = k * (55. + 14. * s);
        add(
            &mut d,
            "arc.three_point",
            json!({"start":[end,-14.*c],"through":[69.*k,0.],"end":[end,14.*c]}),
        );
        for j in [-1., 1.] {
            add(
                &mut d,
                "line",
                json!({"points":[[k*32.*s,j*32.*c],[end,j*14.*c]],"infer":false}),
            );
        }
    }
    for (id, at) in [("c1", [55., 44.]), ("c2", [47., -38.]), ("c4", [75., 28.])] {
        add(
            &mut d,
            "dimension",
            json!({"entities":[id],"type":"diameter","text_at":at}),
        );
    }
    for (id, at) in [("a2", [-78., 32.]), ("a3", [-45., 44.])] {
        add(
            &mut d,
            "dimension",
            json!({"entities":[id],"type":"radius","text_at":at}),
        );
    }
    let centers: Vec<_> = [-55., 55.]
        .iter()
        .map(|x| {
            d.studio
                .as_ref()
                .unwrap()
                .scene
                .points
                .iter()
                .find(|p| dist(p.1, [*x, 0.]) < 0.01)
                .unwrap()
                .0
                .clone()
        })
        .collect();
    add(
        &mut d,
        "dimension",
        json!({"entities":centers,"type":"horizontal","text_at":[0.,-48.]}),
    );
    let a = d.studio.as_mut().unwrap();
    let material: Vec<_> = a
        .scene
        .profiles
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.hole_curves.is_empty())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(material.len(), 2);
    d.spec
        .book
        .as_mut()
        .unwrap()
        .set_regions(&a.scene.profiles, &material)
        .unwrap();
    a.begin_selection();
    a.picks.clear();
    a.fit_pending = false;
    d.zoom = 4.63;
    d.pan = vec2(158., 0.);
    d
}
#[test]
fn workspace_selector_switches_editors_and_guards_the_draft() {
    use WorkspaceMode::*;
    for (pct, size) in [(100, [1800, 1080]), (150, [1440, 930])] {
        let mut w = Workbench::new(1, pct, size);
        w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
        w.editor.draft = None;
        w.editor.navigate(Home);
        let open = |w: &mut Workbench, current: &str, file: &str| {
            w.frame(vec![]);
            let out = w.frame(vec![]);
            let at = w.visible(&out, "Рабочая среда");
            assert!(out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                if t.galley.text() == current && t.pos.x < 260. && t.pos.y > at.y
                    && t.pos.y < at.y + 32. && !t.galley.elided)), "{file} at {pct}%");
            w.click(at);
            assert!(w.editor.sk_ui.popup(), "{current}");
            let out = w.frame(vec![]);
            let rows = ["Проектирование", "Чертёж", "Программирование", "Симуляция"]
                .map(|t| w.visible(&out, t));
            assert!(rows.iter().all(|p| p.x < 320. && p.y > at.y));
            assert!(rows.windows(2).all(|p| (p[1].y - p[0].y - 36.).abs() < 1.));
            w.save_frame(file, pct, size);
            rows
        };
        for (current, file, row, next) in [
            ("Главное меню", "workspace-home", 0, Model),
            ("Проектирование", "workspace-model", 1, Drawing),
            ("Чертёж", "workspace-drawing", 2, Code),
            ("Программирование", "workspace-code", 3, Sim),
            ("Симуляция", "workspace-sim", 0, Model),
        ] {
            let rows = open(&mut w, current, file);
            w.click(rows[row]);
            assert_eq!(w.editor.mode(), next);
            assert!(!w.editor.sk_ui.popup());
        }
        w.editor.sk_ui.classic = true;
        open(&mut w, "Проектирование", "workspace-classic");
        w.key(Key::Escape, false);
        assert!(!w.editor.sk_ui.popup());
        w.editor.sk_ui.classic = false;
        w.editor.legacy = true;
        let rows = open(&mut w, "Пластина", "workspace-plate");
        w.click(rows[0]);
        assert!(!w.editor.legacy);
        w.editor.choose_plane();
        open(&mut w, "Проектирование", "workspace-planes");
        w.key(Key::Escape, false);
        assert!(w.editor.picking_plane && !w.editor.sk_ui.popup());
        w.editor.create_sketch();
        let rows = open(&mut w, "Проектирование", "workspace-sketch");
        w.click(rows[2]);
        assert_eq!(w.editor.mode(), Sketch);
        assert_eq!(w.editor.shell.target, Some(Code));
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Остаться"));
        assert_eq!(w.editor.mode(), Sketch);
        assert_eq!(w.editor.shell.target, None);
    }
}

#[test]
fn ribbon_shows_only_bodies_and_the_active_sketch() {
    let mut w = Workbench::new(1, 100, [1800, 1080]);
    w.editor.draft = None;
    w.editor.navigate(WorkspaceMode::Model);
    let check = |w: &mut Workbench, expected: &[&str]| {
        w.frame(vec![]);
        let out = w.frame(vec![]);
        // The model tree can also contain a folder named "Тела".
        let first = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == "Тела" => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap();
        let labels: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|s| {
                let Shape::Text(t) = &s.shape else { return None };
                let p = t.galley.rect.translate(t.pos.to_vec2()).center();
                // The toolbar settings button is aligned with the tabs.
                (p.x >= first.x && (p.y - first.y).abs() < 4.
                    && t.galley.text() != "Настроить панель").then(|| t.galley.text())
            })
            .collect();
        assert_eq!(labels, expected);
        first
    };
    let bodies = check(&mut w, &["Тела"]);
    // The former second tab should no longer have an active hit target.
    w.click(bodies + vec2(90., 0.));
    let out = w.frame(vec![]);
    w.visible(&out, "СБОРКА");
    w.editor.choose_plane();
    check(&mut w, &["Тела"]);
    w.editor.create_sketch();
    check(&mut w, &["Тела", "Эскиз"]);
}

#[test]
fn sketch_methods_pick_and_protect_unfinished_geometry() {
    for (pct, size) in [(100, [1800, 1080]), (150, [2160, 1350]), (200, [1920, 1240])] {
        let mut w = Workbench::new(3, pct, size);
        w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
        w.editor.path = "Фланец.sldrcad".into();
        w.editor.draft = Some(flange_sketch());
        if pct > 100 {
            let d = w.editor.draft.as_mut().unwrap();
            d.pan = Vec2::ZERO;
            d.zoom = if pct == 200 { 2.45 } else { 3.6 };
        }
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let tap = |w: &mut Workbench, label: &str| {
            let out = w.frame(vec![]);
            w.click(w.visible(&out, label));
            w.frame(vec![]);
        };
        if pct == 100 {
            tap(&mut w, "СОЗДАНИЕ");
            tap(&mut w, "Прямоугольник");
            w.save_frame("rectangle-menu", pct, size);
            tap(&mut w, "Из центра");
            assert_eq!(w.a().tool, "rectangle.center");
        } else {
            w.editor.draft.as_mut().unwrap().studio.as_mut().unwrap().choose("rectangle.center");
        }
        // Chamfer methods live in the floating window. Other methods remain
        // on the right, including on the compact palette.
        let buttons = |w: &mut Workbench| {
            w.frame(vec![]);
            let out = w.frame(vec![]);
            let window = w.a().tool.starts_with("chamfer.").then(||
                w.ctx.memory(|m| m.area_rect(Id::new(("sketch-modify", "Фаска")))).unwrap()
            );
            let mut cells = vec![];
            for s in &out.shapes {
                if let Shape::Rect(r) = &s.shape
                    && window.map_or_else(||r.rect.left() > size[0] as f32 / w.pp - 310.,
                        |panel| panel.contains_rect(r.rect))
                    && (35.0..=44.1).contains(&r.rect.width())
                    && (r.rect.height() - r.rect.width()).abs() < 0.1
                {
                    cells.push(r.rect.center());
                }
            }
            cells
        };
        let rects = buttons(&mut w);
        assert_eq!(rects.len(), 5, "{rects:?}");
        w.save_frame("rectangle-center", pct, size);
        w.click(rects[3]);
        assert_eq!(w.a().tool, "rectangle.three_point");
        w.click(w.point(-15., 10.));
        assert_eq!(w.a().xy.len(), 1);
        w.click(rects[0]);
        assert_eq!(w.a().queued_tool.as_deref(), Some("rectangle.two_point"));
        assert_eq!(w.a().xy.len(), 1);
        tap(&mut w, "Продолжить");
        assert_eq!(w.a().tool, "rectangle.three_point");
        assert_eq!(w.a().xy.len(), 1);
        for (initial, count, last) in [
            ("line", 2, "line.midpoint"),
            ("circle.center", 5, "circle.three_tangent"),
            ("arc.center_point", 3, "arc.tangent"),
            ("polygon.inscribed", 3, "polygon.edge"),
            ("slot.center_to_center", 5, "slot.arc_three_point"),
            ("spline.fit_point", 3, "spline.control_point_5"),
            ("chamfer.equal_distance", 3, "chamfer.distance_angle"),
        ] {
            w.editor.draft.as_mut().unwrap().studio.as_mut().unwrap().choose(initial);
            let row = buttons(&mut w);
            assert_eq!(row.len(), count, "{initial}");
            w.click(row[count - 1]);
            assert_eq!(w.a().tool, last);
            if pct == 100 {
                w.save_frame(last, pct, size);
            }
        }
    }
}

#[test]
fn sketch_reference_menus() {
    for (pct, size) in [
        (100, [1800, 1080]),
        (150, [2160, 1350]),
        (200, [3600, 2160]),
    ] {
        let mut w = Workbench::new(3, pct, size);
        w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
        w.editor.draft = None;
        w.editor.doc = Document::default();
        w.editor.path.clear();
        w.editor.choose_plane();
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.save_frame("planes", pct, size);
        w.editor.picking_plane = false;
        w.editor.path = "Фланец.sldrcad".into();
        w.editor.message.clear();
        w.editor.draft = Some(flange_sketch());
        if pct == 150 {
            let d = w.editor.draft.as_mut().unwrap();
            d.pan = Vec2::ZERO;
            d.zoom = 3.6;
        }
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.save_frame("flange", pct, size);
        for (t, first, file) in [
            ("СОЗДАНИЕ", "Отрезок от середины", "create"),
            ("ИЗМЕНЕНИЕ", "Скругление", "modify"),
            ("ЗАВИСИМОСТИ", "Касание", "constraints"),
            ("АНАЛИЗ", "Измерить", "analysis"),
        ] {
            let out = w.frame(vec![]);
            w.click(w.visible(&out, t));
            w.frame(vec![]);
            let out = w.frame(vec![]);
            w.save_frame(file, pct, size);
            w.visible(&out, first);
            if pct != 150 {
                w.visible(
                    &out,
                    match file {
                        "create" => "Размер эскиза",
                        "constraints" => "Правильный многоугольник",
                        "modify" => "Изменить параметры",
                        _ => "Оценка экологичности",
                    },
                );
            }
            w.key(Key::Escape, false);
            w.frame(vec![]);
        }

        if pct == 100
            && let Some(path) = std::env::var_os("SKETCH_INPUT_CAPTURE")
        {
            w.editor.finish_sketch();
            assert!(w.editor.draft.is_none(), "{}", w.editor.message);
            std::fs::write(
                Path::new(&path).join("flange-sketch.sldrcad"),
                w.editor.doc.bytes().unwrap(),
            )
            .unwrap();
        }
    }
}

#[test]
fn palette_tree_and_measurement() {
    for (pct, size) in SCALES {
        let mut w = Workbench::new(13, pct, size);
        w.editor.draft = Some(super::super::samples::sketch());
        w.editor
            .draft
            .as_mut()
            .unwrap()
            .studio
            .as_mut()
            .unwrap()
            .begin_selection();
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let tap = |w: &mut Workbench, name: &str| {
            let out = w.frame(vec![]);
            w.click(w.visible(&out, name));
        };
        let dims = |w: &mut Workbench| w.a().scene.view.hide_dimensions || !w.a().show_dims;
        assert!(!dims(&mut w));
        tap(&mut w, "Размеры");
        assert!(dims(&mut w));
        let out = w.frame(vec![]);
        let at = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.pos.x < 190. && t.galley.text() == "Размеры" => {
                    Some(t.pos.y + t.galley.size().y / 2.)
                }
                _ => None,
            })
            .expect("Размеры в дереве");
        let width = (w.screen.width() * 0.165).clamp(195., 268.);
        w.click(pos2(width - 24., at));
        assert!(!dims(&mut w));
        let grid = w.a().scene.view.hide_grid;
        tap(&mut w, "Сетка эскиза");
        assert_ne!(w.a().scene.view.hide_grid, grid);
        tap(&mut w, "АНАЛИЗ");
        tap(&mut w, "Проверка пересечений");
        assert_eq!(w.a().active_key(), "@select");
        tap(&mut w, "Измерить");
        assert_eq!(w.a().active_key(), "@measure");
        let before = w.d().spec.clone();
        w.click(w.point(0., 0.));
        w.click(w.point(15., 20.));
        let points = &w.a().measurement;
        assert_eq!(points.len(), 2);
        assert!((dist(points[0], points[1]) - 25.).abs() < 0.1);
        assert!(w.d().spec == before);
        w.key(Key::Escape, false);
        assert_eq!(w.a().active_key(), "@select");
    }
}

#[test]
fn config_ribbon_series_from_parameter_values() -> Result<()> {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor.draft = None;
    w.editor.doc = File::load(&home::sample_path("view3d-params.sldrcad"))?;
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w.editor.solid_action("variants");
    w.frame(vec![]);
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "8; 12; 16"));
    w.frame(vec![Event::Paste("7,5; 12; 16".into())]);
    let out = w.frame(vec![]);
    w.click(w.visible(&out, "Создать варианты"));
    let out = w.frame(vec![]);
    w.visible(&out, "Вариант 3");
    w.click(w.visible(&out, "Проверить все"));
    let out = w.frame(vec![]);
    w.visible(&out, "с ошибками 0");
    w.save_frame("config-series", 100, size);
    assert!(w.editor.doc.views.configs.is_none());
    w.click(w.visible(&out, "Применить"));
    assert!(w.editor.config_panel.is_none(), "{}", w.editor.message);
    let t = w.editor.doc.views.configs.as_ref().unwrap();
    assert_eq!(t.rows.len(), 4);
    assert_eq!(t.active.as_deref(), Some("Вариант 1"));
    assert!((w.editor.doc.parts[0].volume - 6000.).abs() < 1e-5);
    Ok(())
}

#[test]
fn config_ribbon_commands_create_switch_and_cancel() -> Result<()> {
    for (pct,size) in [(100,[1600,1000]),(125,[1440,900])] {
        let mut w=Workbench::new(1,pct,size);
        w.editor.draft=None;
        w.editor.doc=crate::editor::atelier::configurations::family::sample_configurations()?;
        w.capture=std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_|Atlas::default());
        for _ in 0..3{w.frame(vec![]);}
        let original=w.editor.doc.bytes()?;
        for (command,label,shot) in [
            ("Создать конфигурацию","Вариант 1","config-new"),
            ("Таблица конфигураций","Проверить все","config-table"),
            ("Варианты параметров","Создать варианты","config-variants"),
        ]{
            let out=w.frame(vec![]);w.click(w.visible(&out,"КОНФИГУРАЦИИ"));
            let out=w.frame(vec![]);w.click(w.visible(&out,command));
            w.frame(vec![]);let out=w.frame(vec![]);
            w.save_frame(shot,pct,size);w.visible(&out,label);
            if command=="Таблица конфигураций"{
                w.click(w.visible(&out,"Свойства"));
                let out=w.frame(vec![]);
                w.visible(&out,"КФ.02");
                w.save_frame("config-properties",pct,size);
            }
            let out=w.frame(vec![]);
            w.click(w.visible(&out,"Отмена"));
            assert!(w.editor.config_panel.is_none());
            assert_eq!(w.editor.doc.bytes()?,original);
        }
        let out=w.frame(vec![]);
        w.click(w.visible(&out,"Стандарт"));
        let out=w.frame(vec![]);
        w.save_frame("config-switch",pct,size);
        w.click(w.visible(&out,"Усиленный"));
        assert!((w.editor.doc.parts[0].volume-17600.).abs()<1e-5,"{}",w.editor.message);
        w.editor.travel(false);
        assert_eq!(w.editor.doc.bytes()?,original);
    }
    Ok(())
}

#[test]
fn assembly_position_ribbon_angle_preview_apply_and_revert() -> Result<()> {
    let mut w = Workbench::new(1, 100, [1600, 1000]);
    w.editor.draft = None;
    w.editor.doc = File::load(&home::sample_path("kinematic-pairs.sldrcad"))?;
    for _ in 0..3 { w.frame(vec![]); }
    let tap = |w: &mut Workbench, label: &str| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, label));
    };
    let initial = w.editor.doc.bench_coordinates()[0];
    let angle = initial - 22.5;
    let input = angle.to_string().replace('.', ",");
    for accept in [false, true] {
        tap(&mut w, "СБОРКА");
        tap(&mut w, "Задать угол поворота");
        w.frame(vec![]);
        w.frame(vec![]);
        w.key(Key::A, true);
        w.frame(vec![Event::Paste(input.clone())]);
        w.frame(vec![]);
        assert_eq!(w.editor.doc.bench_coordinates()[0], initial);
        assert_eq!(w.editor.assembly.preview.as_ref().unwrap().bench_coordinates()[0], angle);
        tap(&mut w, if accept { "Применить" } else { "Отмена" });
        assert_eq!(w.editor.doc.bench_coordinates()[0], if accept { angle } else { initial });
        assert!(w.editor.assembly.preview.is_none());
    }
    tap(&mut w, "СБОРКА");
    tap(&mut w, "Вернуть изначальное положение");
    assert_eq!(w.editor.doc.bench_coordinates()[0], initial);
    Ok(())
}

#[test]
fn assembly_flow_ribbon_panels_and_cancel() -> Result<()> {
    let size = [1600, 1000];
    let mut w=Workbench::new(1,100,size);
    w.editor.draft=None;
    w.editor.doc=File::load(&home::sample_path("kinematic-pairs.sldrcad"))?;
    w.capture=std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_|Atlas::default());
    for _ in 0..3{w.frame(vec![]);}
    for (command,label,shot) in [
        ("Соединение","Начальный поворот","joint"),
        ("Жёсткая группа","Включить дочерние компоненты","rigid"),
        ("Новый компонент","Активировать компонент","new"),
        ("Вставить компонент","Начальное положение","insert"),
        ("Связь движений","Обратить направление","link"),
        ("Исследование движения","Добавить движение","study"),
        ("Включить группы контактов","Добавить группу","contacts"),
    ]{
        let out=w.frame(vec![]);w.click(w.visible(&out,"СБОРКА"));
        let out=w.frame(vec![]);w.click(w.visible(&out,command));
        w.frame(vec![]);let out=w.frame(vec![]);
        w.save_frame(shot,100,size);w.visible(&out,label);
        w.click(w.visible(&out,"Отмена"));
        assert_eq!(w.editor.doc.parts.len(),3);
        assert!(w.editor.assembly.picking.is_none());
    }
    let out=w.frame(vec![]);w.click(w.visible(&out,"СБОРКА"));
    let out=w.frame(vec![]);w.click(w.visible(&out,"Включить все контакты"));
    assert!(w.editor.doc.views.mechanism.all);
    w.editor.travel(false);
    assert!(!w.editor.doc.views.mechanism.all);
    Ok(())
}

#[test]
fn assembly_pair_search_opens_the_corresponding_parameters() -> Result<()> {
    let size = [1800,1080];
    let mut w = Workbench::new(1,100,size);
    w.editor.load_manipulator()?;
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 { w.frame(vec![]); }
    for (name, field, label) in [
        ("Вращательная пара", "Угол поворота", "12-revolute"),
        ("Поступательная пара", "Ход", "13-prismatic"),
    ] {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, "Текстовые команды"));
        w.frame(vec![]);
        w.frame(vec![Event::Text(name.into())]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, name));
        w.frame(vec![]);
        w.save_frame(label, 100, size);
        let out = w.frame(vec![]);
        w.visible(&out, field);
        assert!(w.editor.assembly.open);
        assert_eq!(w.editor.assembly.picking, Some(0));
        let r = w.editor.nav.scene_frame.unwrap().0;
        let [x,y,_] = w.editor.scene_projection(r).unwrap().point([-44.,-65.,553.]);
        w.click(r.min + vec2(x,y));
        assert_eq!(w.editor.assembly.faces[0].map(|v| v.0), Some(11));
        assert_eq!(w.editor.assembly.picking, Some(1));
        w.editor.assembly.open = false;
        w.editor.assembly.clear();
        w.editor.clear_model_selection();
    }
    Ok(())
}

#[test]
fn pipe_selects_sketch_element_and_previews_chain() -> Result<()> {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    w.editor.draft = None;
    w.editor.open_pipe(&home::sample_path("pipe-path.sldrcad"));
    for _ in 0..3 { w.frame(vec![]); }
    let rect = w.editor.nav.scene_frame.unwrap().0;
    let mut cam = w.editor.camera;
    cam.zoom *= 1.32;
    let proj = crate::view::Projection::new(cam, rect.size().into(), [-100., -80., 0.], [100., 75., 0.]);
    let [x,y,_] = proj.point([0.,75.,0.]);
    w.click(rect.min + vec2(x,y));
    let out = w.frame(vec![]);
    w.visible(&out, "Кривых в пути — 6");
    w.visible(&out, "Ø отверстия");
    w.visible(&out, "Новое тело");
    w.visible(&out, "Предпросмотр");
    assert!(w.editor.doc.parts.is_empty());
    w.save_frame("pipe-chain",100,size);
    w.click(w.visible(&out,"Выбирать цепочку"));
    let out=w.frame(vec![]);
    w.visible(&out, "Кривых в пути — 1");
    w.click(w.visible(&out,"15,00"));
    w.key(Key::A,true);
    w.frame(vec![Event::Text("10".into())]);
    w.key(Key::Tab,false);
    let out=w.frame(vec![]);
    w.visible(&out,"10,00");
    w.save_frame("pipe-single",100,size);
    w.click(w.visible(&out,"Круг"));
    let out=w.frame(vec![]);
    w.click(w.visible(&out,"Квадрат"));
    let out=w.frame(vec![]);
    w.visible(&out,"Сторона");
    w.click(w.visible(&out,"Полая труба"));
    let out=w.frame(vec![]);
    w.click(w.visible(&out,"Применить"));
    assert_eq!(w.editor.doc.parts.len(),1);
    assert!((w.editor.doc.parts[0].volume - 90000.).abs() < 0.01);
    w.editor.travel(false);
    assert!(w.editor.doc.parts.is_empty());
    Ok(())
}

#[test]
fn solid_native_reference() -> Result<()> {
    let size=[1800,1080];let mut w=Workbench::new(1,100,size);
    w.editor.load_manipulator()?;
    w.capture=std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_|Atlas::default());
    for _ in 0..3{w.frame(vec![]);}
    w.key(Key::H,false);
    w.frame(vec![]);
    assert!(w.editor.model_tool.is_none());
    w.save_frame("00-3D",100,size);
    for (name,t) in [("01-create","СОЗДАНИЕ"),("02-modify","ИЗМЕНЕНИЕ"),("03-assemble","СБОРКА"),("04-construct","ПОСТРОЕНИЯ"),("05-inspect","АНАЛИЗ"),("06-insert","ВСТАВКА")]{
        let out=w.frame(vec![]);w.click(w.visible(&out,t));let menu=w.frame(vec![]);
        if name=="01-create" {
            w.visible(&menu,"Автоматическое моделирование");
            w.visible(&menu,"Выдавливание");
            w.visible(&menu,"STL в твёрдое тело…");
            w.visible(&menu,"Начало координат соединения");
        } else if name=="03-assemble" {
            for title in ["Соединение", "Соединение по месту", "Жёсткая группа", "Привод соединений"] {
                w.visible(&menu, title);
            }
            assert!(!menu.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                if matches!(t.galley.text(), "Копировать с соединениями" | "Вращательная пара"
                    | "Поступательная пара" | "Начало координат соединения"))));
        } else if name=="06-insert" {
            w.visible(&menu,"Копировать с соединениями");
            w.visible(&menu,"Импорт STEP…");
            w.visible(&menu,"Импорт STL…");
            assert!(!menu.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                if t.galley.text() == "STL в твёрдое тело…")));
            w.visible(&menu,"Вставить компонент");
            w.visible(&menu,"Вставить сетку");
        }
        assert!(!menu.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
            if matches!(t.galley.text(), "Отверстие" | "Создать форму"
                | "Производная модель" | "Вставить производную модель"))));
        w.save_frame(name,100,size);w.key(Key::Escape,false);
    }
    let scene=w.editor.nav.scene_frame.unwrap().0;
    let proj=w.editor.scene_projection(scene).unwrap();
    let [x,y,_]=proj.point([-44.,-65.,553.]);
    w.click(scene.min+vec2(x,y));
    assert_eq!(w.editor.current_hit().map(|h|h.body),Some(11));
    let out=w.frame(vec![]);w.click(w.visible(&out,"Смещение грани"));w.frame(vec![]);w.save_frame("07-offset-face",100,size);
    let v=w.editor.doc.parts[11].volume;
    let out=w.frame(vec![]);w.click(w.visible(&out,"Применить"));
    assert!(w.editor.doc.parts[11].volume>v,"{}",w.editor.message);
    w.editor.travel(false);w.frame(vec![]);
    let out=w.frame(vec![]);w.click(w.visible(&out,"Оболочка"));w.frame(vec![]);
    let r=w.editor.nav.scene_frame.unwrap().0;
    let [x,y,_]=w.editor.scene_projection(r).unwrap().point([-44.,-65.,553.]);w.click(r.min+vec2(x,y));w.frame(vec![]);
    w.save_frame("08-shell",100,size);
    let out=w.frame(vec![]);w.visible(&out,"Укажите толщину больше нуля");
    w.click(w.visible(&out,"С радиусом"));
    let out=w.frame(vec![]);
    let value=w.visible(&out,"0,00");w.click(value);w.key(Key::A,true);
    w.frame(vec![Event::Text("8,00".into())]);
    w.frame(vec![]);w.save_frame("10-shell-preview",100,size);
    let out=w.frame(vec![]);w.click(w.visible(&out,"Применить"));
    assert!(w.editor.doc.parts[11].volume<v,"{}",w.editor.test_error());
    w.editor.travel(false);w.frame(vec![]);
    let out=w.frame(vec![]);w.click(w.visible(&out,"Плоскость под углом"));w.frame(vec![]);w.save_frame("09-construction",100,size);
    let r=w.editor.nav.scene_frame.unwrap().0;
    let [x,y,_]=w.editor.scene_projection(r).unwrap().point([-44.,-65.,498.]);w.click(r.min+vec2(x,y));w.frame(vec![]);
    w.save_frame("11-angle-preview",100,size);
    let out=w.frame(vec![]);w.click(w.visible(&out,"Применить"));
    assert_eq!(w.editor.doc.views.active_datums(),1,"{}",w.editor.test_error());
    let saved=File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert_eq!(saved.views.active_datums(),1);
    let [_,_,normal,center]=saved.last_plane_patch().unwrap();
    for x in [-133.,45.]{
        let dist=(x-center[0])*normal[0]+(-65.-center[1])*normal[1]+(496.-center[2])*normal[2];
        assert!(dist.abs()<1e-5,"plane misses edge by {dist}, {center:?} {normal:?}");
    }
    assert!((center[2]-496.).abs()<1e-5 && (center[1]+65.).abs()<1e-5,"{center:?}");
    w.editor.travel(false);
    assert_eq!(w.editor.doc.views.active_datums(),0);
    for (pct,size) in SCALES{
        let mut compact=Workbench::new(1,pct,size);
        compact.editor.draft=None;compact.editor.navigate(WorkspaceMode::Model);
        compact.editor.doc=w.editor.doc.clone();
        compact.editor.path="Манипулятор.sldrcad".into();
        compact.editor.go_home();compact.editor.clear_model_selection();
        compact.capture=std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_|Atlas::default());
        for _ in 0..3{compact.frame(vec![]);}
        let out=compact.frame(vec![]);compact.visible(&out,"СОЗДАНИЕ");
        compact.save_frame("12-compact",pct,size);
        compact.editor.solid_action("shell");compact.frame(vec![]);
        let out=compact.frame(vec![]);compact.click(compact.visible(&out,"Отмена"));
        assert_eq!(compact.editor.doc.parts[11].volume,v);
    }
    Ok(())
}

#[test]
fn press_pull_selects_clicked_sketch_region() {
    let mut w=Workbench::new(3,100,[1680,1000]);
    w.editor.cylinder_example(0);
    w.editor.cancel_model_tool();
    w.editor.solid_action("press_pull");
    for _ in 0..3{w.frame(vec![]);}
    let r=w.editor.nav.scene_frame.unwrap().0;
    w.click(r.center());
    w.frame(vec![]);
    let pull=w.editor.pull.as_ref().expect("Выдавливание по щелчку в окружности");
    assert_eq!(pull.status(false),"Профили · 1");
    assert!(w.editor.doc.parts.is_empty());
}

#[test]
fn solid_on_canvas_placement_and_press_pull_dispatch()->Result<()>{
    let mut w=Workbench::new(3,100,[1800,1080]);
    w.editor.draft=None;
    w.editor.doc=Document::default();
    for _ in 0..2 { w.frame(vec![]); }
    w.editor.solid_action("box");
    w.frame(vec![]);
    let out=w.frame(vec![]);
    let plane=out.shapes.iter().find_map(|s|match &s.shape{
        Shape::Text(t) if t.pos.y>190. && t.galley.text()==PLANES[0]=>Some(t.pos+t.galley.size()*0.5),
        _=>None,
    }).expect("Плоскость основания");
    w.click(plane);
    let r=w.editor.nav.scene_frame.unwrap().0;
    w.click(r.center()-vec2(130.,20.));
    w.click(r.center()+vec2(125.,40.));
    for _ in 0..3{w.frame(vec![]);}
    assert!(w.editor.doc.parts.is_empty());
    let out=w.frame(vec![]); w.click(w.visible(&out,"Применить"));
    assert_eq!(w.editor.doc.parts.len(),1,"{}",w.editor.message);
    for _ in 0..2{w.frame(vec![]);}
    w.editor.solid_action("press_pull");
    let _=w.frame(vec![]);
    let r=w.editor.nav.scene_frame.unwrap().0;
    w.click(r.center());
    w.frame(vec![]);
    assert!(w.editor.model_tool.is_none());
    let out=w.frame(vec![]);
    w.visible(&out,"Смещение грани");
    w.click(w.visible(&out,"Отмена"));
    assert_eq!(w.editor.doc.parts.len(),1);
    Ok(())
}

#[test]
fn placed_joint_from_two_components_to_flag_drag() -> Result<()> {
    let size = [1800,1080];
    let mut w=Workbench::new(1,100,size);
    w.editor.load_placed_sample()?;
    w.capture=std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_|Atlas::default());
    for _ in 0..3{w.frame(vec![]);}
    let tap=|w:&mut Workbench,title:&str|{
        let out=w.frame(vec![]);
        w.click(w.visible(&out,title));
    };
    tap(&mut w,"СБОРКА");
    tap(&mut w,"Соединение по месту");
    assert!(w.editor.placing());
    let r=w.editor.nav.scene_frame.unwrap().0;
    let proj=w.editor.scene_projection(r).unwrap();
    let at=|point|{let [x,y,_]=proj.point(point);r.min+vec2(x,y)};
    let pivot=at([0.,0.,5.]);
    w.click(at([-20.,0.,5.]));
    w.click(at([45.,0.,5.]));
    w.save_frame("14-members",100,size);
    tap(&mut w,"Вращательная пара");
    w.frame(vec![Event::PointerMoved(pivot)]);
    w.save_frame("15-origin",100,size);
    w.click(pivot);
    w.save_frame("16-flag",100,size);
    tap(&mut w,"Создать соединение");
    assert!(!w.editor.placing(),"{}",w.editor.message);
    let initial=w.editor.doc.parts[1].spec.component.pose;
    let m=&w.editor.doc.parts[1].spec.component.mates[0];
    let p=m.info.mount.as_ref().unwrap().point;
    assert!(p[0].abs()<1e-5&&p[1].abs()<1e-5&&(p[2]-5.).abs()<1e-4,"{p:?}");
    let (a,b)=w.editor.test_joint_handle(r).unwrap();
    let button=|pos,pressed|Event::PointerButton{pos,button:PointerButton::Primary,pressed,modifiers:Default::default()};
    w.frame(vec![Event::PointerMoved(a)]);
    let still_size = w.editor.texture.as_ref().unwrap().1;
    w.frame(vec![button(a,true)]);
    w.frame(vec![Event::PointerMoved(b)]);
    let moving_size = w.editor.texture.as_ref().unwrap().1;
    assert!(moving_size[0] < still_size[0] && moving_size[1] < still_size[1]);
    w.save_frame("17-drag",100,size);
    w.frame(vec![button(b,false)]);
    w.frame(vec![]);
    assert_eq!(w.editor.texture.as_ref().unwrap().1, still_size);
    let rotated=w.editor.doc.parts[1].spec.component.pose;
    assert!(rotated!=initial,"{}",w.editor.message);
    assert!(rotated.frame()[0][0].abs()<1e-4);
    assert!(w.editor.doc.parts[0].spec.component.pose==Default::default());
    let bytes=w.editor.doc.bytes()?;
    let reopened=File::restore(serde_json::from_slice(&bytes)?)?;
    assert!(reopened.parts[1].spec.component.pose.frame()[0][0].abs()<1e-4);
    if let Some(path)=std::env::var_os("SKETCH_INPUT_CAPTURE"){
        std::fs::write(Path::new(&path).join("placed.sldrcad"),bytes)?;
    }
    w.editor.travel(false);
    assert!(w.editor.doc.parts[1].spec.component.pose==initial);
    w.editor.travel(true);
    assert!(w.editor.doc.parts[1].spec.component.pose==rotated);
    let out=w.frame(vec![]);
    let title=w.visible(&out,"Вращательная пара 1");
    w.frame(vec![Event::PointerMoved(title)]);
    for pressed in [true,false]{
        w.frame(vec![Event::PointerButton{pos:title,button:PointerButton::Secondary,pressed,modifiers:Default::default()}]);
    }
    w.frame(vec![]);
    w.save_frame("18-tree",100,size);
    tap(&mut w,"Скрыть");
    assert!(w.editor.test_joint_handle(r).is_none());
    assert!(w.editor.doc.parts[1].spec.component.pose==rotated);
    w.frame(vec![Event::PointerMoved(title)]);
    for _ in 0..2 {
        w.frame(vec![button(title,true)]);
        w.frame(vec![button(title,false)]);
    }
    w.frame(vec![]);
    w.frame(vec![]);
    let out=w.frame(vec![]);
    w.visible(&out,"Переименовать");
    assert!(w.ctx.wants_keyboard_input());
    w.frame(vec![Event::Text("Ось пластины".into())]);
    w.key(Key::Enter,false);
    assert_eq!(w.editor.doc.parts[1].spec.component.mates[0].info.name,"Ось пластины");
    Ok(())
}

#[test]
fn placed_drag_creates_joint_without_button_and_escape_reverts_motion() -> Result<()> {
    let mut w=Workbench::new(1,100,[1366,768]);
    w.editor.load_placed_sample()?;
    for _ in 0..3{w.frame(vec![]);}
    w.editor.joint_action("inplace");
    w.editor.choose_member(1);
    w.editor.choose_member(0);
    for _ in 0..3{w.frame(vec![]);}
    let out=w.frame(vec![]);
    w.click(w.visible(&out,"Вращательная пара"));
    let r=w.editor.nav.scene_frame.unwrap().0;
    let [x,y,_]=w.editor.scene_projection(r).unwrap().point([0.,0.,5.]);
    w.click(r.min+vec2(x,y));
    let out=w.frame(vec![]);
    w.visible(&out,"Создать соединение");
    let (a,b)=w.editor.test_joint_handle(r).unwrap();
    let button=|pos,pressed|Event::PointerButton{pos,button:PointerButton::Primary,pressed,modifiers:Default::default()};
    w.frame(vec![Event::PointerMoved(a)]);
    w.frame(vec![button(a,true)]);
    w.frame(vec![Event::PointerMoved(b)]);
    assert!(!w.editor.placing(),"{}",w.editor.message);
    let at=|e:&Editor|e.doc.parts[1].spec.component.pose.frame()[0][0];
    assert!(at(&w.editor).abs()<1e-4);
    w.key(Key::Escape,false);
    w.frame(vec![button(b,false)]);
    assert!((at(&w.editor)-1.).abs()<1e-4);
    assert_eq!(w.editor.doc.parts[1].spec.component.mates.len(),1);
    w.editor.remove_mate_step(1,0)?;
    assert!(w.editor.test_joint_handle(r).is_none());
    Ok(())
}

#[test]
fn placed_slide_arrow_tracks_axis_not_pointer_across_reload() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(1, 100, size);
    w.editor.load_linear_sample()?;
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let tap = |w: &mut Workbench, title: &str| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, title));
    };
    tap(&mut w, "СБОРКА");
    tap(&mut w, "Соединение по месту");
    let r = w.editor.nav.scene_frame.unwrap().0;
    let proj = w.editor.scene_projection(r).unwrap();
    let at = |point| {
        let [x, y, _] = proj.point(point);
        r.min + vec2(x, y)
    };
    let pivot = at([-23., 0., 42.]);
    w.click(pivot);
    w.click(at([65., 0., 25.]));
    tap(&mut w, "Поступательная пара");
    w.frame(vec![Event::PointerMoved(pivot)]);
    w.save_frame("19-slide-snap", 100, size);
    w.click(pivot);
    tap(&mut w, "X");
    let (a, base) = w.editor.test_joint_handle(r).unwrap();
    let dir = (at([22., 0., 42.]) - pivot).normalized();
    assert!(
        a.distance(base + dir * 64.) < 0.05 && base.distance(pivot) < 0.05,
        "{a:?} {base:?} {pivot:?}"
    );
    tap(&mut w, "Обратить направление");
    let (back, _) = w.editor.test_joint_handle(r).unwrap();
    assert!(back.distance(base - dir * 64.) < 0.05);
    tap(&mut w, "Обратить направление");
    w.frame(vec![Event::PointerMoved(a)]);
    w.save_frame("20-slide-arrow", 100, size);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    w.frame(vec![button(a, true)]);
    assert!(!w.editor.placing(), "{}", w.editor.message);
    let pose = |e: &Editor| e.doc.parts[1].spec.component.pose;
    let initial = pose(&w.editor);
    let side = dir.rot90() * 56.;
    w.frame(vec![Event::PointerMoved(a + side)]);
    assert!(pose(&w.editor) == initial);
    let b = a + (at([22., 0., 42.]) - pivot) + side;
    w.frame(vec![Event::PointerMoved(b)]);
    w.save_frame("21-slide-travel", 100, size);
    w.frame(vec![button(b, false)]);
    w.frame(vec![]);
    let check = |w: &Workbench, mm: f64| {
        let q = pose(&w.editor);
        assert!((q.t[0] - mm).abs() < 0.001, "{:?} != {mm}", q.t);
        assert!(q.t[1].abs() < 1e-6 && q.t[2].abs() < 1e-6);
        assert!(q.frame()[..3] == initial.frame()[..3]);
        assert!(w.editor.doc.parts[0].spec.component.pose == Default::default());
    };
    check(&w, 45.);
    w.editor.travel(false);
    check(&w, 0.);
    w.editor.travel(true);
    check(&w, 45.);
    let bytes = w.editor.doc.bytes()?;
    w.editor.doc = File::restore(serde_json::from_slice(&bytes)?)?;
    check(&w, 45.);
    if let Some(path) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&path).join("linear-guide.sldrcad"), bytes)?;
    }
    let (tip, p) = w.editor.test_joint_handle(r).unwrap();
    assert!(p.distance(at([22., 0., 42.])) < 0.05);
    w.frame(vec![Event::PointerMoved(tip)]);
    w.frame(vec![button(tip, true)]);
    let c = tip + (at([-43., 0., 42.]) - p);
    w.frame(vec![Event::PointerMoved(c)]);
    w.frame(vec![button(c, false)]);
    check(&w, -20.);
    w.save_frame("22-slide-reverse", 100, size);
    let (tip, _) = w.editor.test_joint_handle(r).unwrap();
    let original = w.editor.camera;
    w.frame(vec![Event::PointerMoved(tip)]);
    w.frame(vec![button(tip, true)]);
    let d = tip + (at([87., 0., 42.]) - at([-43., 0., 42.]));
    w.frame(vec![Event::PointerMoved(d)]);
    check(&w, 110.);
    assert!(w.editor.test_joint_handle(r).unwrap().0.distance(d) < 0.05);
    w.key(Key::Escape, false);
    w.frame(vec![button(d, false)]);
    check(&w, -20.);
    assert_eq!(w.editor.camera, original);
    Ok(())
}

#[test]
fn placed_limits_creation_drag_edit_and_reload() -> Result<()> {
    let size = [1800, 1080];
    for slide in [true, false] {
        let mut w = Workbench::new(1, 100, size);
        if slide {
            w.editor.load_linear_sample()?;
        } else {
            w.editor.load_placed_sample()?;
        }
        w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let tap = |w: &mut Workbench, title: &str| {
            let out = w.frame(vec![]);
            w.click(w.visible(&out, title));
        };
        let field = |w: &mut Workbench, title: &str, text: &str| {
            let out = w.frame(vec![]);
            w.click(w.visible(&out, title) + vec2(125., 0.));
            w.key(Key::A, true);
            if text.is_empty() {
                w.key(Key::Backspace, false);
            } else {
                w.frame(vec![Event::Paste(text.to_owned())]);
            }
            w.frame(vec![]);
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        tap(&mut w, "СБОРКА");
        tap(&mut w, "Соединение по месту");
        let r = w.editor.nav.scene_frame.unwrap().0;
        let proj = w.editor.scene_projection(r).unwrap();
        let at = |point| {
            let [x, y, _] = proj.point(point);
            r.min + vec2(x, y)
        };
        let origin = if slide {
            at([-23., 0., 42.])
        } else {
            at([0., 0., 5.])
        };
        let name = if slide {
            "Поступательная пара"
        } else {
            "Вращательная пара"
        };
        w.click(if slide { origin } else { at([-20., 0., 5.]) });
        w.click(if slide {
            at([65., 0., 25.])
        } else {
            at([45., 0., 5.])
        });
        tap(&mut w, name);
        w.click(origin);
        if slide {
            tap(&mut w, "X");
        }
        field(&mut w, "Максимум", if slide { "50,25" } else { "65" });
        field(&mut w, "Минимум", "80");
        let out = w.frame(vec![]);
        w.visible(&out, "Минимум не может быть больше максимума");
        tap(&mut w, "Создать соединение");
        assert!(w.editor.placing());
        field(&mut w, "Минимум", if slide { "-25,5" } else { "-30" });
        let out = w.frame(vec![]);
        w.frame(vec![Event::PointerMoved(
            w.visible(&out, "Создать соединение"),
        )]);
        w.save_frame(
            if slide {
                "23-slide-limits"
            } else {
                "26-angle-limits"
            },
            100,
            size,
        );
        tap(&mut w, "Создать соединение");
        assert!(!w.editor.placing(), "{}", w.editor.message);
        let value = |w: &Workbench| {
            w.editor.doc.parts[1].spec.component.mates[0].definition()["Значение"]
                .as_f64()
                .unwrap()
        };
        let (start, quarter) = w.editor.test_joint_handle(r).unwrap();
        let end = if slide {
            start + (at([57., 0., 42.]) - origin)
        } else {
            quarter
        };
        let max = if slide { 50.25 } else { 65. };
        w.frame(vec![Event::PointerMoved(start)]);
        w.frame(vec![button(start, true)]);
        w.frame(vec![Event::PointerMoved(end)]);
        assert_eq!(value(&w), max);
        if slide {
            w.frame(vec![Event::PointerMoved(
                end - (at([-20., 0., 42.]) - origin),
            )]);
            assert!((value(&w) - 47.25).abs() < 0.001);
            w.frame(vec![Event::PointerMoved(end)]);
        }
        w.frame(vec![]);
        w.save_frame(
            if slide {
                "24-slide-stop"
            } else {
                "27-angle-stop"
            },
            100,
            size,
        );
        w.frame(vec![button(end, false)]);
        assert_eq!(value(&w), max);
        assert_eq!(w.editor.doc.file_format(), "solidarcad.sketch/37");
        let out = w.frame(vec![]);
        let title = w.visible(&out, &format!("{name} 1"));
        w.frame(vec![Event::PointerMoved(title)]);
        for pressed in [true, false] {
            w.frame(vec![Event::PointerButton {
                pos: title,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Default::default(),
            }]);
        }
        w.frame(vec![]);
        tap(&mut w, "Изменить соединение");
        field(&mut w, "Максимум", if slide { "35" } else { "45" });
        let out = w.frame(vec![]);
        w.visible(&out, "после применения");
        w.frame(vec![Event::PointerMoved(w.visible(&out, "Применить"))]);
        w.save_frame(
            if slide {
                "25-slide-edit"
            } else {
                "28-angle-edit"
            },
            100,
            size,
        );
        tap(&mut w, "Применить");
        let new_max = if slide { 35. } else { 45. };
        assert_eq!(value(&w), new_max);
        w.editor.travel(false);
        assert_eq!(value(&w), max);
        w.editor.travel(true);
        assert_eq!(value(&w), new_max);
        let bytes = w.editor.doc.bytes()?;
        w.editor.doc = File::restore(serde_json::from_slice(&bytes)?)?;
        if let Some(path) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
            std::fs::write(
                Path::new(&path).join(if slide {
                    "limited-guide.sldrcad"
                } else {
                    "limited-ring.sldrcad"
                }),
                bytes,
            )?;
        }
        let (tip, _) = w.editor.test_joint_handle(r).unwrap();
        w.frame(vec![Event::PointerMoved(tip)]);
        w.frame(vec![button(tip, true)]);
        let back = if slide {
            tip - (at([57., 0., 42.]) - origin)
        } else {
            origin - (quarter - origin)
        };
        if !slide {
            w.frame(vec![Event::PointerMoved(start)]);
        }
        w.frame(vec![Event::PointerMoved(back)]);
        w.frame(vec![button(back, false)]);
        assert_eq!(value(&w), if slide { -25.5 } else { -30. });
        assert!(w.editor.doc.parts[0].spec.component.pose == Default::default());
        w.editor.select_mate(1, 0, true);
        w.frame(vec![]);
        field(&mut w, "Минимум", "");
        field(&mut w, "Максимум", "");
        tap(&mut w, "Применить");
        let m = &w.editor.doc.parts[1].spec.component.mates[0];
        assert!(!m.has_limits());
        assert_eq!(w.editor.doc.file_format(), "solidarcad.sketch/36");
    }
    Ok(())
}

#[test]
fn placed_cylinder_independent_handles_and_limits() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(1, 100, size);
    w.editor.load_cylinder_sample()?;
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let tap = |w: &mut Workbench, title: &str| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, title));
    };
    let field = |w: &mut Workbench, title: &str, column: &str, text: &str| {
        let out = w.frame(vec![]);
        let pos = if title=="Значение" {
            pos2(w.visible(&out,title).x,w.visible(&out,if column=="Ход, мм"{"Ход"}else{"Угол поворота"}).y)
        } else {pos2(w.visible(&out, column).x, w.visible(&out, title).y)};
        w.click(pos);
        w.key(Key::A, true);
        w.frame(vec![Event::Paste(text.to_owned())]);
        if title == "Значение" {
            w.key(Key::Enter, false);
        }
        w.frame(vec![]);
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let press = |w: &mut Workbench, pos: Pos2| {
        w.frame(vec![Event::PointerMoved(pos)]);
        w.frame(vec![button(pos, true)]);
    };
    let release = |w: &mut Workbench, pos: Pos2| {
        w.frame(vec![button(pos, false)]);
        w.frame(vec![]);
    };
    let check = |w: &Workbench, x: f64, deg: f64| {
        let m = &w.editor.doc.parts[1].spec.component.mates;
        assert_eq!(m.len(), 1);
        let args = m[0].definition();
        assert_eq!(args["Вид"], "Цилиндрическая пара");
        assert!(
            (args["Ход"].as_f64().unwrap() - x).abs() < 0.001,
            "{args}, expected {x}"
        );
        assert!(
            (args["Угол поворота"].as_f64().unwrap() - deg).abs() < 0.001,
            "{args}, expected {deg}"
        );
        let q = w.editor.doc.parts[1].spec.component.pose;
        assert!(
            (q.t[0] - x).abs() < 0.001 && q.t[1].abs() < 0.001 && q.t[2].abs() < 0.001,
            "{:?}",
            q.t
        );
        let frame = q.frame();
        assert!((frame[1][2] - deg.to_radians().sin()).abs() < 1e-4);
        assert!((frame[1][1] - deg.to_radians().cos()).abs() < 1e-4);
        assert!(w.editor.doc.parts[0].spec.component.pose == Default::default());
    };
    tap(&mut w, "СБОРКА");
    tap(&mut w, "Соединение по месту");
    let r = w.editor.nav.scene_frame.unwrap().0;
    let proj = w.editor.scene_projection(r).unwrap();
    let at = |point| {
        let [x, y, _] = proj.point(point);
        r.min + vec2(x, y)
    };
    let origin = at([-83., 0., 0.]);
    let dx = |x: f32| at([-83. + x, 0., 0.]) - origin;
    w.click(origin);
    w.click(at([0., -32., -19.]));
    tap(&mut w, "Цилиндрическая пара");
    w.frame(vec![Event::PointerMoved(origin)]);
    w.save_frame("29-cylinder-axis", 100, size);
    w.click(origin);
    tap(&mut w, "X");
    let (arrow, _, center, _) = w.editor.test_cylinder_handles(r, 0.).unwrap();
    assert!(center.distance(origin) < 0.05);
    field(&mut w, "Минимум", "Ход, мм", "-24");
    field(&mut w, "Максимум", "Ход, мм", "16");
    field(&mut w, "Минимум", "Угол, °", "-45");
    field(&mut w, "Максимум", "Угол, °", "-50");
    let out = w.frame(vec![]);
    w.visible(&out, "Минимум не может быть больше максимума");
    w.click(arrow);
    assert!(w.editor.placing());
    field(&mut w, "Максимум", "Угол, °", "60");
    w.frame(vec![Event::PointerMoved(arrow)]);
    w.save_frame("30-cylinder-create", 100, size);
    press(&mut w, arrow);
    assert!(!w.editor.placing(), "{}", w.editor.message);
    let at_max = arrow + dx(26.);
    w.frame(vec![Event::PointerMoved(at_max)]);
    w.frame(vec![]);
    check(&w, 16., 0.);
    w.save_frame("31-cylinder-slide", 100, size);
    release(&mut w, at_max);
    let (_, flag, pivot, turn) = w.editor.test_cylinder_handles(r, 83.).unwrap();
    assert!(pivot.distance(origin + dx(16.)) < 0.05);
    press(&mut w, flag);
    w.frame(vec![Event::PointerMoved(turn)]);
    w.frame(vec![]);
    check(&w, 16., 60.);
    w.save_frame("32-cylinder-turn", 100, size);
    release(&mut w, turn);
    w.editor.travel(false);
    check(&w, 16., 0.);
    w.editor.travel(true);
    check(&w, 16., 60.);
    w.editor.select_mate(1, 0, true);
    w.frame(vec![]);
    field(&mut w, "Максимум", "Ход, мм", "12");
    field(&mut w, "Максимум", "Угол, °", "45");
    w.save_frame("33-cylinder-edit", 100, size);
    tap(&mut w, "Применить");
    check(&w, 12., 45.);
    assert_eq!(w.editor.doc.file_format(), "solidarcad.sketch/38");
    w.editor.doc = File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    w.frame(vec![]);
    let (a, _, _, _) = w.editor.test_cylinder_handles(r, 0.).unwrap();
    press(&mut w, a);
    let b = a + dx(-47.);
    w.frame(vec![Event::PointerMoved(b)]);
    release(&mut w, b);
    check(&w, -24., 45.);
    let (_, a, _, b) = w.editor.test_cylinder_handles(r, -63.).unwrap();
    press(&mut w, a);
    w.frame(vec![Event::PointerMoved(b)]);
    release(&mut w, b);
    check(&w, -24., -45.);
    w.editor.select_mate(1, 0, true);
    w.frame(vec![]);
    field(&mut w, "Значение", "Ход, мм", "3,5");
    field(&mut w, "Значение", "Угол, °", "24");
    tap(&mut w, "Применить");
    check(&w, 3.5, 24.);
    w.editor.go_home();
    w.frame(vec![]);
    w.save_frame("34-cylinder", 100, size);
    let bytes = w.editor.doc.bytes()?;
    w.editor.doc = File::restore(serde_json::from_slice(&bytes)?)?;
    check(&w, 3.5, 24.);
    if let Some(path) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&path).join("cylindrical.sldrcad"), bytes)?;
    }
    Ok(())
}

#[test]
fn drive_cylinder_window_uses_one_history_step_and_independent_axes() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(1, 100, size);
    w.editor.load_cylinder_sample()?;
    w.editor.doc = File::load(&crate::editor::home::sample_path("cylindrical.sldrcad"))?;
    w.editor.go_home();
    w.editor.select_mate(1, 0, false);
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let tap = |w: &mut Workbench, title: &str| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, title));
    };
    let field = |w: &mut Workbench, header: &str, row: &str, value: &str| {
        let out = w.frame(vec![]);
        w.click(pos2(w.visible(&out, header).x, w.visible(&out, row).y));
        w.key(Key::A, true);
        w.frame(vec![Event::Paste(value.into())]);
        w.frame(vec![]);
    };
    let state = |doc: &Document| {
        let mates = &doc.parts[1].spec.component.mates;
        assert_eq!(mates.len(), 1);
        let def = mates[0].definition();
        let x = def["Ход"].as_f64().unwrap();
        let angle = def["Угол поворота"].as_f64().unwrap();
        let pose = doc.parts[1].spec.component.pose;
        assert!((pose.t[0] - x).abs() < 1e-5);
        assert!((pose.frame()[1][2] - angle.to_radians().sin()).abs() < 1e-5);
        assert!(doc.parts[0].spec.component.pose == Default::default());
        (x, angle)
    };
    let play = |w: &mut Workbench, row: &str| {
        let out = w.frame(vec![]);
        w.click(pos2(w.visible(&out, "Пуск").x, w.visible(&out, row).y));
    };
    let before = w.editor.undo.len();
    let out = w.frame(vec![]);
    let title = w.visible(&out, "Цилиндрическая пара 1");
    w.frame(vec![Event::PointerMoved(title)]);
    for pressed in [true, false] {
        w.frame(vec![Event::PointerButton {
            pos: title,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Default::default(),
        }]);
    }
    w.frame(vec![]);
    tap(&mut w, "Привод соединений");
    w.frame(vec![]);
    w.save_frame("35-drive-start", 100, size);
    assert_eq!(state(&w.editor.doc), (3.5, 24.));
    field(&mut w, "Изменение", "Ход", "-10,5");
    field(&mut w, "Изменение", "Угол поворота", "-60");
    w.save_frame("36-drive-both", 100, size);
    play(&mut w, "Оба движения одновременно");
    for _ in 0..6 {
        w.frame(vec![]);
    }
    let (x, a) = state(
        w.editor
            .assembly
            .preview
            .as_deref()
            .expect("motion preview"),
    );
    assert!(
        x < 3.49 && x > -7. && ((x - 3.5) / 10.5 - (a - 24.) / 60.).abs() < 1e-5,
        "{x} {a}"
    );
    assert_eq!(state(&w.editor.doc), (3.5, 24.));
    assert_eq!(w.editor.undo.len(), before);
    w.save_frame("37-drive-play", 100, size);
    play(&mut w, "Ход");
    w.frame(vec![]);
    let (x, a) = state(w.editor.assembly.preview.as_deref().unwrap());
    assert!(x < 3.5 && a == 24.);
    play(&mut w, "Угол поворота");
    w.frame(vec![]);
    let (x, a) = state(w.editor.assembly.preview.as_deref().unwrap());
    assert!(x == 3.5 && a < 24.);
    tap(&mut w, "Применить");
    assert!(w.editor.assembly.preview.is_none());
    assert_eq!(state(&w.editor.doc), (-7., -36.));
    assert_eq!(w.editor.undo.len(), before + 1);
    w.editor.travel(false);
    assert_eq!(state(&w.editor.doc), (3.5, 24.));
    w.editor.travel(true);
    assert_eq!(state(&w.editor.doc), (-7., -36.));
    let open = |w: &mut Workbench| {
        w.editor.select_mate(1, 0, false);
        w.editor.solid_action("drive");
        w.frame(vec![]);
        w.frame(vec![]);
    };
    open(&mut w);
    field(&mut w, "Изменение", "Угол поворота", "bad");
    tap(&mut w, "Применить");
    assert_eq!(state(&w.editor.doc), (-7., -36.));
    tap(&mut w, "Угол поворота");
    field(&mut w, "Изменение", "Ход", "40");
    w.save_frame("38-drive-stroke", 100, size);
    tap(&mut w, "Применить");
    assert_eq!(state(&w.editor.doc), (12., -36.));
    open(&mut w);
    tap(&mut w, "Положение");
    tap(&mut w, "Ход");
    field(&mut w, "Значение", "Угол поворота", "34,5");
    w.save_frame("39-drive-turn", 100, size);
    tap(&mut w, "Применить");
    assert_eq!(state(&w.editor.doc), (12., 34.5));
    open(&mut w);
    tap(&mut w, "Положение");
    field(&mut w, "Значение", "Ход", "-90");
    field(&mut w, "Значение", "Угол поворота", "160");
    field(&mut w, "Ход, мм", "Минимум", "-20");
    field(&mut w, "Угол, °", "Максимум", "42");
    w.save_frame("40-drive-stops", 100, size);
    tap(&mut w, "Применить");
    let restored = File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    assert_eq!(state(&restored), (-20., 42.));
    open(&mut w);
    play(&mut w, "Оба движения одновременно");
    assert!(w.editor.assembly.preview.is_some());
    w.key(Key::Escape, false);
    w.frame(vec![]);
    assert!(w.editor.assembly.preview.is_none() && w.editor.assembly.drive.is_none());
    assert_eq!(state(&w.editor.doc), (-20., 42.));
    Ok(())
}

#[test]
fn drive_single_coordinate_works_in_the_same_panel() -> Result<()> {
    for (sample, label, initial, shot) in [
        ("limited-guide.sldrcad", "Ход", 35., "41-drive-linear"),
        (
            "limited-ring.sldrcad",
            "Угол поворота",
            45.,
            "42-drive-rotary",
        ),
    ] {
        let size = [1440, 900];
        let mut w = Workbench::new(1, 100, size);
        if label == "Ход" {
            w.editor.load_linear_sample()?;
        } else {
            w.editor.load_placed_sample()?;
        }
        w.editor.doc = File::load(&crate::editor::home::sample_path(sample))?;
        w.editor.go_home();
        w.editor.select_mate(1, 0, false);
        w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.editor.solid_action("drive");
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        w.visible(&out, "Степени свободы (1)");
        w.visible(&out, "Ограничения движения");
        w.click(pos2(
            w.visible(&out, "Изменение").x,
            w.visible(&out, label).y,
        ));
        w.key(Key::A, true);
        w.frame(vec![Event::Paste("-12,5".into())]);
        let out = w.frame(vec![]);
        let apply = w.visible(&out, "Применить");
        w.frame(vec![Event::PointerMoved(apply)]);
        w.save_frame(shot, 100, size);
        w.click(apply);
        let m = w.editor.doc.parts[1].spec.component.mates[0].definition();
        assert_eq!(m["Значение"].as_f64(), Some(initial - 12.5), "{m}");
        assert_eq!(m["Максимум"].as_f64(), Some(initial));
    }
    Ok(())
}

#[test]
fn placed_screw_links_both_handles_drive_edit_and_reload() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(1, 100, size);
    w.editor.load_shaft_sample(true)?;
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let tap = |w: &mut Workbench, title: &str| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, title));
    };
    let field = |w: &mut Workbench, title: &str, column: &str, text: &str| {
        let out = w.frame(vec![]);
        let pos = if title == "Шаг резьбы" {
            w.visible(&out, title) + vec2(110., 0.)
        } else if matches!(title, "Значение" | "Изменение") {
            pos2(
                w.visible(&out, title).x,
                w.visible(
                    &out,
                    if column == "Ход, мм" {
                        "Ход"
                    } else {
                        "Угол поворота"
                    },
                )
                .y,
            )
        } else {
            pos2(w.visible(&out, column).x, w.visible(&out, title).y)
        };
        w.click(pos);
        w.key(Key::A, true);
        w.frame(vec![Event::Paste(text.to_owned())]);
        if title == "Значение" {
            w.key(Key::Enter, false);
        }
        w.frame(vec![]);
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let press = |w: &mut Workbench, pos: Pos2| {
        w.frame(vec![Event::PointerMoved(pos)]);
        w.frame(vec![button(pos, true)]);
    };
    let release = |w: &mut Workbench, pos: Pos2| {
        w.frame(vec![button(pos, false)]);
        w.frame(vec![]);
    };
    let check = |w: &Workbench, x: f64, deg: f64| {
        let m = &w.editor.doc.parts[1].spec.component.mates;
        assert_eq!(m.len(), 1);
        let args = m[0].definition();
        assert_eq!(args["Вид"], "Винтовая пара");
        assert!(
            (args["Ход"].as_f64().unwrap() - x).abs() < 0.001,
            "{args}, expected {x}"
        );
        assert!(
            (args["Угол поворота"].as_f64().unwrap() - deg).abs() < 0.001,
            "{args}, expected {deg}"
        );
        let q = w.editor.doc.parts[1].spec.component.pose;
        assert!(
            (q.t[0] - x).abs() < 0.001 && q.t[1].abs() < 0.001 && q.t[2].abs() < 0.001,
            "{:?}",
            q.t
        );
        let frame = q.frame();
        assert!((frame[1][2] - deg.to_radians().sin()).abs() < 1e-4);
        assert!((frame[1][1] - deg.to_radians().cos()).abs() < 1e-4);
        assert!(w.editor.doc.parts[0].spec.component.pose == Default::default());
    };
    tap(&mut w, "СБОРКА");
    tap(&mut w, "Соединение по месту");
    let r = w.editor.nav.scene_frame.unwrap().0;
    let proj = w.editor.scene_projection(r).unwrap();
    let at = |point| {
        let [x, y, _] = proj.point(point);
        r.min + vec2(x, y)
    };
    let origin = at([-83., 0., 0.]);
    let dx = |x: f32| at([-83. + x, 0., 0.]) - origin;
    w.click(origin);
    w.click(at([0., -32., -19.]));
    tap(&mut w, "Винтовая пара");
    w.frame(vec![Event::PointerMoved(origin)]);
    w.click(origin);
    tap(&mut w, "X");
    field(&mut w, "Шаг резьбы", "", "0");
    let out = w.frame(vec![]);
    w.visible(&out, "Задайте положительный шаг");
    tap(&mut w, "Создать соединение");
    assert!(w.editor.placing());
    field(&mut w, "Шаг резьбы", "", "8");
    field(&mut w, "Минимум", "Ход, мм", "-12");
    field(&mut w, "Максимум", "Ход, мм", "18");
    field(&mut w, "Минимум", "Угол, °", "-720");
    field(&mut w, "Максимум", "Угол, °", "720");
    let (arrow, flag, _, _) = w.editor.test_cylinder_handles(r, 0.).unwrap();
    w.frame(vec![Event::PointerMoved(arrow)]);
    w.save_frame("43-screw-create", 100, size);
    tap(&mut w, "Создать соединение");
    check(&w, 0., 0.);
    let targets =
        [90., 180., 270., 360., 450.].map(|a| w.editor.test_cylinder_handles(r, a).unwrap().3);
    press(&mut w, flag);
    for (j, p) in targets.into_iter().enumerate() {
        w.frame(vec![Event::PointerMoved(p)]);
        w.frame(vec![]);
        let n = (j + 1) as f64;
        check(&w, 2. * n, 90. * n);
        if j == 0 {
            w.save_frame("44-screw-turn", 100, size);
        }
    }
    release(&mut w, targets[4]);
    let tip = w.editor.test_cylinder_handles(r, 0.).unwrap().0;
    press(&mut w, tip);
    let slide = tip + dx(-9.);
    w.frame(vec![Event::PointerMoved(slide)]);
    w.frame(vec![]);
    check(&w, 1., 45.);
    w.save_frame("45-screw-slide", 100, size);
    w.frame(vec![Event::PointerMoved(tip + dx(20.))]);
    check(&w, 16., 720.);
    w.frame(vec![Event::PointerMoved(tip + dx(-40.))]);
    release(&mut w, tip + dx(-40.));
    check(&w, -12., -540.);
    w.editor.travel(false);
    check(&w, 10., 450.);
    w.editor.travel(true);
    check(&w, -12., -540.);
    w.editor.select_mate(1, 0, true);
    w.frame(vec![]);
    field(&mut w, "Шаг резьбы", "", "2,5");
    tap(&mut w, "Левая");
    field(&mut w, "Значение", "Угол, °", "360");
    w.save_frame("46-screw-edit", 100, size);
    tap(&mut w, "Применить");
    check(&w, -2.5, 360.);
    assert_eq!(w.editor.doc.file_format(), "solidarcad.sketch/39");
    w.editor.doc = File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    check(&w, -2.5, 360.);
    w.editor.select_mate(1, 0, true);
    w.frame(vec![]);
    field(&mut w, "Шаг резьбы", "", "8");
    tap(&mut w, "Правая");
    field(&mut w, "Значение", "Ход, мм", "2");
    tap(&mut w, "Применить");
    check(&w, 2., 90.);
    let open = |w: &mut Workbench| {
        w.editor.select_mate(1, 0, false);
        w.editor.solid_action("drive");
        w.frame(vec![]);
        w.frame(vec![]);
    };
    open(&mut w);
    field(&mut w, "Изменение", "Угол, °", "360");
    w.save_frame("47-screw-drive", 100, size);
    tap(&mut w, "Применить");
    check(&w, 10., 450.);
    open(&mut w);
    tap(&mut w, "Положение");
    field(&mut w, "Значение", "Ход, мм", "1");
    tap(&mut w, "Применить");
    check(&w, 1., 45.);
    w.editor.go_home();
    w.frame(vec![]);
    w.save_frame("48-screw", 100, size);
    let bytes = w.editor.doc.bytes()?;
    w.editor.doc = File::restore(serde_json::from_slice(&bytes)?)?;
    check(&w, 1., 45.);
    if let Some(path) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&path).join("screw.sldrcad"), bytes)?;
    }
    Ok(())
}

impl Workbench {
    fn joint_field(&mut self, title: &str, column: &str, text: &str) {
        let w = self;
        let out = w.frame(vec![]);
        let pos = if matches!(title, "Значение" | "Изменение") {
            pos2(w.visible(&out, title).x, w.visible(&out, column).y)
        } else {
            pos2(w.visible(&out, column).x, w.visible(&out, title).y)
        };
        w.click(pos);
        w.key(Key::A, true);
        w.frame(vec![Event::Paste(text.to_owned())]);
        w.key(Key::Enter, false);
        w.frame(vec![]);
    }

    fn drag_channel(&mut self, j: usize, delta: f32, shot: &str) {
        let w = self;
        let r = w.editor.nav.scene_frame.unwrap().0;
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let (grab, p, _) = w.editor.test_channel_handle(r, j, delta).unwrap();
        w.frame(vec![Event::PointerMoved(grab)]);
        w.frame(vec![button(grab, true)]);
        w.frame(vec![Event::PointerMoved(p)]);
        w.frame(vec![]);
        if !shot.is_empty() {
            w.save_frame(shot, 100, [1800, 1080]);
        }
        w.frame(vec![button(p, false)]);
        w.frame(vec![]);
    }
}

#[test]
fn placed_spherical_axes_and_limits() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(1, 100, size);
    w.editor.load_spherical_sample()?;
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let tap = |w: &mut Workbench, title: &str| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, title));
    };
    tap(&mut w, "СБОРКА");
    tap(&mut w, "Соединение по месту");
    let r = w.editor.nav.scene_frame.unwrap().0;
    let proj = w.editor.scene_projection(r).unwrap();
    let at = |point| {
        let [x, y, _] = proj.point(point);
        r.min + vec2(x, y)
    };
    let center = at([0., 0., 36.]);
    w.click(at([0., 0., 76.]));
    w.click(at([-5., -40., 8.]));
    tap(&mut w, "Сферическая пара");
    w.frame(vec![Event::PointerMoved(center)]);
    w.save_frame("49-ball-center", 100, size);
    w.click(center);
    let (_, _, origin) = w.editor.test_channel_handle(r, 0, 20.).unwrap();
    assert!(origin.distance(center) < 0.05);
    w.joint_field("Минимум", "X, °", "-30");
    w.joint_field("Максимум", "X, °", "35");
    w.joint_field("Минимум", "Y, °", "-25");
    w.joint_field("Максимум", "Y, °", "30");
    w.joint_field("Минимум", "Z, °", "-90");
    w.joint_field("Максимум", "Z, °", "-100");
    tap(&mut w, "Создать соединение");
    assert!(w.editor.placing());
    w.joint_field("Максимум", "Z, °", "90");
    let out = w.frame(vec![]);
    w.frame(vec![Event::PointerMoved(
        w.visible(&out, "Создать соединение"),
    )]);
    w.save_frame("50-ball-create", 100, size);
    tap(&mut w, "Создать соединение");
    let args = w.editor.doc.parts[1].spec.component.mates[0].definition();
    let point: [f64; 3] = serde_json::from_value(args["Точка"].clone())?;
    assert!(
        (point[2] - 36.).abs() < 1e-5 && point[0].abs() + point[1].abs() < 1e-5,
        "{args}"
    );
    let check = |w: &Workbench, angles: [f64; 3]| {
        let d = &w.editor.doc;
        let m = &d.parts[1].spec.component.mates[0];
        let args = m.definition();
        assert_eq!(args["Вид"], "Сферическая пара");
        for (j, key) in ["Угол X", "Угол Y", "Угол Z"].iter().enumerate() {
            assert!(
                (args[*key].as_f64().unwrap() - angles[j]).abs() < 0.002,
                "{args}, expected {angles:?}"
            );
        }
        let q = d.parts[1].spec.component.pose;
        let center = q.point([0., 0., 36.]);
        assert!(
            center[0].abs() + center[1].abs() + (center[2] - 36.).abs() < 1e-5,
            "{center:?}"
        );
        assert!(d.parts[0].spec.component.pose == Default::default());
        let [a, b, c] = angles.map(f64::to_radians);
        let x = q.frame()[0];
        assert!((x[0] - b.cos() * c.cos()).abs() < 1e-4);
        assert!((x[1] - b.cos() * c.sin()).abs() < 1e-4);
        assert!((x[2] + b.sin()).abs() < 1e-4);
        assert!((q.frame()[1][2] - a.sin() * b.cos()).abs() < 1e-4);
    };
    check(&w, [0.; 3]);
    w.drag_channel(0, 50., "51-ball-x");
    check(&w, [35., 0., 0.]);
    w.drag_channel(1, -45., "52-ball-y");
    check(&w, [35., -25., 0.]);
    w.drag_channel(2, 110., "53-ball-z");
    check(&w, [35., -25., 90.]);
    w.editor.travel(false);
    check(&w, [35., -25., 0.]);
    w.editor.travel(true);
    check(&w, [35., -25., 90.]);
    assert_eq!(w.editor.doc.file_format(), "solidarcad.sketch/40");
    w.editor.doc = File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    check(&w, [35., -25., 90.]);
    w.editor.select_mate(1, 0, true);
    w.frame(vec![]);
    w.joint_field("Максимум", "X, °", "25");
    w.joint_field("Минимум", "Y, °", "-20");
    w.joint_field("Максимум", "Z, °", "70");
    w.save_frame("54-ball-edit", 100, size);
    tap(&mut w, "Применить");
    check(&w, [25., -20., 70.]);
    w.editor.select_mate(1, 0, false);
    w.editor.solid_action("drive");
    w.frame(vec![]);
    w.frame(vec![]);
    w.joint_field("Изменение", "Поворот X", "-10");
    w.joint_field("Изменение", "Поворот Y", "35");
    w.joint_field("Изменение", "Поворот Z", "-100");
    tap(&mut w, "Поворот Y");
    let out = w.frame(vec![]);
    w.click(pos2(
        w.visible(&out, "Пуск").x,
        w.visible(&out, "Выбранные оси одновременно").y,
    ));
    for _ in 0..5 {
        w.frame(vec![]);
    }
    let sample = w.editor.assembly.preview.as_deref().unwrap().parts[1]
        .spec
        .component
        .mates[0]
        .definition();
    let x = sample["Угол X"].as_f64().unwrap();
    let z = sample["Угол Z"].as_f64().unwrap();
    assert!(x < 25. && x > 15. && (10. * (25. - x) - (70. - z)).abs() < 1e-5);
    assert_eq!(sample["Угол Y"], -20.);
    check(&w, [25., -20., 70.]);
    w.save_frame("55-ball-drive", 100, size);
    tap(&mut w, "Применить");
    check(&w, [15., -20., -30.]);
    w.editor.go_home();
    w.frame(vec![]);
    w.save_frame("56-ball", 100, size);
    let bytes = w.editor.doc.bytes()?;
    w.editor.doc = File::restore(serde_json::from_slice(&bytes)?)?;
    check(&w, [15., -20., -30.]);
    if let Some(path) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&path).join("spherical.sldrcad"), bytes)?;
    }
    Ok(())
}

#[test]
fn placed_planar_axes_and_limits() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(1, 100, size);
    w.editor.load_planar_sample()?;
    w.capture = std::env::var_os("SKETCH_INPUT_CAPTURE").map(|_| Atlas::default());
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let tap = |w: &mut Workbench, title: &str| {
        let out = w.frame(vec![]);
        w.click(w.visible(&out, title));
    };
    tap(&mut w, "СБОРКА");
    tap(&mut w, "Соединение по месту");
    let r = w.editor.nav.scene_frame.unwrap().0;
    let proj = w.editor.scene_projection(r).unwrap();
    let at = |point| {
        let [x, y, _] = proj.point(point);
        r.min + vec2(x, y)
    };
    let center = at([0., 0., 30.]);
    w.click(center);
    w.click(at([-48., -35., 12.]));
    tap(&mut w, "Плоская пара");
    w.frame(vec![Event::PointerMoved(center)]);
    w.save_frame("57-plane-point", 100, size);
    w.click(center);
    let (_, _, origin) = w.editor.test_channel_handle(r, 0, 5.).unwrap();
    assert!(origin.distance(center) < 0.05);
    for (column, low, high) in [
        ("U, мм", "-30", "32"),
        ("V, мм", "-23", "18"),
        ("Угол, °", "-75", "85"),
    ] {
        w.joint_field("Минимум", column, low);
        w.joint_field("Максимум", column, high);
    }
    w.joint_field("Максимум", "V, мм", "-40");
    tap(&mut w, "Создать соединение");
    assert!(w.editor.placing());
    w.joint_field("Максимум", "V, мм", "18");
    let out = w.frame(vec![]);
    w.frame(vec![Event::PointerMoved(
        w.visible(&out, "Создать соединение"),
    )]);
    w.save_frame("58-plane-create", 100, size);
    tap(&mut w, "Создать соединение");
    let check = |w: &Workbench, values: [f64; 3]| {
        let d = &w.editor.doc;
        let m = &d.parts[1].spec.component.mates[0];
        let args = m.definition();
        assert_eq!(args["Вид"], "Плоская пара");
        for (j, key) in ["Ход U", "Ход V", "Угол поворота"].iter().enumerate() {
            assert!(
                (args[*key].as_f64().unwrap() - values[j]).abs() < 0.002,
                "{args}, expected {values:?}"
            );
        }
        let q = d.parts[1].spec.component.pose;
        let pivot = q.point([0., 0., 30.]);
        assert!(
            (pivot[0] - values[0]).abs() + (pivot[1] - values[1]).abs() + (pivot[2] - 30.).abs()
                < 0.002,
            "{pivot:?}"
        );
        assert!(d.parts[0].spec.component.pose == Default::default());
        let (s, c) = values[2].to_radians().sin_cos();
        assert!((q.frame()[0][0] - c).abs() + (q.frame()[0][1] - s).abs() < 1e-4);
        assert!(q.frame()[2][2] > 0.99999);
    };
    check(&w, [0.; 3]);
    w.drag_channel(0, 41., "59-plane-u");
    check(&w, [32., 0., 0.]);
    w.drag_channel(1, -28., "60-plane-v");
    check(&w, [32., -23., 0.]);
    w.drag_channel(2, 102., "61-plane-turn");
    check(&w, [32., -23., 85.]);
    w.editor.travel(false);
    check(&w, [32., -23., 0.]);
    w.editor.travel(true);
    check(&w, [32., -23., 85.]);
    assert_eq!(w.editor.doc.file_format(), "solidarcad.sketch/41");
    w.editor.doc = File::restore(serde_json::from_slice(&w.editor.doc.bytes()?)?)?;
    check(&w, [32., -23., 85.]);
    w.editor.select_mate(1, 0, true);
    w.frame(vec![]);
    w.joint_field("Максимум", "U, мм", "28");
    w.joint_field("Минимум", "V, мм", "-20");
    w.joint_field("Максимум", "Угол, °", "70");
    w.save_frame("62-plane-edit", 100, size);
    tap(&mut w, "Применить");
    check(&w, [28., -20., 70.]);
    w.editor.select_mate(1, 0, false);
    w.editor.solid_action("drive");
    w.frame(vec![]);
    w.frame(vec![]);
    w.joint_field("Изменение", "Ход U", "-18");
    w.joint_field("Изменение", "Ход V", "12");
    w.joint_field("Изменение", "Угол поворота", "-40");
    let out = w.frame(vec![]);
    w.click(pos2(
        w.visible(&out, "Пуск").x,
        w.visible(&out, "Выбранные оси одновременно").y,
    ));
    for _ in 0..5 {
        w.frame(vec![]);
    }
    let sample = w.editor.assembly.preview.as_deref().unwrap().parts[1]
        .spec
        .component
        .mates[0]
        .definition();
    let u = sample["Ход U"].as_f64().unwrap();
    let v = sample["Ход V"].as_f64().unwrap();
    let a = sample["Угол поворота"].as_f64().unwrap();
    let t = (28. - u) / 18.;
    assert!(
        t > 0. && t < 1. && (v + 20. - 12. * t).abs() < 1e-5 && (a - 70. + 40. * t).abs() < 1e-5
    );
    check(&w, [28., -20., 70.]);
    w.save_frame("63-plane-drive", 100, size);
    tap(&mut w, "Применить");
    check(&w, [10., -8., 30.]);
    w.editor.go_home();
    w.frame(vec![]);
    w.save_frame("64-plane", 100, size);
    let bytes = w.editor.doc.bytes()?;
    w.editor.doc = File::restore(serde_json::from_slice(&bytes)?)?;
    check(&w, [10., -8., 30.]);
    if let Some(path) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&path).join("planar.sldrcad"), bytes)?;
    }
    Ok(())
}

#[test]
fn multi_cut_checkboxes_preview_and_single_undo() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(3, 100, size);
    w.capture = Some(Atlas::default());
    w.editor.draft = None;
    w.editor.open_extrusion(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/stack-pull.sldrcad"
    ));
    let tap = |w: &mut Workbench, label: &str| {
        w.frame(vec![]);
        let out = w.frame(vec![]);
        let pos = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap_or_else(|| panic!("Нет элемента {label}"));
        w.click(pos);
    };
    tap(&mut w, "Все");
    w.frame(vec![]);
    let out = w.frame(vec![]);
    w.visible(&out, "Авто · Вырезать");
    w.visible(&out, "3 из 3");
    w.save_frame("68-cut-all", 100, size);
    tap(&mut w, "Тела для выреза");
    let out = w.frame(vec![]);
    w.visible(&out, "0 из 3");
    tap(&mut w, "Тела для выреза");
    tap(&mut w, "Средняя плита");
    let out = w.frame(vec![]);
    w.visible(&out, "2 из 3");
    w.save_frame("69-cut-skip", 100, size);
    assert!(
        w.editor
            .doc
            .parts
            .iter()
            .all(|p| p.spec.features.is_empty())
    );
    tap(&mut w, "Применить");
    w.frame(vec![]);
    w.save_frame("70-cut-done", 100, size);
    let bytes = w.editor.doc.bytes()?;
    for (i, p) in w.editor.doc.parts.iter().enumerate() {
        let expected = if i == 1 {
            240.
        } else {
            240. - 2. * std::f64::consts::PI * 2.2_f64.powi(2)
        };
        assert!((p.volume - expected).abs() < 0.0001, "{i} {}", p.volume);
    }
    if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&base).join("multi-cut.sldrcad"), &bytes)?;
    }
    w.editor.travel(false);
    assert!(
        w.editor
            .doc
            .parts
            .iter()
            .all(|p| p.spec.features.is_empty())
    );
    w.editor.travel(true);
    assert_eq!(w.editor.doc.bytes()?, bytes);
    Ok(())
}

#[test]
fn multi_join_checkboxes_preview_and_single_undo() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(3, 100, size);
    w.capture = Some(Atlas::default());
    w.editor.draft = None;
    w.editor.open_extrusion(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/stack-join.sldrcad"
    ));
    assert!(w.editor.pull.is_some(), "{}", w.editor.message);
    let tap = |w: &mut Workbench, label: &str| {
        w.frame(vec![]);
        let out = w.frame(vec![]);
        let pos = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap_or_else(|| panic!("Нет элемента {label}"));
        w.click(pos);
    };
    tap(&mut w, "Все");
    w.frame(vec![]);
    let out = w.frame(vec![]);
    w.visible(&out, "Авто · Присоединить");
    w.visible(&out, "3 из 3");
    w.save_frame("71-join-all", 100, size);
    tap(&mut w, "Тела для объединения");
    let out = w.frame(vec![]);
    w.visible(&out, "0 из 3");
    tap(&mut w, "Тела для объединения");
    tap(&mut w, "Средняя плита");
    let out = w.frame(vec![]);
    w.visible(&out, "2 из 3");
    w.save_frame("72-join-skip", 100, size);
    assert!(
        w.editor
            .doc
            .parts
            .iter()
            .all(|p| p.spec.features.is_empty())
    );
    tap(&mut w, "Применить");
    w.frame(vec![]);
    w.save_frame("73-join-done", 100, size);
    let bytes = w.editor.doc.bytes()?;
    assert_eq!(w.editor.doc.finished_parts().count(), 2);
    assert_eq!(w.editor.doc.selected, Some(2));
    assert!((w.editor.doc.parts[2].volume - 624.).abs() < 1e-6);
    assert!((w.editor.doc.parts[1].volume - 240.).abs() < 1e-6);
    assert_eq!(w.editor.doc.hidden, [0]);
    if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&base).join("multi-join.sldrcad"), &bytes)?;
    }
    w.editor.travel(false);
    assert!(
        w.editor
            .doc
            .parts
            .iter()
            .all(|p| p.spec.features.is_empty())
    );
    w.editor.travel(true);
    assert_eq!(w.editor.doc.bytes()?, bytes);
    w.editor.revise(2, 0, false)?;
    w.frame(vec![]);
    let out = w.frame(vec![]);
    w.visible(&out, "2 из 3");
    tap(&mut w, "Средняя плита");
    tap(&mut w, "Применить");
    assert_eq!(w.editor.doc.finished_parts().count(), 1);
    assert!((w.editor.doc.parts[2].volume - 848.).abs() < 1e-6);
    if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(
            Path::new(&base).join("multi-join-all.sldrcad"),
            w.editor.doc.bytes()?,
        )?;
    }
    Ok(())
}

#[test]
fn revolution_select_axis_drag_angle_and_apply() -> Result<()> {
    let size = [1800, 1080];
    let mut w = Workbench::new(3, 100, size);
    w.capture = Some(Atlas::default());
    w.editor.draft = None;
    w.editor.open_revolution(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/turn.sldrcad"
    ));
    assert!(w.editor.pull.is_some(), "{}",w.editor.message);
    let tap = |w: &mut Workbench, label: &str| {
        w.frame(vec![]);
        let out = w.frame(vec![]);
        w.click(w.visible(&out, label));
    };
    tap(&mut w, "Все");
    w.frame(vec![]);
    w.save_frame("74-revolve-axis", 100, size);
    let at = w.editor.pull.as_ref().unwrap().sample_axis().unwrap();
    w.click(at);
    w.frame(vec![]);
    let out = w.frame(vec![]);
    w.visible(&out, "Ребро эскиза 1");
    let at = w.editor.pull.as_ref().unwrap().handle_positions[0].unwrap();
    let button = |pos, pressed| Event::PointerButton {
        pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
    };
    w.frame(vec![Event::PointerMoved(at)]);
    w.frame(vec![button(at, true)]);
    let end = at + vec2(85., 0.);
    w.frame(vec![Event::PointerMoved(end)]);
    w.frame(vec![]);
    assert!(w.editor.pull.as_ref().unwrap().dragging());
    w.frame(vec![button(end, false)]);
    assert_ne!(w.editor.pull.as_ref().unwrap().spin_angle(), 90.);
    tap(&mut w, "270°");
    w.frame(vec![]);
    w.save_frame("75-revolve-angle", 100, size);
    assert_eq!(w.editor.pull.as_ref().unwrap().spin_angle().abs(), 270.);
    tap(&mut w, "Применить");
    w.frame(vec![]);
    w.save_frame("76-revolve-body", 100, size);
    assert_eq!(w.editor.doc.parts.len(), 1, "{}",w.editor.message);
    let bytes = w.editor.doc.bytes()?;
    if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(Path::new(&base).join("revolution.sldrcad"), &bytes)?;
    }
    w.editor.travel(false);
    assert!(w.editor.doc.parts.is_empty());
    w.editor.travel(true);
    assert_eq!(w.editor.doc.bytes()?,bytes);
    w.editor.begin_pull(Some((0,None)));
    w.frame(vec![]);
    assert_eq!(w.editor.pull.as_ref().unwrap().spin_angle().abs(),270.);
    Ok(())
}

#[test]
fn exchange_stl_from_viewport_to_solid() {
    let size = [1680, 1000];
    let mut w = Workbench::new(3, 100, size);
    w.editor = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
    w.editor.navigate(WorkspaceMode::Model);
    w.capture = Some(Atlas::default());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Пирамида.stl");
    let mut stl = String::from("solid pyramid\n");
    let vertices = ["0 0 0", "30 0 0", "0 30 0", "0 0 30"];
    for face in [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]] {
        stl.push_str("facet normal 0 0 0\nouter loop\n");
        for j in face {
            stl.push_str(&format!("vertex {}\n", vertices[j]));
        }
        stl.push_str("endloop\nendfacet\n");
    }
    stl.push_str("endsolid pyramid\n");
    std::fs::write(&path, stl).unwrap();
    w.editor.start_exchange("stl", Some(path), None);
    for (action, label) in [("Импортировать", "import-stl"), ("Преобразовать", "convert-stl")] {
        if action == "Преобразовать" {
            let out = w.frame(vec![]);
            w.click(w.visible(&out, "СОЗДАНИЕ"));
            let menu = w.frame(vec![]);
            w.click(w.visible(&menu, "STL в твёрдое тело…"));
        }
        for _ in 0..4 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        let pos = w.visible(&out, action);
        w.save_frame(label, 100, size);
        w.click(pos);
        for _ in 0..100 {
            if w.editor.exchange.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            w.frame(vec![]);
        }
        assert!(w.editor.exchange.is_none(), "{}", action);
        let out = w.frame(vec![]);
        if action == "Импортировать" {
            w.visible(&out, "Сетки STL");
            assert!(w.editor.doc.parts.is_empty());
            assert!(w.editor.texture.is_some());
        }
    }
    assert!(w.editor.doc.views.meshes.is_empty());
    assert_eq!(w.editor.doc.parts.len(), 1);
    w.save_frame("stl-solid", 100, size);
}

mod construction;
mod solid_modify;

// Use the actual history ribbon and context menu. A click on a feature must
// not roll back to that feature or accidentally launch the selected base.
#[test]
fn timeline_context_menu_edits_selected_step_and_replays_suffix() -> Result<()> {
    let mut w=Workbench::new(5,100,[1440,900]);
    w.editor.project.history=false;
    w.editor.doc=File::load(concat!(env!("CARGO_MANIFEST_DIR"),"/../../examples/face-demo.sldrcad"))?;
    w.editor.doc.selected=None;
    for _ in 0..3{w.frame(vec![]);}
    let n=w.editor.doc.build_range().1;
    let out=w.frame(vec![]);
    let count=w.visible(&out,&format!("{n} / {n}"));
    let pos=pos2(12.+34.*5.+18.+38.*1.5,count.y);
    let original=w.editor.doc.bytes()?;
    let id=w.editor.doc.parts[0].spec.features[0].id;
    w.frame(vec![Event::PointerMoved(pos)]);
    for pressed in [true,false]{
        w.frame(vec![Event::PointerButton{pos,button:PointerButton::Secondary,pressed,modifiers:Default::default()}]);
    }
    w.frame(vec![]);
    let menu=w.frame(vec![]);
    let edit=w.visible(&menu,"Редактировать…");
    assert_eq!(w.editor.doc.bytes()?,original);
    w.click(edit);
    let d=w.editor.draft.as_mut().expect("Ожидался эскиз на грани");
    assert_eq!(d.on_face.as_ref().unwrap().slot,0);
    d.spec.depth=7.;
    w.editor.commit();
    assert!(w.editor.draft.is_none(),"{}",w.editor.message);
    let p=&w.editor.doc.parts[0];
    assert_eq!(p.spec.features.len(),2);
    assert_eq!(p.spec.features[0].id,id);
    assert!((p.volume-40000.-565.*std::f64::consts::PI).abs()<0.001,"{}",p.volume);
    assert_eq!(w.editor.undo.len(),1);
    Ok(())
}

#[test]
fn timeline_mouse_repair_picks_face_and_applies_to_original_step() -> Result<()> {
    let size = [1440, 900];
    let mut w = Workbench::new(5, 100, size);
    w.capture = Some(Atlas::default());
    w.editor.doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/face-demo.sldrcad"
    ))?;
    let mut s = w.editor.doc.parts[0].spec.clone();
    let id = s.features[0].id;
    let volume = w.editor.doc.parts[0].volume;
    s.features[0].frame[3][2] += 123.;
    s.features[0].outer_support = false;
    s.features[0].reserve = None;
    w.editor.camera.yaw = 0.;
    w.editor.camera.tilt = 0.;
    let err = w.editor.replace_part(0, s).unwrap_err();
    assert!(w.editor.binding.is_some(), "{err}");
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let out = w.frame(vec![]);
    w.visible(&out, "Потеряна привязка");
    w.visible(&out, "Опорная грань");
    w.click(pos2(878., 450.));
    let out = w.frame(vec![]);
    w.visible(&out, "Выбрана грань");
    w.save_frame("timeline-face", 100, size);
    w.click(w.visible(&out, "Применить и перестроить"));
    assert!(w.editor.binding.is_none(), "{}", w.editor.message);
    let p = &w.editor.doc.parts[0];
    assert_eq!(p.spec.features[0].id, id);
    assert!((p.volume - volume).abs() < 0.001);
    Ok(())
}
