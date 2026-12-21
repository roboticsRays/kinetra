use super::*;
use std::fmt::Write as _;
pub(super) fn read_input(path: &std::path::Path) -> Result<String> {
    use std::io::Read;
    const LIMIT: u64 = 2_000_000;
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > LIMIT {
        return Err("Файл больше 2 МБ".into());
    }
    let mut bytes = vec![];
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err("Файл больше 2 МБ".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "Ожидается текстовый файл UTF-8")?;
    if text.trim().is_empty() {
        return Err("Файл пуст. Выберите файл с геометрией".into());
    }
    Ok(text)
}
#[test]
fn input_boundaries() {
    let dir = std::env::temp_dir().join(format!("solidarcad-input-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("input.dxf");
    for content in [b"".as_slice(), b" \t\r\n"] {
        std::fs::write(&path, content).unwrap();
        assert!(read_input(&path).unwrap_err().to_string().contains("пуст"));
    }
    std::fs::write(&path, vec![b'X'; 2_000_000]).unwrap();
    assert_eq!(read_input(&path).unwrap().len(), 2_000_000);
    std::fs::write(&path, vec![b'X'; 2_000_001]).unwrap();
    assert!(read_input(&path).unwrap_err().to_string().contains("2 МБ"));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
const UNITS: [&str; 3] = ["mm", "cm", "in"];

// The engine sizes the page from a polyline but writes the original Beziers.
// Check the actual rounded paths. Symmetric margins preserve the sketch origin
// on import, where data-solidarcad-center refers to the centre of the viewBox.
fn fit_svg_beziers(svg: &mut String) -> Result<()> {
    use kurbo::{CubicBez, ParamCurveExtrema, QuadBez, Rect};
    use svgtypes::{PathParser, PathSegment::*};
    let mut bounds = Rect::ZERO;
    for path in svg.split(" d=\"").skip(1) {
        let d = path.split_once('"').ok_or("Неполный путь SVG")?.0;
        if !d.contains(['C', 'Q']) {
            continue;
        }
        // Absolute commands emitted by solidcraft_engine::io::write_svg.
        let mut p = (0., 0.);
        for segment in PathParser::from(d) {
            match segment? {
                MoveTo { x, y, .. } | LineTo { x, y, .. } | EllipticalArc { x, y, .. } => {
                    p = (x, y)
                }
                CurveTo {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                    ..
                } => {
                    let c = CubicBez::new(p, (x1, y1), (x2, y2), (x, y));
                    bounds = bounds.union(c.bounding_box());
                    p = (x, y);
                }
                Quadratic { x1, y1, x, y, .. } => {
                    let q = QuadBez::new(p, (x1, y1), (x, y));
                    bounds = bounds.union(q.bounding_box());
                    p = (x, y);
                }
                ClosePath { .. } => {}
                _ => return Err("Неизвестный сегмент при экспорте SVG".into()),
            }
        }
    }
    if bounds == Rect::ZERO {
        return Ok(());
    }
    let attr = |name| -> Result<f64> {
        let prefix = format!(" {name}=\"");
        let (_, value) = svg.split_once(&prefix).ok_or("Пропущен размер SVG")?;
        Ok(value
            .split_once("mm\"")
            .ok_or("Нет размера в мм")?
            .0
            .parse()?)
    };
    let (w, h) = (attr("width")?, attr("height")?);
    let pad = |v: f64| (v.max(0.) * 10_000.).ceil() / 10_000.;
    let dx = pad((-bounds.x0).max(bounds.x1 - w));
    let dy = pad((-bounds.y0).max(bounds.y1 - h));
    if dx > 0. || dy > 0. {
        let (w, h) = (w + 2. * dx, h + 2. * dy);
        for (attr, value) in [
            ("width", format!("{w:.4}mm")),
            ("height", format!("{h:.4}mm")),
            (
                "viewBox",
                format!("{:.4} {:.4} {w:.4} {h:.4}", 0. - dx, 0. - dy),
            ),
        ] {
            let prefix = format!(" {attr}=\"");
            let start = svg.find(&prefix).ok_or("Неполный заголовок SVG")? + prefix.len();
            let len = svg[start..].find('"').ok_or("Неполный заголовок SVG")?;
            svg.replace_range(start..start + len, &value);
        }
    }
    Ok(())
}

#[test]
fn svg_bezier_extrema_fit_without_moving_or_scaling_the_sketch() {
    let sample = r#"<svg width="179.3536mm" height="93.019mm" viewBox="0 0 179.3536 93.019"><path d="M172.3511 27C181.3693 24.5951 181.4674 39.3936 173.8755 66.7166"/></svg>"#;
    let out = Options::default().svg_sheet(sample.into()).unwrap();
    assert!(
        out.contains(
            r#"width="179.3604mm" height="93.0190mm" viewBox="-0.0034 0.0000 179.3604 93.0190""#
        ),
        "{out}"
    );
    assert_eq!(
        sample.split_once("<path").unwrap().1,
        out.split_once("<path").unwrap().1
    );
    let restored = |text: &str| {
        let text = text.replacen("<svg ", "<svg data-solidarcad-center='[-5,11]' ", 1);
        let args = Options::default().import_args("insert_svg", text).unwrap();
        let mut s = Book::default().replay().unwrap();
        execute(&mut s, "insert_svg", &args).unwrap();
        let state = s.model.state();
        let sk = &state.sketch(s.active_sketch.unwrap()).unwrap().sketch;
        sk.points
            .iter()
            .map(|p| [p.pos.x, p.pos.y])
            .collect::<Vec<Pt>>()
    };
    let original = restored(sample);
    assert!(original.len() >= 4);
    let check = |text: &str| {
        let actual = restored(text);
        assert_eq!(original.len(), actual.len());
        for (&before, after) in original.iter().zip(actual) {
            assert!(dist(before, after) < 1e-8, "{before:?} -> {after:?}");
        }
    };
    check(&out);
    let mut opt = Options::default();
    opt.units = 1;
    let out = opt.svg_sheet(sample.into()).unwrap();
    assert!(out.contains(r#"width="17.936040000000cm""#));
    check(&out);
    let q =
        r#"<svg width="10mm" height="10mm" viewBox="0 0 10 10"><path d="M0 1Q5 -3 10 1"/></svg>"#;
    let out = Options::default().svg_sheet(q.into()).unwrap();
    assert!(out.contains(r#"height="12.0000mm""#));
    assert!(out.contains(" -1.0000 10.0000 12.0000"));
    let inside = q.replace("-3", "7");
    assert_eq!(
        Options::default().svg_sheet(inside.clone()).unwrap(),
        inside
    );
}
#[derive(Clone, PartialEq)]
pub(super) struct Options {
    pub(super) mode: usize,
    pub(super) plane: usize,
    pub(super) units: usize,
    pub(super) curves: usize,
    deviation: f64,
    join: bool,
    roles: bool,
    chord: f64,
    scale: f64,
    tolerance: f64,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mode: 0,
            plane: 0,
            units: 0,
            curves: 0,
            deviation: 0.01,
            join: false,
            roles: false,
            chord: 100.,
            scale: 1.,
            tolerance: 0.0001,
        }
    }
}
impl Options {
    pub(super) fn choose_mode(&mut self, ui: &mut Ui) {
        let modes = [
            "Основные линии",
            "Выбранные области",
            "Иллюстрация",
            "Проекция 3D-кривых",
        ];
        ui.horizontal_wrapped(|ui| {
            ui.label("Экспорт");
            ComboBox::from_id_salt("export-mode")
                .width(151.)
                .selected_text(modes[self.mode])
                .show_ui(ui, |ui| {
                    for (i, t) in modes.iter().enumerate() {
                        ui.selectable_value(&mut self.mode, i, *t);
                    }
                });
        });
        if self.mode == 2 {
            ui.small("Полилинии в мм с осями и подписями. Только для просмотра.");
            return;
        }
        ui.horizontal(|ui| {
            for (i, t) in UNITS.iter().enumerate() {
                ui.selectable_value(&mut self.units, i, *t);
            }
        });
    }
    pub(super) fn controls(&mut self, ui: &mut Ui) {
        ui.collapsing("Параметры вставки", |ui| {
            ui.add(
                DragValue::new(&mut self.scale)
                    .range(0.00001..=10000.)
                    .speed(0.01)
                    .prefix("Масштаб × "),
            );
            ui.add(
                DragValue::new(&mut self.tolerance)
                    .range(0.0..=1.)
                    .speed(0.0001)
                    .prefix("Стыковка ")
                    .suffix(" мм"),
            );
            ui.add(
                DragValue::new(&mut self.chord)
                    .range(0.01..=100000.)
                    .prefix("Хорда DAT ")
                    .suffix(" мм"),
            );
        });
        if self.mode >= 2 {
            return;
        }
        if self.mode == 0 {
            ui.small("Включая открытые основные линии.");
        }
        if self.mode == 0 {
            ui.checkbox(&mut self.join, "DXF · объединить циклы");
        }
        ui.label("DXF · кривые");
        for (i, t) in ["Стандартные", "Точные", "Дугами"].iter().enumerate()
        {
            ui.radio_value(&mut self.curves, i, *t);
        }
        if self.mode == 1 && self.curves == 2 {
            ui.add(
                DragValue::new(&mut self.deviation)
                    .range(0.00001..=1.)
                    .speed(0.001)
                    .prefix("Отклонение ")
                    .suffix(" мм"),
            );
        }
        ui.checkbox(&mut self.roles, "DXF · слои OUTLINE и CUT");
    }
    pub(super) fn export_args(&self, ext: &str) -> V {
        if ext == "svg" {
            json!({"units":"mm"})
        } else {
            let mut v = json!({"units":UNITS[self.units],"join":self.join,"layers":if self.roles{"roles"}else{"single"}});
            if self.curves > 0 {
                v["curves"] = json!(if self.curves == 1 { "exact" } else { "arcs" });
            }
            v
        }
    }
    // The SVG writer rounds path coordinates to four places. Keep the viewBox
    // in millimetres and convert the physical sheet dimensions separately.
    pub(super) fn svg_sheet(&self, mut svg: String) -> Result<String> {
        fit_svg_beziers(&mut svg)?;
        if self.units != 0 {
            let (unit, factor) =
                solidcraft_engine::io::svg_unit(UNITS[self.units]).ok_or("Единицы SVG")?;
            for key in ["width", "height"] {
                let prefix = format!(" {key}=\"");
                let begin = svg.find(&prefix).ok_or("Пропущен размер SVG")? + prefix.len();
                let end = begin + svg[begin..].find("mm\"").ok_or("Нет размера в мм")?;
                let mm: f64 = svg[begin..end].parse()?;
                svg.replace_range(begin..end + 2, &format!("{:.12}{unit}", mm * factor));
            }
        }
        Ok(svg)
    }
    pub(super) fn import_args(&self, key: &str, text: String) -> Result<V> {
        if key == "insert_airfoil" {
            return Ok(json!({"text":text,"chord":self.chord}));
        }
        let mut v = json!({"text":text,"scale":self.scale,"tolerance":self.tolerance});
        if key == "insert_svg"
            && let Some((_, tail)) = text.split_once("data-solidarcad-center='")
        {
            let (value, _) = tail.split_once('\'').ok_or("Повреждено начало SVG")?;
            let at: Pt = serde_json::from_str(value)?;
            if at.iter().any(|x| !x.is_finite() || x.abs() > 1e8) {
                return Err("Проверьте начало SVG".into());
            }
            v["size_from"] = json!("viewbox");
            v["align"] = json!("center");
            v["at"] = json!(at);
        }
        Ok(v)
    }
}
impl Studio2 {
    pub(super) fn inspect_file(&self) -> Result<String> {
        let p = std::path::Path::new(self.filename.trim());
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "dxf" | "svg") {
            return Err("Проверка доступна для SVG и DXF до 2 МБ".into());
        }
        let text = read_input(p)?;
        let mut s = Book::default().replay()?;
        let key = format!("insert_{ext}");
        execute(&mut s, &key, &self.exchange.import_args(&key, text)?)?;
        let state = s.model.state();
        let ss = state
            .sketch(s.active_sketch.ok_or("Нет эскиза")?)
            .ok_or("Нет геометрии")?;
        let (lo, hi) = ss.sketch.bounds().ok_or("Нет линий для вставки")?;
        Ok(format!(
            "Кривых {} · областей {} · {:.4} × {:.4} мм · от ({:.4}, {:.4}) до ({:.4}, {:.4})",
            ss.sketch.curves.len(),
            ss.profiles.len(),
            hi.x - lo.x,
            hi.y - lo.y,
            lo.x,
            lo.y,
            hi.x,
            hi.y
        ))
    }
    pub(super) fn export_regions(&self, path: &std::path::Path, ext: &str) -> Result<()> {
        use solidcraft_engine::{geom::Seg2Geom, io};
        let b = self.cache.as_ref().ok_or("Нет эскиза")?;
        let ids = b.resolve(&self.scene.profiles)?;
        let mut regions: Vec<_> = ids
            .iter()
            .map(|&i| self.scene.profiles[i].region.clone())
            .collect();
        if regions.len() > 1 {
            regions = sketch::merge_regions(&regions);
        }
        if regions.is_empty() {
            return Err("Нет выбранных областей".into());
        }
        let opt = &self.exchange;
        let (_, scale) = io::svg_unit(UNITS[opt.units]).ok_or("Неизвестная единица")?;
        let text = if ext == "svg" {
            let shapes: Vec<_> = regions
                .iter()
                .map(|r| io::SvgShape::Region {
                    outer: &r.outer,
                    holes: r.holes.iter().collect(),
                })
                .collect();
            let mut min = [f64::INFINITY; 2];
            let mut max = [f64::NEG_INFINITY; 2];
            for s in regions.iter().flat_map(|r| &r.outer.segs) {
                let bb = s.bounds();
                min = [min[0].min(bb.min.x), min[1].min(bb.min.y)];
                max = [max[0].max(bb.max.x), max[1].max(bb.max.y)];
            }
            let center = [(min[0] + max[0]) / 2., (min[1] + max[1]) / 2.];
            self.exchange
                .svg_sheet(io::write_svg(&shapes, "mm", 1.)?)?
                .replacen(
                    "<svg ",
                    &format!(
                        "<svg data-solidarcad-center='{}' ",
                        serde_json::to_string(&center)?
                    ),
                    1,
                )
        } else {
            let mut entities = Vec::new();
            let layers = if opt.roles {
                vec![io::DxfLayer::new("OUTLINE", 7), io::DxfLayer::new("CUT", 4)]
            } else {
                vec![io::DxfLayer::new("0", 7)]
            };
            for r in &regions {
                for (i, lp) in std::iter::once(&r.outer).chain(&r.holes).enumerate() {
                    let style = match opt.curves {
                        1 => io::DxfPathStyle::Exact,
                        2 => io::DxfPathStyle::Arcs {
                            tolerance_mm: opt.deviation,
                        },
                        _ => io::DxfPathStyle::Polyline,
                    };
                    let layer = if !opt.roles {
                        "0"
                    } else if i == 0 {
                        "OUTLINE"
                    } else {
                        "CUT"
                    };
                    for shape in io::path_shapes(io::DxfPath::Closed(lp), style)? {
                        entities.push(io::DxfEntity {
                            layer: layer.into(),
                            shape: shape.scaled(scale),
                        });
                    }
                }
            }
            if entities.is_empty() {
                return Err("Пустой результат".into());
            }
            io::write_dxf_drawing_units(&layers, &entities, [4, 5, 1][opt.units])?
        };
        project::write_file(path, text.as_bytes(), false)?;
        Ok(())
    }
    pub(super) fn project_wires(&self, path: &std::path::Path, ext: &str) -> Result<()> {
        let session = self.session.as_ref().ok_or("Нет эскиза")?;
        let state = session.model.state();
        let sk = &state
            .sketch(session.active_sketch.ok_or("Нет эскиза")?)
            .ok_or("Нет геометрии")?
            .sketch;
        let mut paths = Vec::new();
        for w in &sk.wires {
            if !self.scene.lines.iter().any(|t| t.id == w.id) {
                continue;
            }
            let mut pts: Vec<_> = w
                .pts
                .iter()
                .map(|q| [[q.x, q.y], [q.x, q.z], [q.y, q.z]][self.exchange.plane])
                .collect();
            pts.dedup_by(|a, b| dist(*a, *b) < 1e-8);
            if pts.len() > 1 {
                paths.push(pts);
            }
        }
        self.write_paths(path, ext, paths)
    }
    pub(super) fn write_paths(
        &self,
        path: &std::path::Path,
        ext: &str,
        paths: Vec<Vec<Pt>>,
    ) -> Result<()> {
        use solidcraft_engine::io;
        if paths.is_empty() {
            return Err("Нет отрезков в этой проекции".into());
        }
        let mut out = String::new();
        if ext == "svg" {
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for v in paths.iter().flatten() {
                for i in 0..2 {
                    lo[i] = lo[i].min(v[i]);
                    hi[i] = hi[i].max(v[i]);
                }
            }
            let center = [(hi[0] + lo[0]) * 0.5, (hi[1] + lo[1]) * 0.5];
            let (w, h) = (hi[0] - lo[0] + 2., hi[1] - lo[1] + 2.);
            writeln!(
                out,
                r#"<svg xmlns="http://www.w3.org/2000/svg" data-solidarcad-center='{}' width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#,
                serde_json::to_string(&center)?
            )?;
            for points in paths {
                out.push_str(r#"<path stroke="black" fill="none" d="M"#);
                for (i, [x, y]) in points.into_iter().enumerate() {
                    if i > 0 {
                        out.push('L');
                    }
                    write!(out, "{} {}", x - lo[0] + 1., hi[1] - y + 1.)?;
                }
                out.push_str(r#""/>"#);
            }
            out.push_str("</svg>");
            out = self.exchange.svg_sheet(out)?;
        } else {
            let (_, scale) =
                io::svg_unit(UNITS[self.exchange.units]).ok_or("Неизвестная единица")?;
            let mut entities = Vec::new();
            for points in paths {
                for w in points.windows(2) {
                    let [a, b] =
                        [w[0], w[1]].map(|[x, y]| cad_values::Vec2::new(x * scale, y * scale));
                    entities.push(io::DxfEntity {
                        layer: "0".into(),
                        shape: io::DxfShape::Line(a, b),
                    });
                }
            }
            out = io::write_dxf_drawing_units(
                &[io::DxfLayer::new("0", 7)],
                &entities,
                [4, 5, 1][self.exchange.units],
            )?;
        }
        project::write_file(path, out.as_bytes(), false)
    }
    pub(super) fn export_view(&self, path: &std::path::Path, ext: &str) -> Result<()> {
        use solidcraft_engine::io;
        let s = self.session.as_ref().ok_or("Нет эскиза")?;
        let state = s.model.state();
        let sk = &state
            .sketch(s.active_sketch.ok_or("Нет эскиза")?)
            .ok_or("Нет геометрии")?
            .sketch;
        let mut polylines = Vec::new();
        for t in &self.scene.lines {
            if sk.wires.iter().any(|w| w.id == t.id) {
                continue;
            }
            let role = if t.axis {
                "CENTER"
            } else if t.infinite {
                "INFINITE"
            } else if t.guide {
                "CONSTRUCTION"
            } else if t.projected {
                "PROJECTED"
            } else {
                "OUTLINE"
            };
            polylines.push((role, t.path.as_slice()));
        }
        let mut labels = vec![];
        if self.show_dims
            && !sk.view.hide_dimensions
            && let Some(first) = sk.points.first()
        {
            for c in &sk.constraints {
                if let Some(text) = display::dim_label(c, self.dim_precision, false)
                    && let Some(f) = sketch::dim_frame_at(sk, &c.kind, c.text)
                {
                    let mut half = first.pos;
                    half.x = text.chars().count() as f64 * 0.8;
                    half.y = 1.6;
                    let at = sketch::dim_layout(&f, c.text, 0.2, half).text;
                    labels.push(([at.x, at.y], text))
                }
            }
        }
        if polylines.is_empty() {
            return Err("Нет видимых плоских линий".into());
        }
        let mut out = String::new();
        if ext == "svg" {
            let mut min = [f64::INFINITY; 2];
            let mut max = [f64::NEG_INFINITY; 2];
            for q in polylines
                .iter()
                .flat_map(|(_, p)| p.iter())
                .chain(labels.iter().map(|(p, _)| p))
            {
                for i in 0..2 {
                    min[i] = min[i].min(q[i]);
                    max[i] = max[i].max(q[i]);
                }
            }
            let pad = if labels.is_empty() { 2. } else { 24. };
            let w = max[0] - min[0] + 2. * pad;
            let h = max[1] - min[1] + 2. * pad;
            writeln!(
                out,
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="{} {} {w} {h}"><title>SOLIDARCAD_VIEW</title>"#,
                min[0] - pad,
                -max[1] - pad
            )?;
            for (role, p) in polylines {
                let style = match role {
                    "CENTER" => r#"stroke="teal" stroke-dasharray="6 1 1 1""#,
                    "INFINITE" | "CONSTRUCTION" => r#"stroke="gray" stroke-dasharray="3 2""#,
                    "PROJECTED" => r#"stroke="purple""#,
                    _ => r#"stroke="black""#,
                };
                write!(
                    out,
                    r#"<polyline class="{role}" {style} fill="none" stroke-width="0.22" points=""#
                )?;
                for [x, y] in p {
                    write!(out, "{x},{} ", -y)?
                }
                out.push_str("\"/>\n");
            }
            for ([x, y], t) in labels {
                let t = t
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                writeln!(
                    out,
                    r#"<text x="{x}" y="{}" font-size="2.6" text-anchor="middle">{t}</text>"#,
                    -y
                )?;
            }
            out.push_str("</svg>");
        } else {
            // Use the same R2000 writer as profile export for codepage, units,
            // handles and layer tables. Plain UTF-8 is ambiguous in legacy DXF.
            let mut layers = Vec::new();
            let mut entities = Vec::new();
            let mut center = false;
            for (role, p) in polylines {
                if !layers.iter().any(|l: &io::DxfLayer| l.name == role) {
                    let (color, linetype) = match role {
                        "CENTER" => {
                            center = true;
                            (4, io::DxfLinetype::Hidden)
                        }
                        "INFINITE" | "CONSTRUCTION" => (8, io::DxfLinetype::Dashed),
                        "PROJECTED" => (6, io::DxfLinetype::Continuous),
                        _ => (7, io::DxfLinetype::Continuous),
                    };
                    layers.push(io::DxfLayer {
                        linetype,
                        ..io::DxfLayer::new(role, color)
                    });
                }
                for w in p.windows(2).filter(|w| dist(w[0], w[1]) > 1e-9) {
                    let [a, b] = [w[0], w[1]].map(|[x, y]| cad_values::Vec2::new(x, y));
                    entities.push(io::DxfEntity {
                        layer: role.into(),
                        shape: io::DxfShape::Line(a, b),
                    });
                }
            }
            if !labels.is_empty() {
                layers.push(io::DxfLayer::new("DIMENSIONS", 7));
            }
            for ([x, y], text) in labels {
                entities.push(io::DxfEntity {
                    layer: "DIMENSIONS".into(),
                    shape: io::DxfShape::Text {
                        at: cad_values::Vec2::new(x, y),
                        height: 2.5,
                        angle_deg: 0.,
                        text: text.replace(['\r', '\n'], " "),
                    },
                });
            }
            out.push_str("999\nSOLIDARCAD_VIEW\n");
            out.push_str(&io::write_dxf_drawing_units(&layers, &entities, 4)?);
            if center {
                // The writer only offers Continuous, Dashed and Hidden. Reserve
                // its optional Hidden record for CENTER and retain its handle.
                let start = out
                    .find("  2\nHIDDEN\n")
                    .ok_or("Нет записи типа линии CENTER")?;
                let end = start
                    + out[start..]
                        .find("\n  0\n")
                        .ok_or("Повреждена таблица LTYPE")?;
                out.replace_range(start..end,"  2\nCENTER\n 70\n0\n  3\nCenter\n 72\n65\n 73\n4\n 40\n9.0\n 49\n6.0\n 74\n0\n 49\n-1.0\n 74\n0\n 49\n1.0\n 74\n0\n 49\n-1.0\n 74\n0");
                out = out.replacen("  6\nHIDDEN\n", "  6\nCENTER\n", 1);
            }
        }
        project::write_file(path, out.as_bytes(), false)
    }
}
