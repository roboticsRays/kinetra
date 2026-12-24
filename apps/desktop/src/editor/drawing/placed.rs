//! A cutting line belongs to its source projection. Only the centre of
//! the resulting view is stored in paper coordinates.
use super::*;
use std::rc::Rc;
mod compound;
pub(super) use compound::{Kind, unfold_rims};

#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
pub(super) struct PlacedCut {
    pub view: usize,
    pub a: Pt,
    pub b: Pt,
    pub at: Pt,
    #[serde(default, skip_serializing_if = "Kind::straight")]
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<Pt>,
    #[serde(default)]
    pub reverse: bool,
    #[serde(default)]
    pub slice: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub scale: usize,
    #[serde(default)]
    pub gap: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Plane {
    matrix: [[f64; 4]; 4],
    rear: Option<[[f64; 4]; 4]>,
    level: f64,
    slice: bool,
}

pub(super) fn offset(p: Pt, dir: Pt, n: f64) -> Pt {
    [p[0] + dir[0] * n, p[1] + dir[1] * n]
}

pub(super) fn letter(c: &Settings, index: usize) -> Result<char> {
    detail::LETTERS
        .chars()
        .nth(index + usize::from(c.cut.mode != 0))
        .ok_or_else(|| "Закончились буквенные обозначения разрезов и выносных элементов".into())
}

impl PlacedCut {
    pub fn name(&self) -> &'static str {
        match (self.kind, self.slice) {
            (Kind::Stepped, false) => "Ступенчатый разрез",
            (Kind::Broken, false) => "Ломаный разрез",
            (_, true) => "Сечение",
            _ => "Разрез",
        }
    }
    fn normal(&self) -> Result<Pt> {
        let d = dimensions::distance(self.a, self.b);
        if d < 1e-6 || !d.is_finite() {
            return Err("Укажите две разные точки секущей линии".into());
        }
        let k = if self.reverse { -1. / d } else { 1. / d };
        Ok([(self.a[1] - self.b[1]) * k, (self.b[0] - self.a[0]) * k])
    }

    // Transform a copy into the kernel's front-view frame (X right,
    // +Y into the sheet, Z up). A quarter turn about the section line
    // unfolds a front or side cut. Plan cuts retain the vertical Z axis.
    pub(super) fn project(&self, point: [f64; 3]) -> Option<Pt> {
        if self.kind != Kind::Straight {
            return None;
        }
        let m = self.plane().ok()?.matrix;
        Some([0, 2].map(|i| (0..3).map(|j| m[j][i] * point[j]).sum::<f64>() + m[3][i]))
    }
    fn plane(&self) -> Result<Plane> {
        let [u, v] = self.normal()?;
        let (right, look, up) = match self.view {
            0 => (
                [1. - u * u, -u, -u * v],
                [u, 0., v],
                [-u * v, -v, 1. - v * v],
            ),
            1 => ([v, -u, 0.], [u, v, 0.], [0., 0., 1.]),
            2 => (
                [-u, u * u - 1., -u * v],
                [0., -u, v],
                [-v, u * v, 1. - v * v],
            ),
            _ => return Err("Неизвестный исходный вид".into()),
        };
        let row = |j: usize| [right[j], look[j], up[j], 0.];
        Ok(Plane {
            matrix: [row(0), row(1), row(2), [0., 0., 0., 1.]],
            rear: None,
            level: u * self.a[0] + v * self.a[1],
            slice: self.slice,
        })
    }

    pub fn markers(&self, f: Frame2) -> Result<Markers> {
        self.validate()?;
        let (start, look) = self.tip(
            f,
            self.a,
            self.bends.first().copied().unwrap_or(self.b),
            false,
        )?;
        let (end, end_look) = self.tip(
            f,
            self.bends.last().copied().unwrap_or(self.a),
            self.b,
            true,
        )?;
        let corners: Vec<_> = self.bends.iter().map(|&p| f.point(self.view, p)).collect();
        let [lo, hi] = f.bounds(self.view);
        if corners
            .iter()
            .any(|q| (0..2).any(|j| q[j] < lo[j] - 1e-5 || q[j] > hi[j] + 1e-5))
        {
            return Err("Поместите точки изгиба в пределах исходной проекции.".into());
        }
        Ok(Markers {
            tips: [start, end],
            look,
            end_look,
            corners,
            stepped: self.kind == Kind::Stepped,
        })
    }
    fn tip(&self, f: Frame2, a: Pt, b: Pt, end: bool) -> Result<(Pt, Pt)> {
        let [u, v] = Self {
            a,
            b,
            reverse: self.reverse,
            ..Self::default()
        }
        .normal()?;
        let look = [u, -v];
        let axis = if self.reverse { [-v, -u] } else { [v, u] };
        let p = f.point(self.view, a);
        let [lo, hi] = f.bounds(self.view);
        let (mut first, mut last) = (f64::NEG_INFINITY, f64::INFINITY);
        for j in 0..2 {
            if axis[j].abs() < 1e-10 {
                if p[j] < lo[j] || p[j] > hi[j] {
                    return Err("Линия проходит мимо вида".into());
                }
                continue;
            }
            let a = (lo[j] - p[j]) / axis[j];
            let b = (hi[j] - p[j]) / axis[j];
            first = first.max(a.min(b));
            last = last.min(a.max(b));
        }
        let len = dimensions::distance(a, b) * f.s;
        if first >= last || first > len || last < 0. {
            return Err("Проведите линию через проекцию".into());
        }
        let tips = [
            offset(p, axis, (first - 7.).min(0.)),
            offset(p, axis, (last + 7.).max(len)),
        ];
        Ok((tips[usize::from(end)], look))
    }

    pub fn panel(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.slice, false, "Разрез");
            ui.selectable_value(&mut self.slice, true, "Сечение");
        });
        if ui.button("Сменить направление").clicked() {
            self.reverse = !self.reverse;
        }
        self.options(ui);
        ui.small("Точки на исходном виде, мм");
        for i in 0..=self.bends.len() + 1 {
            let mut p = self.vertex(i);
            let u = format!("U{}", i + 1);
            let v = format!("V{}", i + 1);
            coords(ui, &mut p, [&u, &v]);
            if p != self.vertex(i) {
                self.set_vertex(i, p);
            }
        }
        ui.small("Центр изображения на листе, мм");
        coords(ui, &mut self.at, ["X", "Y"]);
    }
    pub fn options(&mut self, ui: &mut Ui) {
        if !self.slice {
            ui.checkbox(&mut self.hidden, "Скрытые рёбра за плоскостью");
        }
        ui.horizontal(|ui| {
            ui.label("Масштаб");
            let title = |i: usize| {
                if i == 0 {
                    "Как на листе"
                } else {
                    SCALES.get(i).map_or("?", |v| v.0)
                }
            };
            ComboBox::from_id_salt("section_scale")
                .selected_text(title(self.scale))
                .show_ui(ui, |ui| {
                    for i in 0..SCALES.len() {
                        ui.selectable_value(&mut self.scale, i, title(i));
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label("Шаг штриховки");
            let mut gap = self.pitch();
            if ui
                .add(
                    DragValue::new(&mut gap)
                        .range(1.0..=10.)
                        .speed(0.1)
                        .suffix(" мм"),
                )
                .changed()
            {
                self.gap = gap;
            }
        });
    }
    fn pitch(&self) -> f64 {
        if self.gap == 0. {
            2.5
        } else {
            self.gap.clamp(1., 10.)
        }
    }

    pub fn image(
        &self,
        geometry: &section::Geometry,
        f: Frame2,
        s: &mut Sheet,
        c: &Settings,
        id: char,
    ) -> Result<(Bounds, Frame2)> {
        let &(label, value) = SCALES.get(self.scale).ok_or("Недопустимый масштаб")?;
        let scale = if self.scale == 0 { f.s } else { value };
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for &p in geometry
            .faces
            .iter()
            .flat_map(|(rings, _)| rings.iter().flatten())
            .chain(
                geometry
                    .behind
                    .iter()
                    .flat_map(|view| view.paths.iter().flat_map(|(_, path)| path)),
            )
        {
            for j in 0..2 {
                lo[j] = lo[j].min(p[j]);
                hi[j] = hi[j].max(p[j]);
            }
        }
        let [x, y] = self.at;
        let half: Pt = std::array::from_fn(|j| (hi[j] - lo[j]) * scale / 2.);
        let mid: Pt = std::array::from_fn(|j| (lo[j] + hi[j]) / 2.);
        let pt = |p: Pt| [x + (p[0] - mid[0]) * scale, y - (p[1] - mid[1]) * scale];
        let mut title = format!("{id}–{id}");
        if (scale - f.s).abs() > 1e-8 {
            title.push_str(&format!(" ({label})"));
        }
        let text_half = s.font.width(&title, 5.) / 2. + 1.;
        let bounds = Bounds {
            a: [x - half[0], y - half[1]],
            b: [x + half[0], y + half[1]],
            text_half,
        };
        if !half.iter().all(|v| v.is_finite() && *v > 0.)
            || half[0] * 2. > s.w
            || half[1] * 2. > s.h
        {
            return Err("Изображение слишком велико. Уменьшите масштаб.".into());
        }
        s.text(x, bounds.a[1] - 8., 5., &title);
        for (region, sign) in &geometry.faces {
            let rings: Vec<Vec<_>> = region
                .iter()
                .map(|r| r.iter().copied().map(pt).collect())
                .collect();
            s.hatch(&rings, self.pitch(), *sign, None)?;
            if geometry.contours.is_none() {
                s.paths.extend(rings.into_iter().map(|ring| (1, ring)));
            }
        }
        if let Some(paths) = &geometry.contours {
            for path in paths {
                s.paths.push((1, path.iter().copied().map(pt).collect()));
            }
        }
        if let Some(view) = &geometry.behind {
            s.issues += view.uncertain;
            for (hidden, path) in &view.paths {
                if !hidden || self.hidden {
                    s.paths.push((
                        if *hidden { 2 } else { 1 },
                        path.iter().copied().map(pt).collect(),
                    ));
                }
            }
        }
        if c.axes {
            for &(vertical, at, [a, b]) in &geometry.axes {
                if vertical {
                    let [x, y0] = pt([at, b]);
                    s.line(3, x, y0 - 2., x, pt([at, a])[1] + 2.);
                } else {
                    let [x0, y] = pt([a, at]);
                    s.line(3, x0 - 2., y, pt([b, at])[0] + 2., y);
                }
            }
            let rims = geometry
                .faces
                .iter()
                .flat_map(|(region, _)| region.iter())
                .filter_map(|ring| section::circle(ring));
            let others = geometry
                .behind
                .iter()
                .flat_map(|v| v.circles.iter().copied());
            s.center_marks(
                rims.chain(others)
                    .map(|(center, r)| (pt(center), r * scale)),
            );
        }
        let frame = Frame2 {
            l: bounds.a[0],
            r: bounds.b[0],
            top: bounds.a[1],
            x0: lo[0],
            z1: hi[1],
            dz: hi[1] - lo[1],
            s: scale,
            ..f
        };
        Ok((bounds, frame))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub a: Pt,
    pub b: Pt,
    text_half: f64,
}
impl Bounds {
    pub fn contains(self, [x, y]: Pt, tol: f64) -> bool {
        (x >= self.a[0] - tol
            && y >= self.a[1] - tol
            && x <= self.b[0] + tol
            && y <= self.b[1] + tol)
            || ((x - (self.a[0] + self.b[0]) / 2.).abs() <= self.text_half + tol
                && (y - self.a[1] + 8.).abs() <= 3. + tol)
    }
    pub fn fits(self, sheet: &Sheet, d: Pt) -> bool {
        let [x, y] = offset(self.a, d, 1.);
        let [u, v] = offset(self.b, d, 1.);
        let mid = (x + u) / 2.;
        x >= 22.
            && mid - self.text_half >= 21.
            && y >= 17.
            && v <= sheet.h - 7.
            && u <= sheet.w - 7.
            && mid + self.text_half <= sheet.w - 6.
            && (u <= sheet.w - 192. || v <= sheet.h - 62.)
            && (mid + self.text_half <= sheet.w - 192. || y <= sheet.h - 56.)
            && (sheet.art.reversed.is_none()
                || y >= 32.
                || (x >= 92. && mid - self.text_half >= 92.))
    }
}

pub(super) struct Markers {
    pub tips: [Pt; 2],
    pub look: Pt,
    pub end_look: Pt,
    pub corners: Vec<Pt>,
    stepped: bool,
}
impl Markers {
    pub fn path(&self) -> impl Iterator<Item = Pt> + '_ {
        std::iter::once(self.tips[0])
            .chain(self.corners.iter().copied())
            .chain([self.tips[1]])
    }
    pub fn draw(&self, s: &mut Sheet, id: char) {
        let points: Vec<_> = self.path().collect();
        for (i, tip) in self.tips.into_iter().enumerate() {
            let look = [self.look, self.end_look][i];
            let next = points[if i == 0 { 1 } else { points.len() - 2 }];
            let inward = compound::unit(tip, next);
            s.paths
                .push((6, vec![offset(tip, inward, 5.), offset(tip, inward, -3.)]));
            let tail = offset(tip, look, -11.);
            s.paths.push((0, vec![tip, tail]));
            s.head(tip, tail, 4.5, 0.75);
            let [x, y] = offset(tip, look, -15.);
            s.text(x, y, 5., &id.to_string());
        }
        // Only the open end and junction strokes belong on paper.
        for (i, p) in points.windows(3).enumerate() {
            let arm = |neighbor: Pt, jump: bool| {
                let length = dimensions::distance(p[1], neighbor);
                offset(
                    p[1],
                    compound::unit(p[1], neighbor),
                    if jump {
                        (length * 0.5).min(5.)
                    } else {
                        (length * 0.33).min(5.)
                    },
                )
            };
            s.paths.push((
                6,
                vec![
                    arm(p[0], self.stepped && i % 2 == 1),
                    p[1],
                    arm(p[2], self.stepped && i % 2 == 0),
                ],
            ));
        }
    }
    pub fn fits(&self, s: &Sheet) -> bool {
        self.tips
            .iter()
            .zip([self.look, self.end_look])
            .all(|(&p, look)| {
                [p, offset(p, look, -15.)].into_iter().all(|[x, y]| {
                    x >= 24.
                        && x <= s.w - 9.
                        && y >= 9.
                        && y <= s.h - 9.
                        && (x <= s.w - 194. || y <= s.h - 64.)
                        && (s.art.reversed.is_none() || x >= 94. || y >= 23.)
                })
            })
    }
    pub fn hit(&self, p: Pt, tol: f64) -> bool {
        self.tips
            .iter()
            .zip([self.look, self.end_look])
            .any(|(&a, look)| {
                interaction::segment_distance(p, a, offset(a, look, -15.)) < tol + 1.5
            })
    }
}

pub(super) struct Hit {
    pub index: usize,
    pub bounds: Bounds,
    pub frame: Frame2,
    pub markers: Markers,
    pub paths: std::ops::Range<usize>,
    pub end_paths: usize,
    pub texts: std::ops::Range<usize>,
    pub arrows: std::ops::Range<usize>,
}

#[derive(Default)]
pub(super) struct Cache {
    isolated: bool,
    joined: Vec<(PlacedCut, Rc<section::Geometry>)>,
    entries: Vec<(Plane, Rc<section::Geometry>)>,
    circles: Vec<(usize, [f64; 3], f64)>,
}
impl Cache {
    pub fn isolated() -> Self {
        Self {
            isolated: true,
            ..Self::default()
        }
    }
    pub fn new(views: &[solidarcad_step::Projection]) -> Self {
        let mut cache = Self::default();
        for (view, projection) in views.iter().enumerate() {
            for &([u, v], r) in &projection.circles {
                // A circle in an end view supplies the axis of its bore.
                cache.circles.push(match view {
                    0 => (1, [u, 0., v], r),
                    1 => (2, [u, v, 0.], r),
                    _ => (0, [0., -u, v], r),
                });
            }
        }
        cache
    }

    fn axes(&self, plane: Plane, g: &mut section::Geometry) {
        for &(dir, center, r) in &self.circles {
            let m = plane.matrix;
            let coord = |j: usize| (0..3).map(|k| center[k] * m[k][j]).sum::<f64>();
            if m[dir][1].abs() > 1e-8 || (coord(1) - plane.level).abs() > 1e-5 {
                continue;
            }
            let vertical = m[dir][2].abs() > 1. - 1e-8;
            if !vertical && m[dir][0].abs() < 1. - 1e-8 {
                continue;
            }
            let at = coord(if vertical { 0 } else { 2 });
            let paths = g
                .faces
                .iter()
                .flat_map(|(rings, _)| rings.iter().map(Vec::as_slice));
            for span in finish::generator_spans(paths, vertical, at, r, 1e-5) {
                if let Some((_, _, range)) = g
                    .axes
                    .iter_mut()
                    .find(|(v, a, _)| *v == vertical && (*a - at).abs() < 1e-5)
                {
                    range[0] = range[0].min(span[0]);
                    range[1] = range[1].max(span[1]);
                } else {
                    g.axes.push((vertical, at, span));
                }
            }
        }
    }
    pub fn get(
        &mut self,
        d: &Document,
        c: &Settings,
        cut: &PlacedCut,
    ) -> Result<Rc<section::Geometry>> {
        cut.validate()?;
        if cut.kind != Kind::Straight {
            return self.compound(d, c, cut);
        }
        self.single(d, c, cut.plane()?)
    }

    // Front, plan and left use (X,Z), (X,Y) and (-Y,Z), respectively.
    // The local cut always looks straight into its own source projection.
    pub fn local(
        &mut self,
        d: &Document,
        c: &Settings,
        view: usize,
        level: f64,
    ) -> Result<Rc<section::Geometry>> {
        let x = [1., 0., 0., 0.];
        let y = [0., 1., 0., 0.];
        let z = [0., 0., 1., 0.];
        let w = [0., 0., 0., 1.];
        let matrix = match view {
            0 => [x, y, z, w],
            1 => [x, z, [0., -1., 0., 0.], w],
            2 => [y, [-1., 0., 0., 0.], z, w],
            _ => return Err("Неизвестный вид местного разреза.".into()),
        };
        self.single(
            d,
            c,
            Plane {
                matrix,
                level,
                slice: false,
                rear: None,
            },
        )
    }

    fn single(
        &mut self,
        d: &Document,
        c: &Settings,
        plane: Plane,
    ) -> Result<Rc<section::Geometry>> {
        if let Some((_, g)) = self.entries.iter().find(|(k, _)| *k == plane) {
            return Ok(g.clone());
        }
        let settings = section::Cut {
            view: 0,
            level: plane.level,
            mode: if plane.slice { 2 } else { 1 },
            gap: 0.,
        };
        let mut geom = (if self.isolated {
            section::isolated
        } else {
            section::geometry
        })(d, c, &settings, Some(&plane.matrix), plane.rear.as_ref())?;
        self.axes(plane, &mut geom);
        let g = Rc::new(geom);
        if self.entries.len()
            >= c.cuts.iter().map(|cut| cut.bends.len() + 1).sum::<usize>() + c.local_cuts.len() + 8
        {
            self.entries.remove(0);
        }
        self.entries.push((plane, g.clone()));
        Ok(g)
    }
}

impl Sheet {
    pub(super) fn placed_cuts(
        &mut self,
        d: &Document,
        c: &Settings,
        f: Frame2,
        cache: &mut Cache,
    ) -> Result<()> {
        for (i, cut) in c.cuts.iter().enumerate() {
            let id = letter(c, i)?;
            if !*f.visible.get(cut.view).ok_or("Неизвестный вид разреза")? {
                continue;
            }
            let markers = cut.markers(f)?;
            if !markers.fits(self) {
                return Err(format!("Стрелки {id} выходят за поле чертежа. Измените направление или положение линии.").into());
            }
            let geometry = cache
                .get(d, c, cut)
                .map_err(|e| format!("{id}–{id} · {e}"))?;
            let start = self.paths.len();
            let text_start = self.texts.len();
            let arrow_start = self.art.arrows.len();
            let (bounds, frame) = cut.image(&geometry, f, self, c, id)?;
            self.section_snaps(3 + i, &geometry, cut.hidden);
            if !bounds.fits(self, [0.; 2]) {
                return Err(format!("Вид {id}–{id} за рамкой или на основной надписи. Измените центр или масштаб в дереве чертежа.").into());
            }
            let paths = start..self.paths.len();
            markers.draw(self, id);
            self.art.cuts.push(Hit {
                index: i,
                bounds,
                frame,
                markers,
                paths,
                end_paths: self.paths.len(),
                texts: text_start..self.texts.len(),
                arrows: arrow_start..self.art.arrows.len(),
            });
        }
        Ok(())
    }
}
