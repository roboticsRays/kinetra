use super::*;
#[cfg(test)]
mod checks;
mod detail;
mod dimensions;
mod associative;
mod electrical;
mod finish;
mod interaction;
mod layout;
mod local;
mod marks;
mod placed;
use dimensions::{Dimension, Metric, Moved, Tag};
use section::Frame2;
mod style;
pub(super) use style::install_fonts;
use style::{Lettering, PAINT_ORDER, PENS, PaperLine};
mod section;
mod spec;
pub(super) use spec::Numbers;
pub(super) const CATEGORIES: [&str; 7] = [
    "Детали",
    "Сборочные единицы",
    "Стандартные изделия",
    "Прочие изделия",
    "Материалы",
    "Комплекты",
    "Комплексы",
];
use std::fmt::Write as _;
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Settings {
    #[serde(skip_serializing_if = "finish::Finish::standard")]
    finish: finish::Finish,
    placement: layout::Placement,
    diameters: bool,
    axes: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    details: Vec<detail::Detail>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cuts: Vec<placed::PlacedCut>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    local_cuts: Vec<local::LocalCut>,
    measurements: Vec<Dimension>,
    adjustments: Vec<Moved>,
    font: Lettering,
    lines: Vec<PaperLine>,
    marks: Vec<marks::Mark>,
    spec: bool,
    arduino: bool,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    circuit_layouts: electrical::Layouts,
    model: bool,
    cut: section::Cut,
    leaders: Vec<(String, Pt, Pt)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    linked_items: Vec<Option<u64>>,
    #[serde(skip_serializing_if="Vec::is_empty")]
    leader_anchors: Vec<associative::Leader>,
    all: bool,
    a4: bool,
    hidden: bool,
    dims: bool,
    scale: usize,
    name: String,
    pub(in crate::editor) code: String,
    author: String,
    check: String,
    material: String,
    org: String,
    pub(in crate::editor) note: String,
    date: String,
}
impl Settings {
    pub(super) fn references_output(&self, id: u64) -> bool {
        self.linked_items.contains(&Some(id))
    }
    pub(super) fn linked_positions(&self) -> bool {
        !self.linked_items.is_empty()
    }
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            finish: Default::default(),
            placement: Default::default(),
            diameters: true,
            axes: true,
            details: vec![],
            cuts: vec![],
            local_cuts: vec![],
            measurements: vec![],
            adjustments: vec![],
            font: Lettering::default(),
            lines: vec![],
            marks: vec![],
            spec: false,
            arduino: true,
            circuit_layouts: Default::default(),
            model: true,
            cut: Default::default(),
            leaders: vec![],
            linked_items: vec![],
            leader_anchors: vec![],
            all: true,
            a4: false,
            hidden: true,
            dims: true,
            scale: 0,
            name: String::new(),
            code: String::new(),
            author: String::new(),
            check: String::new(),
            material: String::new(),
            org: String::new(),
            note: String::new(),
            date: String::new(),
        }
    }
}
#[derive(Default)]
pub(super) struct WindowState {
    path: String,
    page: usize,
    cache: Option<(Settings, Option<usize>, Sheet)>,
    edit: interaction::Edit,
    circuit_edit: electrical::Edit,
    projections: layout::Projections,
    error: Option<String>,
    zoom: f32,
}
impl WindowState {
    fn current(&self) -> Option<&Sheet> {
        let first = &self.cache.as_ref()?.2;
        Some(
            self.page
                .checked_sub(1)
                .and_then(|i| first.more.get(i))
                .unwrap_or(first),
        )
    }
    fn circuit_tools(&mut self) -> Option<(&mut electrical::Edit, &electrical::Diagram)> {
        let first = &self.cache.as_ref()?.2;
        let s = self
            .page
            .checked_sub(1)
            .and_then(|i| first.more.get(i))
            .unwrap_or(first);
        Some((&mut self.circuit_edit, s.diagram.as_deref()?))
    }
    fn electrical(&self) -> bool {
        self.current().is_some_and(|s| s.circuit.is_some())
    }
    pub(super) fn zoom(&self) -> f32 {
        self.zoom.max(1.)
    }
    pub(super) fn scale_view(&mut self, f: f32) {
        self.zoom = (self.zoom() * f).clamp(1., 5.);
    }
    pub(super) fn invalidate(&mut self) {
        self.circuit_edit.cancel_drag();
        self.cache = None;
        self.error = None;
    }
}
const SCALES: [(&str, f64); 16] = [
    ("Авто", 0.),
    ("5:1", 5.),
    ("4:1", 4.),
    ("2,5:1", 2.5),
    ("2:1", 2.),
    ("1:1", 1.),
    ("1:2", 0.5),
    ("1:2,5", 0.4),
    ("1:4", 0.25),
    ("1:5", 0.2),
    ("1:10", 0.1),
    ("1:15", 1. / 15.),
    ("1:20", 0.05),
    ("1:25", 0.04),
    ("1:40", 0.025),
    ("1:50", 0.02),
];
struct Sheet {
    art: finish::Artwork,
    snaps: Vec<(usize, Pt)>,
    rounds: Vec<(usize, Pt, f64)>,
    labels: Vec<dimensions::LabelHit>,
    font: Lettering,
    frame: Option<section::Frame2>,
    circuit: Option<String>,
    diagram: Option<Box<electrical::Diagram>>,
    more: Vec<Sheet>,
    w: f64,
    h: f64,
    paths: Vec<(u8, Vec<Pt>)>,
    texts: Vec<(Pt, f64, String, bool)>,
    issues: usize,
}
fn fmt(x: f64) -> String {
    format!("{x:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}
fn escape(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
impl Sheet {
    fn blank() -> Self {
        Self {
            art: Default::default(),
            snaps: vec![],
            rounds: vec![],
            labels: vec![],
            font: Lettering::default(),
            w: 210.,
            h: 297.,
            issues: 0,
            frame: None,
            circuit: None,
            diagram: None,
            more: vec![],
            paths: vec![],
            texts: vec![],
        }
    }
    fn line(&mut self, k: u8, x: f64, y: f64, u: f64, v: f64) {
        self.paths.push((k, vec![[x, y], [u, v]]));
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.paths.push((
            1,
            vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]],
        ));
    }
    fn text(&mut self, x: f64, y: f64, size: f64, s: &str) {
        self.texts.push(([x, y], size, s.into(), false));
    }
    fn cell(&mut self, x: f64, y: f64, w: f64, h: f64, s: &str) {
        self.text(x, y, h.min(w / self.font.width(s, 1.).max(0.01)), s);
    }
    fn paper(&self) -> &'static str {
        match self.w as u32 {
            210 => "А4",
            420 => "А3",
            594 => "А2",
            841 => "А1",
            _ => "А0",
        }
    }
    fn stamp(
        &mut self,
        c: &Settings,
        name: &str,
        code: &str,
        scale: &str,
        index: usize,
        total: usize,
    ) {
        let x = self.w - 190.;
        let y = self.h - 60.;
        self.rect(20., 5., self.w - 25., self.h - 10.);
        self.rect(x, y, 185., 55.);
        for (u, y0, y1) in [
            (7., 0., 25.),
            (17., 0., 55.),
            (40., 0., 55.),
            (55., 0., 55.),
            (65., 0., 55.),
            (135., 15., 55.),
            (150., 15., 35.),
            (167., 15., 35.),
            (155., 35., 40.),
        ] {
            self.line(1, x + u, y + y0, x + u, y + y1)
        }
        for i in 1..11 {
            self.line(
                if i == 5 { 1 } else { 0 },
                x,
                y + 5. * i as f64,
                x + 65.,
                y + 5. * i as f64,
            );
        }
        for (u, h, v) in [
            (65., 15., 185.),
            (65., 40., 185.),
            (135., 20., 185.),
            (135., 35., 185.),
        ] {
            self.line(1, x + u, y + h, x + v, y + h)
        }
        for u in [140., 145.] {
            self.line(0, x + u, y + 20., x + u, y + 35.)
        }
        for (u, w, t) in [
            (3.5, 7., "Изм."),
            (12., 10., "Лист"),
            (28.5, 23., "№ докум."),
            (47.5, 15., "Подп."),
            (60., 10., "Дата"),
        ] {
            self.cell(x + u, y + 22.5, w - 0.7, 2.5, t);
        }
        for (i, t) in ["Разраб.", "Пров.", "Т. контр.", "", "Н. контр.", "Утв."]
            .iter()
            .enumerate()
        {
            self.cell(x + 8.5, y + 27.5 + i as f64 * 5., 16., 2.5, t)
        }
        self.cell(x + 28.5, y + 27.5, 22., 2.5, &c.author);
        self.cell(x + 28.5, y + 32.5, 22., 2.5, &c.check);
        self.cell(x + 60., y + 27.5, 9., 2.5, &c.date);
        self.cell(x + 125., y + 7.5, 115., 7., code);
        if self.circuit.is_some() {
            self.cell(x + 100., y + 21., 66., 5., name);
            self.cell(x + 100., y + 29., 66., 3.5, "Схема электрическая");
            self.cell(x + 100., y + 35., 66., 3.5, "принципиальная");
        } else {
            let assembly = self.art.finish.assembly.unwrap_or(c.all);
            self.cell(
                x + 100.,
                y + if assembly { 23. } else { 27.5 },
                66.,
                7.,
                name,
            );
            if assembly {
                self.text(x + 100., y + 33., 3.5, "Сборочный чертеж")
            } else {
                self.cell(x + 100., y + 47.5, 66., 5., &c.material)
            }
        }
        for (u, t) in [(142.5, "Лит."), (158.5, "Масса"), (176., "Масштаб")] {
            self.cell(x + u, y + 17.5, 17., 2.5, t)
        }
        self.cell(x + 176., y + 27.5, 16., 5., scale);
        let page = if total > 1 {
            format!("Лист {index}")
        } else {
            "Лист".into()
        };
        self.cell(x + 145., y + 37.5, 18., 2.5, &page);
        self.cell(x + 170., y + 37.5, 27., 2.5, &format!("Листов {total}"));
        self.cell(
            x + 160.,
            y + 47.5,
            47.,
            if self.frame.is_some() { 5. } else { 3.5 },
            &c.org,
        );
        self.text(
            self.w - 20.,
            self.h - 2.5,
            2.5,
            &format!("Формат {}", self.paper()),
        );
        if self.circuit.is_none() {
            self.cell(x + 92., y - 8., 182., 3.5, &c.note);
        }
    }
    #[cfg(test)]
    fn build(d: &Document, c: &Settings) -> Result<Self> {
        Self::compose(d, c, &mut layout::Projections::default(), 1)
    }
    fn packet(
        d: &Document,
        c: &Settings,
        cache: &mut layout::Projections,
        program: &firmware::Program,
    ) -> Result<Self> {
        if c.spec {
            return spec::create(d, c);
        }
        let circuits = if c.arduino {
            program.circuits()?
        } else {
            vec![]
        };
        let model = c.model && !d.parts.is_empty();
        let total = usize::from(model) + circuits.len();
        let mut pages = Vec::with_capacity(total);
        if model {
            pages.push(Self::compose(d, c, cache, total)?);
        }
        for (ordinal, (name, scene)) in circuits.into_iter().enumerate() {
            pages.push(electrical::create(
                &scene,
                &name,
                c,
                ordinal,
                pages.len() + 1,
                total,
            )?);
        }
        let mut pages = pages.into_iter();
        let mut sheet = pages.next().ok_or(
            "Нет листов. Выберите модель или добавьте схему в разделе «Программирование».",
        )?;
        sheet.more = pages.collect();
        Ok(sheet)
    }
    // Concentric rims share the longest pair of centre lines.
    fn center_marks(&mut self, circles: impl Iterator<Item = (Pt, f64)>) {
        let mut centers: Vec<(Pt, f64)> = Vec::new();
        for (center, radius) in circles {
            if let Some((_, r)) = centers
                .iter_mut()
                .find(|(p, _)| dimensions::distance(*p, center) < 0.01)
            {
                *r = r.max(radius);
            } else {
                centers.push((center, radius));
            }
        }
        for ([x, y], r) in centers {
            let a = r + 2.;
            let style = if r < 6. { 0 } else { 3 };
            for end in [-a, a] {
                self.line(style, x, y, x + end, y);
                self.line(style, x, y, x, y + end);
            }
        }
    }
    fn compose(
        d: &Document,
        c: &Settings,
        cache: &mut layout::Projections,
        total: usize,
    ) -> Result<Self> {
        if c.spec {
            return spec::create(d, c);
        }
        let mut views = cache.get(d, c)?;
        let (w, h) = if c.a4 { (210., 297.) } else { (420., 297.) };
        let (frame, scale) = layout::arrange(&views, c, w, h)?;
        let mut sheet = Self {
            w,
            h,
            font: c.font,
            frame: Some(frame),
            ..Self::blank()
        };
        sheet.art.finish = c.finish;
        let mut visible = d
            .parts
            .iter()
            .enumerate()
            .filter(|(i, _)| !d.hidden.contains(i));
        let comp = if c.all {
            visible.next().map(|(_, p)| &p.spec.component)
        } else {
            d.selected.map(|i| &d.parts[i].spec.component)
        };
        let assembly = c
            .finish
            .assembly
            .unwrap_or(c.all && visible.next().is_some());
        let name = if !c.name.is_empty() {
            &c.name
        } else if assembly {
            "Сборочная единица"
        } else {
            comp.map_or("", |p| p.name.as_str())
        };
        let code = if !c.code.is_empty() {
            &c.code
        } else if assembly {
            ""
        } else {
            comp.map_or("", |p| p.code.as_str())
        };
        sheet.art.finish.assembly = Some(assembly);
        sheet.stamp(c, name, code, scale, 1, total);
        sheet.registers(code);
        let s=frame.s;
        if c.local_cuts.iter().any(|local| local.view>=3){return Err("Неизвестный вид местного разреза.".into());}
        sheet.cutting(d, c, frame, &mut views)?;
        for (i, view) in views.iter().enumerate() {
            if !frame.visible[i] {
                continue;
            }
            sheet.issues += view.uncertain;
            let start = sheet.paths.len();
            for &(q, radius) in &view.circles {
                sheet.rounds.push((i, q, radius));
                sheet.snaps.push((i, q));
                for (u, v) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                    sheet
                        .snaps
                        .push((i, [q[0] + u * radius, q[1] + v * radius]));
                }
            }
            if c.axes {
                sheet.center_marks(
                    view.circles
                        .iter()
                        .map(|&(q, r)| (frame.point(i, q), r * s)),
                );
            }
            for (hidden, pts) in &view.paths {
                if *hidden && !c.hidden || pts.is_empty() {
                    continue;
                }
                let a = pts[0];
                let b = pts[pts.len() - 1];
                sheet.snaps.extend([(i, a), (i, b)]);
                if pts.len() == 2 {
                    sheet
                        .snaps
                        .push((i, [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.]));
                }
                sheet.paths.push((
                    if *hidden { 2 } else { 1 },
                    pts.iter().map(|&q| frame.point(i, q)).collect(),
                ));
            }
            sheet.local_sections(d,c,frame,i,start,&mut cache.cuts)?;
            sheet.art.views[i] = start..sheet.paths.len();
        }
        if c.axes {
            sheet.projected_axes(frame, &c.cut, &views);
        }
        let annotations_start = sheet.paths.len();
        for line in &c.lines {
            if line.pen as usize >= PENS.len() {
                return Err("Неизвестный тип линии".into());
            }
            if dimensions::distance(line.a, line.b) < 0.001 {
                return Err("Задайте разные концы линии".into());
            }
            for path in line.paths() {
                sheet.paths.push((line.pen, path));
            }
        }
        sheet.placed_cuts(d, c, frame, &mut cache.cuts)?;
        {
            for (i,(label, point, [du,dv])) in c.leaders.iter().enumerate() {
                let anchor=c.leader_anchors.get(i).copied().unwrap_or_default();
                if anchor.view>=3+c.cuts.len(){return Err("Неизвестный вид выноски".into());}
                let Some(f)=sheet.frame_for(frame,anchor.view) else {continue;};
                if !anchor.visible(d,c){
                    return Err(format!("Выноска «{label}» потеряла опору. Верните деталь на вид или укажите точку заново.").into());
                }
                let [[l,t],[r,bottom]]=f.bounds(anchor.view);
                let [a,b]=f.point(anchor.view,*point);
                let (u, v) = (a + du, b + dv);
                let sign = if *du < 0. { -1. } else { 1. };
                let end = u + sign * 15.;
                if a < l-1e-5
                    || a > r+1e-5
                    || b < t-1e-5
                    || b > bottom+1e-5
                    || u.min(end) < 21.
                    || u.max(end) > w - 6.
                    || v < 12.
                    || v > h - 65.
                {
                    return Err(format!(
                        "Выноска «{label}» вне вида или рамки. Измените координаты."
                    )
                    .into());
                }
                sheet.line(0, a, b, u, v);
                sheet.line(0, u, v, end, v);
                for j in -2..=2 {
                    let h = j as f64 * 0.18;
                    let span = (0.2 - h * h).sqrt();
                    sheet.line(0, a - span, b + h, a + span, b + h);
                }
                sheet.cell((u + end) / 2., v - 4., 14., 5., label);
            }
        }
        sheet.details(c, frame)?;
        sheet.annotations(c, frame)?;
        sheet.dimensions(d, c, frame, &views, annotations_start)?;
        if sheet.paths.iter().flat_map(|p| &p.1).any(|p| {
            !p[0].is_finite() || !p[1].is_finite() || p[0] < 0. || p[1] < 0. || p[0] > w || p[1] > h
        }) {
            return Err("Выход за край листа".into());
        }
        Ok(sheet)
    }
    fn svg(&self) -> String {
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="0 0 {} {}"><rect width="100%" height="100%" fill="white"/>"#,
            self.w, self.h, self.w, self.h
        );
        svg.push_str(&self.font.svg());
        for k in PAINT_ORDER {
            let pen = &PENS[k];
            let _ = write!(
                svg,
                r#"<g fill="none" stroke="black" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round" stroke-dasharray="{}">"#,
                pen.width,
                if pen.dash().is_empty() {
                    "none".to_owned()
                } else {
                    pen.dash()
                }
            );
            for (index, (_, p)) in self
                .paths
                .iter()
                .enumerate()
                .filter(|(_, v)| v.0 as usize == k)
            {
                svg.push_str(if self.blue_line(index) {
                    "<polyline stroke=\"#006494\" points=\""
                } else {
                    "<polyline points=\""
                });
                for [x, y] in p {
                    let _ = write!(svg, "{x:.4},{y:.4} ");
                }
                svg.push_str("\"/>");
            }
            svg.push_str("</g>");
        }
        for tri in &self.art.arrows {
            let [[x, y], [u, v], [a, b]] = *tri;
            let _ = write!(
                svg,
                r#"<polygon fill="black" points="{x:.4},{y:.4} {u:.4},{v:.4} {a:.4},{b:.4}"/>"#
            );
        }
        let skew = if self.skew() > 0. { " skewX(-15)" } else { "" };
        for (index, ([x, y], size, s, rot)) in self.texts.iter().enumerate() {
            let _ = write!(
                svg,
                r#"<text transform="translate({x} {y}) rotate({}){skew}" y="{}" text-anchor="middle" font-family="{}" font-kerning="none" font-size="{}" xml:space="preserve">{}</text>"#,
                if *rot {
                    -90
                } else if self.art.reversed == Some(index) {
                    180
                } else {
                    0
                },
                size / 2.,
                self.font.name(),
                self.font.em(*size),
                escape(s)
            );
        }
        svg.push_str("</svg>");
        svg
    }
    fn export(&self, path: &str) -> Result<()> {
        let path = std::path::Path::new(path.trim());
        if !self.more.is_empty() && path.extension().and_then(|x| x.to_str()) != Some("pdf") {
            return Err("Для нескольких листов укажите .pdf".into());
        }
        let data = match path.extension().and_then(|v| v.to_str()) {
            Some("html") => format!(
                "<!doctype html><meta charset=utf-8><title>Кинетра</title><style>@page{{size:{}mm {}mm;margin:0}}body{{margin:0}}svg{{display:block}}</style>{}",
                self.w,
                self.h,
                self.svg()
            ),
            Some("svg") => self.svg(),
            Some("pdf") => return project::write_file(path, &self.pdf()?, false),
            _ => return Err("Укажите .pdf, .svg или .html".into()),
        };
        project::write_file(path, data.as_bytes(), false)
    }
    fn preview(&self, ui: &mut Ui, zoom: f32, editing: Option<usize>) -> Response {
        let scale = (ui.available_width() / self.w as f32) * zoom;
        let (rect, response) = ui.allocate_exact_size(
            vec2(self.w as f32, self.h as f32) * scale,
            if self.frame.is_some() || self.diagram.is_some() {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        let p = ui.painter();
        p.rect_filled(
            rect.translate(vec2(1.5, 2.5)).expand(1.),
            1.,
            Color32::from_black_alpha(20),
        );
        p.rect_stroke(
            rect,
            0.,
            Stroke::new(1., Color32::from_gray(169)),
            StrokeKind::Outside,
        );
        let replaced = editing.and_then(|i| self.art.cuts.iter().find(|h| h.index == i));
        self.paint_except(ui, rect, replaced);
        response
    }
    fn paint_arrows(&self, p: &Painter, rect: Rect, scale: f32, color: Color32) {
        self.paint_arrow_range(p, rect, scale, color, None);
    }
    fn paint_arrow_range(&self, p: &Painter, rect: Rect, scale: f32, color: Color32, replaced: Option<&placed::Hit>) {
        for (i, tri) in self.art.arrows.iter().enumerate() {
            if replaced.is_some_and(|h| h.arrows.contains(&i)) { continue; }
            let points = tri.map(|[x, y]| rect.min + vec2(x as f32, y as f32) * scale);
            p.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
        }
    }
    fn paint_paper(&self, ui: &Ui, rect: Rect) {
        self.paint_except(ui, rect, None);
    }
    // While dragging a vertex the live preview replaces only this cut.
    // Neighbouring dimensions, projections and the drawing itself stay intact.
    fn paint_except(&self, ui: &Ui, rect: Rect, replaced: Option<&placed::Hit>) {
        // This is a display preference. The sheet geometry, SVG and PDF
        // all retain the document's original pens and white paper.
        let night = ui.colors().dark && !white_paper(ui.ctx());
        let ink = if night { ui.colors().ink } else { Color32::BLACK };
        let paper = if night { Color32::from_rgb(26, 37, 53) } else { Color32::WHITE };
        let scale = rect.width() / self.w as f32;
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0., paper);
        let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * scale;
        for k in PAINT_ORDER {
            for (index, (_, line)) in self
                .paths
                .iter()
                .enumerate()
                .filter(|(_, v)| v.0 as usize == k)
            {
                if replaced.is_some_and(|h| (h.paths.start..h.end_paths).contains(&index)) { continue; }
                let pen = if index < self.art.frame_end {
                    if night { ui.colors().accent } else { finish::FRAME_INK }
                } else if self.art.hatch.contains(&index) || (k==0 && self.art.locals.iter().any(|h|h.hatch.contains(&index))) {
                    if night { ui.colors().muted } else { Color32::from_gray(104) }
                } else if k == 3 {
                    if night { Color32::from_rgb(170, 192, 220) } else { Color32::from_gray(78) }
                } else {
                    ink
                };
                PENS[k].paint(&p, line.iter().copied().map(pos).collect(), scale, pen);
            }
        }
        self.paint_arrow_range(&p, rect, scale, ink, replaced);
        for (index, (point, h, text, vertical)) in self.texts.iter().enumerate() {
            if replaced.is_some_and(|cut| cut.texts.contains(&index)) { continue; }
            self.font.paint(
                &p,
                pos(*point),
                *h as f32 * scale,
                text,
                *vertical,
                self.art.reversed == Some(index),
                self.skew() as f32,
                ink,
            );
        }
    }
}

fn white_paper(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(Id::new("eskd-white-paper")).unwrap_or(false))
}

pub(super) fn batch(input: &str, path: &str, spec: bool) -> Result<()> {
    let (mut doc, program) = if let Some((project, target)) = folder::resolve_project(input)? {
        (
            File::load(&target)?,
            firmware::Program::from_project(&project.root)?,
        )
    } else {
        (File::load(input)?, firmware::Program::default())
    };
    doc.drawing.spec = spec;
    let sheet = Sheet::packet(
        &doc,
        &doc.drawing,
        &mut layout::Projections::default(),
        &program,
    )?;
    sheet.export(path)
}
impl Editor {
    fn drawing_path(&self, spec: bool) -> String {
        if spec {
            self.output_path(" - Спецификация.pdf", "Спецификация.pdf")
        } else {
            self.output_path(".pdf", "Чертеж.pdf")
        }
    }
    pub(crate) fn open_drawing(&mut self, path: &str) {
        match self.load_workspace(path, path) {
            Ok(()) => self.navigate(WorkspaceMode::Drawing),
            Err(e) => self.message = e.to_string(),
        }
    }
    pub(super) fn create_drawing(&mut self) {
        let mut doc = self.doc.clone();
        if doc.drawing.spec {
            self.sheet.path.clear();
        }
        doc.drawing.spec = false;
        if doc.drawing.name.is_empty() {
            doc.drawing.name = stem(&self.path).into();
        }
        if doc.drawing != self.doc.drawing {
            self.change(doc);
        }
        self.navigate(WorkspaceMode::Drawing);
    }
    pub(super) fn prepare_sheet(&mut self) {
        if self.sheet.path.is_empty() {
            self.sheet.path = self.drawing_path(self.doc.drawing.spec);
        }
        self.sheet.invalidate();
        match Sheet::packet(
            &self.doc,
            &self.doc.drawing,
            &mut self.sheet.projections,
            &self.code,
        ) {
            Ok(sheet) => {
                self.sheet.page = if self.doc.drawing.spec {
                    0
                } else {
                    self.sheet.page.min(sheet.more.len())
                };
                self.message = if sheet.issues > 0 {
                    format!(
                        "Проверьте видимость рёбер и размещение размеров · {}",
                        sheet.issues
                    )
                } else if self.doc.drawing.spec {
                    format!("Сформировано листов · {}", sheet.more.len() + 1)
                } else {
                    String::new()
                };
                self.sheet.cache = Some((self.doc.drawing.clone(), self.doc.selected, sheet));
            }
            Err(e) => {
                self.message = e.to_string();
                self.sheet.error = Some(self.message.clone());
            }
        }
    }
    fn sheet_export(&mut self) {
        if let Some((_, _, s)) = &self.sheet.cache {
            self.message = match s.export(&self.sheet.path) {
                Ok(()) if !s.more.is_empty() => format!("Сохранено листов · {}", s.more.len() + 1),
                Ok(()) => "Лист сохранён".into(),
                Err(e) => e.to_string(),
            };
        }
    }
    fn drawing_properties(&mut self, ui: &mut Ui) {
        let mut c = self.doc.drawing.clone();
        let electrical = self.sheet.electrical();
        title(ui, "Свойства");
        if ui.colors().dark {
            let mut white = white_paper(ui.ctx());
            if ui.checkbox(&mut white, "Белая бумага")
                .on_hover_text("Только на экране. Для печати и экспорта фон всегда белый.")
                .changed()
            {
                ui.ctx().data_mut(|d| d.insert_temp(Id::new("eskd-white-paper"), white));
            }
        }
        ui.spacing_mut().text_edit_width = 115.;
        if !c.spec && !electrical {
            self.sheet
                .edit
                .side(ui, &mut c, self.sheet.cache.as_ref().map(|(_, _, s)| s));
            ui.separator();
        }
        ui.horizontal(|ui| {
            ui.label("ГОСТ 2.304");
            ui.selectable_value(&mut c.font, Lettering::A, "Тип А");
            ui.selectable_value(&mut c.font, Lettering::B, "Тип Б");
        });
        if !c.spec && !electrical {
            heading(ui, "ПАРАМЕТРЫ ЛИСТА");
        } else if electrical {
            heading(ui, "СХЕМА Э3");
            let sheet = self.sheet.current().unwrap();
            let name = sheet.circuit.as_deref().unwrap();
            ui.label(format!("{name} · {}", sheet.paper()));

            if let Some(tab) = self.code.circuit_tab(name)
                && ui.button("Редактировать схему").clicked()
            {
                self.code.select_circuit(tab);
                self.navigate(WorkspaceMode::Code);
            }
            ui.separator();
            heading(ui, "РАССТАНОВКА");
            if let Some((edit, d)) = self.sheet.circuit_tools() {
                edit.panel(ui, d, &mut c);
            }
        } else {
            ui.small("Все компоненты проекта, включая скрытые. Раздел, формат и зону задайте в «Компонентах». Для комплекта листов выберите PDF.");
        }

        if !c.spec && !electrical {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut c.all, true, "Видимые тела");
                ui.selectable_value(&mut c.all, false, "Выбранное тело");
                ui.end_row();
                ui.selectable_value(&mut c.a4, false, "А3");
                ui.selectable_value(&mut c.a4, true, "А4");
                ComboBox::from_id_salt("drawing_scale")
                    .selected_text(SCALES[c.scale.min(SCALES.len() - 1)].0)
                    .show_ui(ui, |ui| {
                        for (i, (s, _)) in SCALES.iter().enumerate() {
                            ui.selectable_value(&mut c.scale, i, *s);
                        }
                    });
                ui.checkbox(&mut c.hidden, "Скрытые линии");
                ui.checkbox(&mut c.axes, "Оси");
                ui.checkbox(&mut c.dims, "Габариты");
                ui.checkbox(&mut c.diameters, "Диаметры");
            });
        }
        if !c.spec && !electrical {
            ui.collapsing("Оформление листа", |ui| {
                c.finish.panel(ui);
                ui.checkbox(&mut self.sheet.edit.hide_bounds, "Скрыть границы видов");
            });
        }
        CollapsingHeader::new("Основная надпись")
            .default_open(true)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    for (name, v) in [
                        ("Обозначение", &mut c.code),
                        ("Наименование", &mut c.name),
                        ("Организация", &mut c.org),
                        ("Материал", &mut c.material),
                        ("Разработал", &mut c.author),
                        ("Проверил", &mut c.check),
                        ("Дата", &mut c.date),
                        ("Примечание", &mut c.note),
                    ] {
                        if electrical && matches!(name, "Материал" | "Наименование" | "Примечание")
                        {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            ui.add_sized([105., 26.], Label::new(name));
                            ui.add(TextEdit::singleline(v).desired_width(106.).char_limit(90));
                        });
                    }
                });
            });
        if !c.spec && !electrical {
            if !c.details.is_empty() {
                ui.collapsing("Выносные элементы", |ui| {
                    let mut remove = None;
                    for (i, d) in c.details.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            d.panel(ui);
                            if ui.button("Удалить элемент").clicked() {
                                remove = Some(i);
                            }
                            ui.separator();
                        });
                    }
                    if let Some(i) = remove {
                        c.details.remove(i);
                        self.sheet.edit.reset();
                    }
                });
            }
            marks::panel(&mut c, ui);
            ui.collapsing("Выноски", |ui| {
                ui.small("Укажите точку на виде или разрезе. Сдвиг полки задаётся в миллиметрах листа.");
                if ui.button("+ Указать на листе").clicked(){self.sheet.edit.leader(None);}
                let names:Vec<_>=(0..3+c.cuts.len()).map(|i|c.view_name(i)).collect();
                let mut remove = None;
                for (i, (text, p, d)) in c.leaders.iter_mut().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("×").clicked() {
                            remove = Some(i)
                        }
                        if ui
                            .add(TextEdit::singleline(text).desired_width(65.).char_limit(14))
                            .changed()
                            && let Some(id) = c.linked_items.get_mut(i)
                        {
                            *id = None;
                        }
                        let a=c.leader_anchors.get(i).copied().unwrap_or_default();
                        if ui.small_button(names.get(a.view).map(String::as_str).unwrap_or("?")).on_hover_text("Указать точку заново на виде или разрезе").clicked(){
                            self.sheet.edit.leader(Some(i));
                        }
                        let previous=*p;
                        coords(ui, p, ["U", "V"]);
                        if previous!=*p && let Some(entry)=c.leader_anchors.get_mut(i){
                            entry.clear();
                        }
                        coords(ui, d, ["ΔX", "ΔY"]);
                    });
                }
                if let Some(k) = remove {
                    c.remove_leader(k);
                }
                if ui.button("+ Выноска").clicked() {
                    let i = self.doc.selected.unwrap_or_default();
                    let point = self
                        .doc
                        .parts
                        .get(i)
                        .map(|p| {
                            std::array::from_fn(|j| {
                                let [a, b] = p.bounds(j);
                                (a + b) * 0.5
                            })
                        })
                        .unwrap_or_default();
                    match spec::position(&self.doc, &c, i) {
                        Ok(number) => {
                            c.linked_items.resize(c.leaders.len(), None);
                            c.linked_items.push(Some(self.doc.parts[i].spec.model_id));
                            c.leaders.push((number, point, [25., -20.]));
                        }
                        Err(e) => self.message = e.to_string(),
                    }
                }
            });
        }
        if c.spec != self.doc.drawing.spec {
            self.sheet.path = self.drawing_path(c.spec);
        }
        if c != self.doc.drawing {
            // Validate depth and the edited boundary before changing the document.
            // A rejected value must leave both the old view and controls available.
            if (c.local_cuts != self.doc.drawing.local_cuts || (!c.local_cuts.is_empty() && c.cut!=self.doc.drawing.cut))
                && let Err(e)=Sheet::compose(&self.doc,&c,&mut self.sheet.projections,1) {
                self.message=e.to_string();
                self.sheet.edit.local_warning(self.message.clone());
                return;
            }
            let mut doc = self.doc.clone();
            doc.drawing = c;
            self.change(doc);
            self.sheet.invalidate();
        }
    }
    fn sheet_tools(&mut self, ui: &mut Ui) {
        let mut c = self.doc.drawing.clone();
        let mut rebuild = false;
        ui.horizontal(|ui| {
            if !self.sheet.electrical() {
                bank(ui, "ВИДЫ", |ui| {
                    if tool(ui, "LayoutTemplate", "Автосборка", false)
                        .on_hover_text(
                            "Вписать три вида, вернуть габариты, диаметры и автоматические отступы",
                        )
                        .clicked()
                    {
                        c.spec = false;
                        c.placement = Default::default();
                        c.scale = 0;
                        c.dims = true;
                        c.diameters = true;
                        c.adjustments.clear();
                        self.sheet.edit.reset();
                        self.sheet.zoom = 1.;
                        rebuild = true;
                    }
                    if tool(
                        ui,
                        "Proj",
                        "Проекции",
                        !c.spec && c.cut.mode == 0 && !self.sheet.edit.cutting(),
                    )
                    .clicked()
                    {
                        c.cut.mode = 0;
                        c.spec = false;
                        rebuild = true;
                    }
                    if !c.spec {
                        self.sheet.edit.cut_tools(ui);
                    }
                });
                if !c.spec {
                    bank(ui, "РЕДАКТИРОВАНИЕ", |ui| {
                        self.sheet.edit.ribbon(ui)
                    });
                    bank(ui, "АВТОРАЗМЕРЫ", |ui| {
                        if tool(ui, "Dim", "Габариты", c.dims).clicked() {
                            c.dims ^= true;
                            rebuild = true;
                        }
                        if tool(ui, "CircleDot", "Диаметры", c.diameters).clicked() {
                            c.diameters ^= true;
                            rebuild = true;
                        }
                    });
                }
            }
            if let Some((edit, d)) = self.sheet.circuit_tools() {
                edit.ribbon(ui, d, &mut c);
            }
            bank(ui, "ДОКУМЕНТ", |ui| {
                if tool(ui, "DraftingCompass", "Чертёж", !c.spec).clicked() {
                    c.spec = false;
                    rebuild = true
                }
                if tool(ui, "FileSpreadsheet", "Спецификация", c.spec).clicked() {
                    c.spec = true;
                    rebuild = true
                }
                if tool(ui, "Layers", "Компоненты", self.project.table).clicked() {
                    self.project.table ^= true
                }
            });
            bank(ui, "ВЫПУСК", |ui| {
                if tool(ui, "RefreshCw", "Обновить", false).clicked() {
                    rebuild = true
                }
                ui.add_enabled_ui(self.sheet.cache.is_some(), |ui| {
                    if tool(ui, "FileDown", "Экспорт", false)
                        .on_hover_text(&self.sheet.path)
                        .clicked()
                    {
                        self.sheet_export()
                    }
                });
            });
        });
        if c.spec != self.doc.drawing.spec {
            self.sheet.path.clear()
        }
        if c != self.doc.drawing {
            let mut doc = self.doc.clone();
            doc.drawing = c;
            self.change(doc);
            rebuild = true;
        }
        if rebuild {
            self.sheet.edit.reset();
            self.prepare_sheet()
        }
    }
    pub(super) fn drawing_ui(&mut self, ctx: &Context) {
        if self
            .sheet
            .cache
            .as_ref()
            .is_some_and(|(c, i, _)| c != &self.doc.drawing || *i != self.doc.selected)
        {
            self.sheet.invalidate()
        }
        if !history_keys(ctx).is_empty() {
            self.sheet.circuit_edit.reset();
            self.sheet.edit.reset();
        }
        if self.sheet.cache.is_none() && self.sheet.error.is_none() {
            self.prepare_sheet();
        }
        TopBottomPanel::top("drawing-tools")
            .frame(panel_frame(ctx, 6))
            .show(ctx, |ui| {
                if self.edit_owner().is_some() {ui.disable();}
                ScrollArea::horizontal()
                    .auto_shrink([false, true])
                    .show(ui, |ui| self.sheet_tools(ui));
                if self.sheet.electrical() {
                    ui.label(
                        RichText::new("Э3   ·   R / Shift+R — поворот   ·   Тяните участок линии   ·   Двойной щелчок по линии — точка изгиба").color(ui.colors().accent),
                    );
                } else if !self.doc.drawing.spec {
                    ui.label(RichText::new(self.sheet.edit.hint()).color(ui.colors().accent));
                }
            });
        if !self.shell.hide_left {
            SidePanel::left("sheet_tree")
                .exact_width((ctx.screen_rect().width() * 0.17).clamp(202., 278.))
                .resizable(false)
                .frame(panel_frame(ctx, 13))
                .show(ctx, |ui| {
                    title(ui, "Дерево чертежа");
                    ScrollArea::vertical().show(ui, |ui| {
                        if nav_row(ui, "Box", stem(&self.path), false, 34.)
                            .on_hover_text("Перейти к модели")
                            .clicked()
                        {
                            self.navigate(WorkspaceMode::Model)
                        }
                        let mut c = self.doc.drawing.clone();
                        if c.spec {
                            nav_row(ui, "File", "Спецификация", true, 36.);
                        } else {
                            ui.separator();
                            heading(ui, "СОСТАВ ЧЕРТЕЖА");
                            if !self.doc.parts.is_empty() {
                                ui.checkbox(&mut c.model, "Лист с проекциями");
                            }
                            ui.checkbox(&mut c.arduino, "Схемы Arduino").on_hover_text(
                                "Каждая непустая схема проекта на отдельном листе Э3",
                            );
                            if let Some((_, _, first)) = &self.sheet.cache {
                                for (i, page) in
                                    std::iter::once(first).chain(&first.more).enumerate()
                                {
                                    let label = page.circuit.as_deref().unwrap_or("Чертёж");
                                    let row =
                                        format!("{}   ·   {}   ·   {}", i + 1, page.paper(), label);
                                    if ui
                                        .selectable_label(self.sheet.page == i, &row)
                                        .on_hover_text(&row)
                                        .clicked()
                                    {
                                        self.sheet.page = i;
                                        self.sheet.circuit_edit.reset();
                                        self.sheet.edit.reset();
                                        self.sheet.zoom = 1.;
                                    }
                                }
                            }
                        }
                        if !c.spec
                            && !self.sheet.electrical()
                            && c.model
                            && !self.doc.parts.is_empty()
                        {
                            ui.separator();
                            heading(ui, "ПРОЕКЦИИ И РАЗРЕЗЫ");
                            self.sheet.edit.cut_tree(ui, &c);
                            ui.collapsing("Разрез вместо проекции", |ui| {
                                c.cut.ui(ui)
                            });
                            if c.cut.mode != 0 {
                                c.placement.top_view = true;
                            }
                            if c.cut.mode != 0 && c.cut.view == 2 {
                                c.placement.left_view = true;
                            }
                            ui.add_enabled_ui(c.cut.mode == 0, |ui| {
                                ui.checkbox(&mut c.placement.top_view, "Вид сверху");
                            });
                            ui.add_enabled_ui(c.cut.mode == 0 || c.cut.view != 2, |ui| {
                                ui.checkbox(&mut c.placement.left_view, "Вид слева");
                            });
                            ui.collapsing("Размещение видов", |ui| {
                                for (label, v) in ["Сдвиг X", "Сдвиг Y"]
                                    .into_iter()
                                    .zip(&mut c.placement.shift)
                                {
                                    ui.horizontal(|ui| {
                                        ui.label(label);
                                        ui.add(DragValue::new(v).speed(0.25).suffix(" мм"));
                                    });
                                }
                                for (label, v) in
                                    ["По X", "По Y"].into_iter().zip(&mut c.placement.spacing)
                                {
                                    ui.horizontal(|ui| {
                                        ui.label(label);
                                        ui.add(
                                            DragValue::new(v)
                                                .range(15.0..=300.)
                                                .speed(0.25)
                                                .suffix(" мм"),
                                        );
                                    });
                                }
                                if ui.button("Выровнять виды").clicked() {
                                    c.placement.reset();
                                }
                            });
                            ui.separator();
                            ui.label(format!("Обозначения     {}", c.marks.len()));
                            ui.label(format!("Выноски     {}", c.leaders.len()));
                        }
                        if c.cut!=self.doc.drawing.cut && c.cut.mode!=0 && c.local_cuts.iter().any(|k|k.view==c.cut.view) {
                            self.sheet.edit.local_warning("На выбранном виде есть местный разрез. Выберите другой вид или удалите местный разрез.".into());
                            c.cut=self.doc.drawing.cut.clone();
                        }
                        if c != self.doc.drawing {
                            let mut doc = self.doc.clone();
                            doc.drawing = c;
                            self.change(doc);
                            self.sheet.invalidate();
                        }
                        ui.separator();
                        heading(ui, "ВЫПУСК");
                        let t = if self.doc.drawing.spec || self.sheet.electrical() {
                            "Сформировать листы"
                        } else {
                            "Построить виды"
                        };
                        if ui
                            .add_sized([ui.available_width(), 34.], primary(t))
                            .clicked()
                        {
                            self.prepare_sheet()
                        }
                        ui.label("Путь к файлу");
                        ui.add(
                            TextEdit::singleline(&mut self.sheet.path).desired_width(f32::INFINITY),
                        );
                        if ui
                            .add_enabled(
                                self.sheet.cache.is_some(),
                                Button::new(
                                    if self
                                        .sheet
                                        .cache
                                        .as_ref()
                                        .is_some_and(|v| !v.2.more.is_empty())
                                    {
                                        "Экспорт всех листов в PDF"
                                    } else {
                                        "Экспорт PDF / SVG / HTML"
                                    },
                                ),
                            )
                            .clicked()
                        {
                            self.sheet_export()
                        }
                        if self
                            .sheet
                            .cache
                            .as_ref()
                            .is_some_and(|v| !v.2.more.is_empty())
                        {
                            ui.small("Для комплекта листов укажите расширение .pdf.");
                        } else {
                            ui.small("Формат задаётся расширением файла.");
                        }
                    });
                });
        }
        if !self.shell.hide_right {
            SidePanel::right("drawing_right")
                .exact_width(282.)
                .resizable(false)
                .frame(panel_frame(ctx, 13))
                .show(ctx, |ui| {
                    ScrollArea::vertical().show(ui, |ui| self.drawing_properties(ui));
                });
        }
        if self.sheet.cache.is_none() && self.sheet.error.is_none() {
            self.prepare_sheet();
        }
        CentralPanel::default()
            .frame(Frame::new().fill(ctx.colors().base).inner_margin(18))
            .show(ctx, |ui| {
                if let Some((_, _, first)) = &self.sheet.cache {
                    let s = self
                        .sheet
                        .page
                        .checked_sub(1)
                        .and_then(|i| first.more.get(i))
                        .unwrap_or(first);
                    let zoom = self.sheet.zoom();
                    let available = ui.available_size();
                    let width = available.x.min(available.y * s.w as f32 / s.h as f32);
                    let mut edited = self.doc.drawing.clone();
                    if s.frame.is_some() {
                        self.sheet.edit.keys(ctx, &mut edited);
                    }

                    ScrollArea::both()
                        .id_salt("sheet_pan")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add_space(
                                ((available.y - width * s.h as f32 / s.w as f32 * zoom) * 0.5)
                                    .max(0.),
                            );
                            ui.horizontal_top(|ui| {
                                ui.add_space(((available.x - width * zoom) * 0.5 - 6.).max(0.));
                                ui.vertical(|ui| {
                                    ui.set_width(width);
                                    let response = s.preview(ui, zoom, self.sheet.edit.dragging_vertex());
                                    if s.frame.is_some() {
                                        self.sheet.edit.interact(
                                            ui,
                                            s,
                                            response,
                                            &mut edited,
                                            &self.doc,
                                            &mut self.sheet.projections,
                                        );
                                    } else if let Some(d) = s.diagram.as_deref() {
                                        self.sheet.circuit_edit.interact(
                                            ui,
                                            s,
                                            d,
                                            response,
                                            &mut edited,
                                        );
                                    }
                                    if edited.spec {
                                        for more in &s.more {
                                            ui.separator();
                                            more.preview(ui, zoom, None);
                                        }
                                    }
                                });
                            });
                        });
                    if edited != self.doc.drawing {
                        // Commit a drag in one undo step. Reject invalid drops before
                        // replacing the current sheet, so an error is recoverable.
                        match Sheet::packet(
                            &self.doc,
                            &edited,
                            &mut self.sheet.projections,
                            &self.code,
                        ) {
                            Ok(sheet) => {
                                let mut doc = self.doc.clone();
                                doc.drawing = edited.clone();
                                self.change(doc);
                                if self.doc.drawing == edited {
                                    self.sheet.cache = Some((edited, self.doc.selected, sheet));
                                    // Keep the paper transform stable between consecutive drags.
                                    if self.sheet.electrical() && !self.message.is_empty() {
                                        self.message = "Расположение обновлено".into();
                                    } else {
                                        self.message.clear();
                                    }
                                }
                            }
                            Err(e) => {
                                self.sheet.edit.reset();
                                self.message = e.to_string();
                            }
                        }
                        ctx.request_repaint();
                    }
                } else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.3);
                        if let Some(msg) = &self.sheet.error {
                            ui.colored_label(ui.colors().error, msg);
                        }
                        if ui.add(primary("Обновить листы")).clicked() {
                            self.prepare_sheet()
                        }
                        if self.doc.parts.is_empty() && ui.button("К проектам").clicked() {
                            self.navigate(WorkspaceMode::Home)
                        }
                    });
                }
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_sheet() {
        let d = File::load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/mated.sldrcad"
        ))
        .unwrap();
        let mut c = Settings {
            code: "УЗ.000 СБ".into(),
            name: "Узел установочный".into(),
            ..Default::default()
        };
        let s = Sheet::build(&d, &c).unwrap();
        assert!(s.paths.iter().any(|p| p.0 == 2));
        assert!(s.svg().contains("УЗ.000 СБ"));
        assert!(s.pdf().unwrap().starts_with(b"%PDF-1.7"));
        assert!(s.texts.iter().any(|t| t.2 == "100"));
        assert!(s.texts.iter().any(|t| t.2 == "64"));
        assert!(s.texts.iter().any(|t| t.2 == "16"));
        eprintln!("uncertain {}", s.issues);
        c.a4 = true;
        c.all = false;
        c.hidden = false;
        let s = Sheet::build(&d, &c).unwrap();
        assert_eq!(s.w, 210.);
        assert!(s.paths.iter().all(|p| p.0 != 2));
        c.all = true;
        c.scale = 1;
        assert!(Sheet::build(&d, &c).is_err());
    }
}

impl Sheet {
    fn pdf(&self) -> Result<Vec<u8>> {
        let bytes = self.font.bytes();
        let face = self.font.face();
        let name = format!("{}#28ostroke#29-Regular", self.font.name());
        let factor = 1000. / face.units_per_em() as f64;
        let mut glyphs = std::collections::BTreeMap::new();
        let pt = 72. / 25.4;
        let mut pages = vec![];
        for sheet in std::iter::once(self).chain(self.more.iter()) {
            let mut page = String::new();
            writeln!(page, "{pt:.9} 0 0 {pt:.9} 0 0 cm 1 J 1 j")?;
            for k in PAINT_ORDER {
                let pen = &PENS[k];
                writeln!(page, "{} w [{}] 0 d", pen.width, pen.dash())?;
                let mut blue = false;
                for (index, (_, p)) in sheet
                    .paths
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.0 as usize == k)
                {
                    if blue != sheet.blue_line(index) {
                        blue = !blue;
                        page.push_str(if blue {
                            "0 0.392157 0.580392 RG\n"
                        } else {
                            "0 G\n"
                        });
                    }
                    for (i, [x, y]) in p.iter().enumerate() {
                        writeln!(
                            page,
                            "{x:.5} {:.5} {}",
                            sheet.h - y,
                            if i == 0 { "m" } else { "l" }
                        )?;
                    }
                    page.push_str("S\n");
                }
                if blue {
                    page.push_str("0 G\n");
                }
            }
            for tri in &sheet.art.arrows {
                let [[x, y], [u, v], [a, b]] = *tri;
                writeln!(
                    page,
                    "{x:.5} {:.5} m {u:.5} {:.5} l {a:.5} {:.5} l f",
                    sheet.h - y,
                    sheet.h - v,
                    sheet.h - b
                )?;
            }
            let skew = sheet.skew();
            for (index, ([x, y], size, text, rot)) in sheet.texts.iter().enumerate() {
                let mut line = String::new();
                let em = self.font.em(*size);
                let mut width = 0.;
                for c in text.chars() {
                    let id = face
                        .glyph_index(c)
                        .ok_or_else(|| format!("В PDF-шрифте отсутствует символ {c}"))?;
                    let adv = face.glyph_hor_advance(id).unwrap_or_default() as f64 * factor;
                    glyphs.insert(id.0, (adv, c));
                    write!(line, "{:04X}", id.0)?;
                    width += adv * em / 1000.;
                }
                let a = size * 0.5;
                let left = width * 0.5 + skew * a;
                let (matrix, u, v) = if *rot {
                    (format!("0 1 -1 {skew:.7}"), x + a, sheet.h - y - left)
                } else if sheet.art.reversed == Some(index) {
                    (format!("-1 0 {:.7} -1", -skew), x + left, sheet.h - y + a)
                } else {
                    (format!("1 0 {skew:.7} 1"), x - left, sheet.h - y - a)
                };
                writeln!(
                    page,
                    "BT /F {em:.4} Tf {matrix} {u:.4} {v:.4} Tm <{line}> Tj ET"
                )?;
            }
            pages.push(page);
        }
        let page = &pages[0];
        let mut cmap = String::from(
            "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def /CMapName /SolidarUnicode def /CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange\n",
        );
        let mut widths = String::new();
        for chunk in glyphs.into_iter().collect::<Vec<_>>().chunks(90) {
            writeln!(cmap, "{} beginbfchar", chunk.len())?;
            for &(gid, (adv, c)) in chunk {
                write!(widths, "{gid} [{adv:.4}] ")?;
                write!(cmap, "<{gid:04X}> <")?;
                for v in c.encode_utf16(&mut [0; 2]) {
                    write!(cmap, "{v:04X}")?
                }
                cmap.push_str(">\n");
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap CMapName currentdict /CMap defineresource pop end end");
        let stream = |s: &[u8], extra: &str| {
            let mut b = format!("<< /Length {} {extra} >>\nstream\n", s.len()).into_bytes();
            b.extend(s);
            b.extend(b"\nendstream");
            b
        };
        let bbox = face.global_bounding_box();
        let [xmin, ymin, xmax, ymax, ascent, descent, cap] = [
            bbox.x_min,
            bbox.y_min,
            bbox.x_max,
            bbox.y_max,
            face.ascender(),
            face.descender(),
            face.capital_height().unwrap(),
        ]
        .map(|x| (x as f64 * factor).round() as i32);
        let mut objects=vec![
 b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
 b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
 format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.6} {:.6}] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>",self.w*pt,self.h*pt).into_bytes(),
 stream(page.as_bytes(),""),
 format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 9 0 R >>").into_bytes(),
 format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 7 0 R /CIDToGIDMap /Identity /W [{widths}] >>").into_bytes(),
 format!("<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [{xmin} {ymin} {xmax} {ymax}] /ItalicAngle 0 /Ascent {ascent} /Descent {descent} /CapHeight {cap} /StemV 60 /FontFile2 8 0 R >>").into_bytes(),
 stream(bytes,&format!("/Length1 {}",bytes.len())),stream(cmap.as_bytes(),"")];
        let mut kids = String::from("3 0 R ");
        for (pg, sheet) in pages.iter().skip(1).zip(&self.more) {
            let id = objects.len() + 1;
            write!(kids, "{id} 0 R ")?;
            objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.6} {:.6}] /Resources << /Font << /F 5 0 R >> >> /Contents {} 0 R >>",sheet.w*pt,sheet.h*pt,id+1).into_bytes());
            objects.push(stream(pg.as_bytes(), ""));
        }
        objects[1] =
            format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes();
        let mut pdf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = vec![];
        for (i, obj) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            writeln!(pdf, "{} 0 obj", i + 1)?;
            pdf.extend(obj);
            pdf.extend(b"\nendobj\n");
        }
        let xref = pdf.len();
        let n = offsets.len() + 1;
        writeln!(pdf, "xref\n0 {n}\n0000000000 65535 f ")?;
        for o in offsets {
            writeln!(pdf, "{o:010} 00000 n ")?;
        }
        writeln!(
            pdf,
            "trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
        )?;
        Ok(pdf)
    }
}
