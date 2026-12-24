//! Paper units are millimetres. Font size is capital height, not the em square.
use super::*;

#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub(super) enum Lettering {
    A,
    #[default]
    B,
}
impl Lettering {
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::A => {
                include_bytes!("../../../../../assets/eskd/OpenGostTypeA-Regular-ostroke.ttf")
            }
            Self::B => {
                include_bytes!("../../../../../assets/eskd/OpenGostTypeB-Regular-ostroke.ttf")
            }
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::A => "OpenGostTypeA",
            Self::B => "OpenGostTypeB",
        }
    }
    pub fn family(self) -> FontFamily {
        FontFamily::Name(self.name().into())
    }
    pub fn face(self) -> &'static ttf_parser::Face<'static> {
        use std::sync::OnceLock;
        static FACES: [OnceLock<ttf_parser::Face<'static>>; 2] = [OnceLock::new(), OnceLock::new()];
        FACES[self as usize]
            .get_or_init(|| ttf_parser::Face::parse(self.bytes(), 0).expect("OpenGost"))
    }
    pub fn cap(self) -> f64 {
        self.face().capital_height().unwrap() as f64
    }
    pub fn em(self, h: f64) -> f64 {
        h * self.face().units_per_em() as f64 / self.cap()
    }
    pub fn width(self, s: &str, h: f64) -> f64 {
        let f = self.face();
        s.chars()
            .map(|ch| {
                f.glyph_index(ch)
                    .and_then(|id| f.glyph_hor_advance(id))
                    .map_or(h, |w| w as f64 * h / self.cap())
            })
            .sum()
    }
    pub fn svg(self) -> String {
        use base64::Engine;
        let data = base64::engine::general_purpose::STANDARD.encode(self.bytes());
        format!(
            r#"<style>@font-face{{font-family:{};src:url(data:font/ttf;base64,{data}) format('truetype')}}</style>"#,
            self.name()
        )
    }
    pub fn paint(
        self,
        painter: &Painter,
        center: Pos2,
        height: f32,
        text: &str,
        vertical: bool,
        reversed: bool,
        skew: f32,
        color: Color32,
    ) {
        let size = self.em(height as f64) as f32;
        let mut g = painter.layout_no_wrap(text.into(), FontId::new(size, self.family()), color);
        // Align the centre of the capital band with the paper coordinate.
        let baseline = self.face().ascender() as f32 * height / self.cap() as f32;
        let offset = vec2(g.size().x * 0.5, baseline - height * 0.5);
        if skew != 0. {
            // Shear about the middle of the cap band, just as in PDF and SVG.
            // The font atlas and cached galley remain untouched.
            for row in &mut std::sync::Arc::make_mut(&mut g).rows {
                let v = &mut row.visuals;
                for vertex in &mut v.mesh.vertices {
                    vertex.pos.x += skew * (offset.y - vertex.pos.y);
                }
                v.mesh_bounds = v.mesh.calc_bounds();
            }
        }
        let mut shape = epaint::TextShape::new(center - offset, g, color);
        if reversed {
            shape.pos = center + offset;
            shape.angle = std::f32::consts::PI;
        }
        if vertical {
            shape.pos = center - vec2(offset.y, -offset.x);
            shape.angle = -std::f32::consts::FRAC_PI_2;
        }
        painter.add(shape);
    }
}
pub(in crate::editor) fn install_fonts(fonts: &mut FontDefinitions) {
    for font in [Lettering::A, Lettering::B] {
        fonts.font_data.insert(
            font.name().into(),
            FontData::from_static(font.bytes()).into(),
        );
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        fallback.insert(0, font.name().into());
        fonts.families.insert(font.family(), fallback);
    }
}

pub(super) struct Pen {
    pub name: &'static str,
    pub width: f32,
    pattern: &'static [f32],
}
impl Pen {
    const fn new(name: &'static str, width: f32, pattern: &'static [f32]) -> Self {
        Self {
            name,
            width,
            pattern,
        }
    }
    pub fn dash(&self) -> String {
        self.pattern
            .iter()
            .map(f32::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    }
    pub fn paint(&self, p: &Painter, points: Vec<Pos2>, scale: f32, color: Color32) {
        let stroke = Stroke::new((self.width * scale).max(0.65), color);
        if self.pattern.is_empty() {
            p.add(Shape::line(points, stroke));
        } else if scale > 0. {
            let parts = |i: usize| {
                self.pattern
                    .iter()
                    .skip(i)
                    .step_by(2)
                    .map(|d| d * scale)
                    .collect::<Vec<_>>()
            };
            p.extend(Shape::dashed_line_with_offset(
                &points,
                stroke,
                &parts(0),
                &parts(1),
                0.,
            ));
        }
    }
}
// Existing sheet path numbers 0..3 retain their meanings.
pub(super) const PENS: [Pen; 9] = [
    Pen::new("Сплошная тонкая", 0.25, &[]),
    Pen::new("Сплошная основная", 0.6, &[]),
    Pen::new("Штриховая", 0.25, &[3., 1.5]),
    Pen::new("Штрихпунктирная", 0.25, &[8., 1.75, 0.5, 1.75]),
    Pen::new("Штрихпунктирная утолщённая", 0.45, &[6., 1.5, 0.5, 1.5]),
    Pen::new(
        "Штрихпунктирная с двумя точками",
        0.25,
        &[10., 1.5, 0.5, 1.5, 0.5, 1.5],
    ),
    Pen::new("Разомкнутая", 0.85, &[]),
    Pen::new("Волнистая", 0.25, &[]),
    Pen::new("Тонкая с изломами", 0.25, &[]),
];
pub(super) const PAINT_ORDER: [usize; 9] = [2, 3, 5, 0, 7, 8, 4, 1, 6];

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct PaperLine {
    pub a: Pt,
    pub b: Pt,
    pub pen: u8,
}
impl PaperLine {
    pub fn paths(self) -> Vec<Vec<Pt>> {
        let [x, y] = self.a;
        let dx = self.b[0] - x;
        let dy = self.b[1] - y;
        let len = dx.hypot(dy);
        let point = |u: f64, v: f64| [x + (dx * u - dy * v) / len, y + (dy * u + dx * v) / len];
        if self.pen == 6 && len > 18. {
            let end = (len / 3.).clamp(8., 16.);
            return vec![
                vec![self.a, point(end, 0.)],
                vec![point(len - end, 0.), self.b],
            ];
        }
        vec![match self.pen {
            7 if len > 0.1 => {
                let waves = (len / 9.).round().clamp(1., 120.) as usize;
                (0..=waves * 16)
                    .map(|i| {
                        point(
                            len * i as f64 / (16 * waves) as f64,
                            (std::f64::consts::TAU * i as f64 / 16.).sin() * 0.8,
                        )
                    })
                    .collect()
            }
            8 if len >= 6. => {
                let m = len / 2.;
                vec![
                    self.a,
                    point(m - 2., 0.),
                    point(m - 1., -2.),
                    point(m + 1., 2.),
                    point(m + 2., 0.),
                    self.b,
                ]
            }
            _ => vec![self.a, self.b],
        }]
    }
}
pub(super) fn choose_pen(ui: &mut Ui, current: &mut u8) {
    ComboBox::from_id_salt("paper-line")
        .selected_text(PENS.get(*current as usize).map_or("Тип линии", |p| p.name))
        .width(ui.available_width().min(235.))
        .show_ui(ui, |ui| {
            for (i, pen) in PENS.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(60., 18.), Sense::hover());
                    let line = PaperLine {
                        a: [0., 0.],
                        b: [30., 0.],
                        pen: i as u8,
                    };
                    for path in line.paths() {
                        pen.paint(
                            ui.painter(),
                            path.iter()
                                .map(|p| r.left_center() + vec2(p[0] as f32, p[1] as f32) * 2.)
                                .collect(),
                            2.,
                            ui.colors().ink,
                        );
                    }
                    ui.selectable_value(current, i as u8, pen.name);
                });
            }
        });
}
