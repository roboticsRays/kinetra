//! A broken-out section replaces only the interior of a closed boundary on
//! the original view. Model coordinates survive scale and layout changes.
use super::*;
mod boundary;
pub(super) use boundary::Boundary;
use solidarcad_step::Rings;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct LocalCut {
    pub view: usize,
    pub points: Vec<Pt>,
    pub depth: f64,
    #[serde(default = "pitch")]
    pub gap: f64,
    #[serde(default = "height")]
    pub amplitude: f64,
}
fn pitch() -> f64 {
    2.5
}
fn height() -> f64 {
    0.6
}
impl LocalCut {
    pub fn new(f: Frame2, view: usize, p: Pt) -> Self {
        Self {
            view,
            points: vec![p],
            depth: f.thickness(view) / 2.,
            gap: pitch(),
            amplitude: height(),
        }
    }
    pub fn boundary(&self, f: Frame2) -> Result<Boundary> {
        let points: Vec<_> = self.points.iter().map(|&p| f.point(self.view, p)).collect();
        let [lo, hi] = f.bounds(self.view);
        if points
            .iter()
            .any(|q| (0..2).any(|j| q[j] < lo[j] - 40. || q[j] > hi[j] + 40.))
        {
            return Err("Верните границу к исходному виду.".into());
        }
        Boundary::new(points, self.amplitude)
    }
    pub fn options(&mut self, ui: &mut Ui, frame: Option<Frame2>) {
        if let Some(f) = frame
            && self.view < 3
        {
            let span = f.thickness(self.view);
            let (axis, coordinate) = match self.view {
                0 => ("Y", f.y1 - f.dy + self.depth),
                1 => ("Z", f.z1 - self.depth),
                _ => ("X", f.x0 + self.depth),
            };
            ui.small(format!(
                "От ближней габаритной плоскости · {} = {} мм",
                axis,
                fmt(coordinate)
            ));
            ui.horizontal_wrapped(|ui| {
                ui.label("Глубина");
                ui.add(
                    DragValue::new(&mut self.depth)
                        .speed(0.1)
                        .range(0.001..=(span - 0.001).max(0.001))
                        .suffix(" мм"),
                );
                if ui.small_button("До середины").clicked() {
                    self.depth = span / 2.;
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label("Амплитуда");
            ui.add(
                DragValue::new(&mut self.amplitude)
                    .speed(0.02)
                    .range(0.1..=2.)
                    .suffix(" мм"),
            );
        });
        ui.horizontal(|ui| {
            ui.label("Шаг штриховки");
            ui.add(
                DragValue::new(&mut self.gap)
                    .speed(0.1)
                    .range(1.0..=10.)
                    .suffix(" мм"),
            );
        });
    }
}
impl Frame2 {
    pub fn thickness(self, view: usize) -> f64 {
        match view {
            0 => self.dy,
            1 => self.dz,
            _ => (self.r - self.l) / self.s,
        }
    }
    // Signed normal coordinates increase with depth in each camera frame.
    fn near(self, view: usize) -> f64 {
        match view {
            0 => self.y1 - self.dy,
            1 => -self.z1,
            _ => self.x0,
        }
    }
}

pub(super) struct Hit {
    pub index: usize,
    pub view: usize,
    pub boundary: Boundary,
    pub hatch: std::ops::Range<usize>,
    regions: Vec<(Rings, f64)>,
    pitch: f64,
}
impl Hit {
    // Details are enlarged in model space, but retain the paper hatch pitch.
    pub fn detail_hatch(&self, ratio: f64, disk: (Pt, f64)) -> Result<Vec<Vec<Pt>>> {
        let mut scratch = Sheet::blank();
        for (rings, sign) in &self.regions {
            scratch.hatch(rings, self.pitch / ratio, *sign, Some(disk))?;
        }
        Ok(scratch
            .paths
            .into_iter()
            .flat_map(|(_, path)| self.boundary.clip(&path, true))
            .collect())
    }
}

// Use the original visible skin only to stop the break line at a silhouette
// or through opening. All section edges and hatch rings come from the solid.
fn skin(doc: &Document, c: &Settings, view: usize, level: f64) -> Vec<[[f64; 3]; 3]> {
    let mut triangles = Vec::new();
    for (i, p) in doc.parts.iter().enumerate() {
        let skip = if c.all {
            doc.hidden.contains(&i) || p.spec.component.no_cut
        } else {
            doc.selected != Some(i)
        };
        if skip {
            continue;
        }
        for tri in &p.mesh.triangles {
            let face = tri.map(|k| {
                let p = p.mesh.positions[k as usize];
                let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
                match view {
                    0 => [x, z, y],
                    1 => [x, y, -z],
                    _ => [-y, z, x],
                }
            });
            if face.iter().any(|q| q[2] < level - 1e-7) {
                triangles.push(face);
            }
        }
    }
    triangles
}

fn covered([x, y]: Pt, face: &[[f64; 3]; 3], level: f64) -> bool {
    let &[a, b, c] = face;
    if x < a[0].min(b[0]).min(c[0])
        || x > a[0].max(b[0]).max(c[0])
        || y < a[1].min(b[1]).min(c[1])
        || y > a[1].max(b[1]).max(c[1])
    {
        return false;
    }
    let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    if det.abs() < 1e-12 {
        return false;
    }
    let u = ((x - a[0]) * (c[1] - a[1]) - (y - a[1]) * (c[0] - a[0])) / det;
    let v = ((y - a[1]) * (b[0] - a[0]) - (x - a[0]) * (b[1] - a[1])) / det;
    u >= -1e-7
        && v >= -1e-7
        && u + v <= 1. + 1e-7
        && a[2] + (b[2] - a[2]) * u + (c[2] - a[2]) * v < level - 1e-7
}

impl Sheet {
    pub(super) fn local_sections(
        &mut self,
        doc: &Document,
        c: &Settings,
        f: Frame2,
        view: usize,
        start: usize,
        cache: &mut placed::Cache,
    ) -> Result<()> {
        if !c.local_cuts.iter().any(|k| k.view == view) {
            return Ok(());
        }
        if c.cut.mode != 0 && c.cut.view == view {
            return Err(
                "На этом виде уже есть полный разрез. Для местного выберите обычную проекцию."
                    .into(),
            );
        }
        let mut base = self.paths.split_off(start);
        let mut windows = vec![];
        for (index, cut) in c
            .local_cuts
            .iter()
            .enumerate()
            .filter(|(_, l)| l.view == view)
        {
            let boundary = cut.boundary(f)?;
            if windows.iter().any(|(_, b)| boundary.overlaps(b)) {
                return Err("Разведите границы местных разрезов на этом виде.".into());
            }
            if !(cut.depth > 0. && cut.depth < f.thickness(view)) || !(1.0..=10.).contains(&cut.gap)
            {
                return Err(format!(
                    "Задайте глубину между 0 и {} мм и шаг штриховки от 1 до 10 мм.",
                    fmt(f.thickness(view))
                )
                .into());
            }
            windows.push((index, boundary));
        }
        let original_edges: Vec<_> = base
            .iter()
            .filter(|(pen, _)| *pen == 1)
            .flat_map(|(_, path)| path.windows(2).map(|p| [p[0], p[1]]))
            .collect();
        for (_, window) in &windows {
            base = base
                .into_iter()
                .flat_map(|(pen, path)| {
                    let runs = if pen == 3 {
                        vec![path]
                    } else {
                        window.clip(&path, false)
                    };
                    runs.into_iter().map(move |line| (pen, line))
                })
                .collect();
            self.snaps
                .retain(|&(i, q)| i != view || !window.contains(f.point(i, q)));
        }
        self.paths.extend(base);
        let paper = |p: Pt| f.point(view, p);
        for (index, boundary) in windows {
            let cut = &c.local_cuts[index];
            let level = f.near(view) + cut.depth;
            let g = cache
                .local(doc, c, view, level)
                .map_err(|e| format!("Местный разрез {} · {e}", index + 1))?;
            let mut hatch = Sheet::blank();
            let mut regions = vec![];
            let mut section_edges = vec![];
            let mut splitters = original_edges.clone();
            let mut material = false;
            for (region, sign) in &g.faces {
                let rings: Rings = region
                    .iter()
                    .map(|ring| ring.iter().copied().map(paper).collect())
                    .collect();
                for ring in &rings {
                    splitters.extend(ring.windows(2).map(|ab| [ab[0], ab[1]]));
                    section_edges.extend(boundary.clip(ring, true));
                }
                // A window wholly inside a wall need not touch a single edge.
                material |= rings
                    .iter()
                    .filter(|r| boundary::contains(r, boundary.wave[0]))
                    .count()
                    % 2
                    == 1;
                hatch.hatch(&rings, cut.gap, *sign, None)?;
                if c.details.iter().any(|d| d.view == view) {
                    regions.push((rings, *sign));
                }
            }
            if section_edges.is_empty() && !material {
                return Err("В обведённой области на этой глубине нет материала. Измените глубину или границу.".into());
            }
            let triangles = skin(doc, c, view, level);
            let wave = boundary::pieces(&boundary.wave, &splitters, |p| {
                let q = f.model(view, p);
                triangles.iter().any(|t| covered(q, t, level))
            });
            if wave.is_empty() {
                return Err("Проведите часть волнистой границы по материалу на проекции.".into());
            }
            let h = self.paths.len();
            for (_, line) in hatch.paths {
                self.paths
                    .extend(boundary.clip(&line, true).into_iter().map(|q| (0, q)));
            }
            let hatch = h..self.paths.len();
            for path in section_edges {
                for &q in [&path[0], path.last().unwrap()] {
                    self.snaps.push((view, f.model(view, q)));
                }
                self.paths.push((1, path));
            }
            if let Some(rear) = &g.behind {
                self.issues += rear.uncertain;
                for (hidden, path) in &rear.paths {
                    if *hidden {
                        continue;
                    }
                    let pts: Vec<_> = path.iter().copied().map(paper).collect();
                    self.paths
                        .extend(boundary.clip(&pts, true).into_iter().map(|q| (1, q)));
                }
                for &(center, r) in &rear.circles {
                    if boundary.contains(paper(center))
                        && !self.rounds.iter().any(|&(i, p, r0)| {
                            i == view
                                && dimensions::distance(center, p) < 1e-6
                                && (r0 - r).abs() < 1e-6
                        })
                    {
                        self.rounds.push((view, center, r));
                        self.snaps.push((view, center));
                    }
                }
            }
            if c.axes {
                for &(vertical, at, span) in &g.axes {
                    let ends = span.map(|t| paper(if vertical { [at, t] } else { [t, at] }));
                    self.paths
                        .extend(boundary.clip(&ends, true).into_iter().map(|q| (3, q)));
                }
            }
            self.paths.extend(wave.into_iter().map(|line| (7, line)));
            self.art.locals.push(Hit {
                index,
                view,
                boundary,
                hatch,
                regions,
                pitch: cut.gap,
            });
        }
        Ok(())
    }
}

pub(super) fn inside(cut: &LocalCut, q: Pt) -> bool {
    let mut path=cut.points.clone();
    if let Some(first)=path.first().copied(){path.push(first);}
    boundary::contains(&path,q)
}
