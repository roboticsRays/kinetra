use super::*;
#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Cut {
    pub mode: usize,
    pub view: usize,
    pub level: f64,
    pub gap: f64,
}
impl Cut {
    pub fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (i, s) in ["Обычные виды", "Разрез А–А", "Сечение А–А"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.mode, i, *s);
            }
        });
        if self.mode > 0 {
            ui.horizontal_wrapped(|ui| {
                for (i, s) in ["XZ · Y", "XY · Z", "YZ · X"].iter().enumerate() {
                    ui.selectable_value(&mut self.view, i, *s);
                }
                ui.add(DragValue::new(&mut self.level).speed(0.1).suffix(" мм"));
                ui.label("Шаг штриховки");
                if self.gap == 0. {
                    self.gap = 2.5
                }
                ui.add(DragValue::new(&mut self.gap).range(1.0..=10.).speed(0.1));
            });
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct Frame2 {
    pub visible: [bool; 3],
    pub side: f64,
    pub l: f64,
    pub top: f64,
    pub r: f64,
    pub t: f64,
    pub x0: f64,
    pub y1: f64,
    pub z1: f64,
    pub s: f64,
    pub dy: f64,
    pub dz: f64,
}
impl Frame2 {
    pub fn point(self, i: usize, [u, v]: Pt) -> Pt {
        let [a, b] = self.bounds(i)[0];
        let x = if i == 2 { -self.y1 } else { self.x0 };
        let y = if i == 1 { self.y1 } else { self.z1 };
        [a + (u - x) * self.s, b + (y - v) * self.s]
    }
}
pub(super) fn circle(ring: &[Pt]) -> Option<(Pt, f64)> {
    if ring.len() <= 12 {
        return None;
    }
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in ring {
        for j in 0..2 {
            lo[j] = lo[j].min(p[j]);
            hi[j] = hi[j].max(p[j]);
        }
    }
    let center = std::array::from_fn(|j| (lo[j] + hi[j]) / 2.);
    let r = (hi[0] - lo[0]) / 2.;
    ring.iter()
        .all(|&p| (dimensions::distance(center, p) - r).abs() < 0.005)
        .then_some((center, r))
}

impl Sheet {
    pub(super) fn hatch(
        &mut self,
        rings: &[Vec<Pt>],
        step: f64,
        sign: f64,
        disk: Option<(Pt, f64)>,
    ) -> Result<()> {
        let h = |p: Pt| p[1] - p[0] * sign;
        let (lo, hi) = rings
            .iter()
            .flatten()
            .map(|&p| h(p))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                (a.min(v), b.max(v))
            });
        let pitch = step * 2f64.sqrt();
        if !lo.is_finite() || !hi.is_finite() || hi - lo > 2000. {
            return Err("Проверьте границы сечения".into());
        }
        // Limit the scan to the magnified fragment, especially at 40:1.
        let (lo, hi) = if let Some((o, radius)) = disk {
            let reach = radius * 2f64.sqrt();
            (lo.max(h(o) - reach), hi.min(h(o) + reach))
        } else {
            (lo, hi)
        };
        for j in (lo / pitch).ceil() as i32..=(hi / pitch).floor() as i32 {
            let y = j as f64 * pitch;
            let mut xs = vec![];
            for seg in rings.iter().flat_map(|r| r.windows(2)) {
                let (a, b) = (h(seg[0]), h(seg[1]));
                if (a <= y) != (b <= y) {
                    xs.push(seg[0][0] + (seg[1][0] - seg[0][0]) * (y - a) / (b - a));
                }
            }
            xs.sort_by(f64::total_cmp);
            if xs.len() % 2 != 0 {
                return Err("Незамкнутое сечение".into());
            }
            for ab in xs.chunks_exact(2) {
                if ab[1] - ab[0] > 1e-5 {
                    self.line(0, ab[0], y + ab[0] * sign, ab[1], y + ab[1] * sign)
                }
            }
        }
        Ok(())
    }
}

// Both aligned and freely placed views use the same material regions and
// clipping rule. Store model-space paths so paper edits need no new Boolean.
pub(super) struct Geometry {
    // A clipped hatch ring can have artificial closing edges.
    pub contours: Option<Vec<Vec<Pt>>>,
    pub unfolded_rims: Vec<Vec<Pt>>,
    pub faces: Vec<(solidarcad_step::Rings, f64)>,
    pub behind: Option<solidarcad_step::Projection>,
    pub axes: Vec<(bool, f64, Pt)>,
}

pub(super) fn geometry(
    d: &Document,
    c: &Settings,
    cut: &Cut,
    transform: Option<&[[f64; 4]; 4]>,
    rear: Option<&[[f64; 4]; 4]>,
) -> Result<Geometry> {
    compute(d, c, cut, transform, rear, false)
}

// A member entirely behind the section can still supply visible edges.
pub(super) fn isolated(
    d: &Document,
    c: &Settings,
    cut: &Cut,
    transform: Option<&[[f64; 4]; 4]>,
    rear: Option<&[[f64; 4]; 4]>,
) -> Result<Geometry> {
    compute(d, c, cut, transform, rear, true)
}

fn compute(
    d: &Document,
    c: &Settings,
    cut: &Cut,
    transform: Option<&[[f64; 4]; 4]>,
    rear: Option<&[[f64; 4]; 4]>,
    isolated: bool,
) -> Result<Geometry> {
    let v = cut.view;
    if v >= 3 || cut.mode > 2 {
        return Err("Недопустимая плоскость сечения".into());
    }
    let level = cut.level;
    let axis = [1, 2, 0][v];
    let mut clipped = vec![];
    let mut behind = vec![];
    let mut faces = Vec::new();

    let mut rotated = Vec::new();
    let mut parts = Vec::new();
    for (i, p) in d.parts.iter().enumerate() {
        if if c.all {
            d.hidden.contains(&i)
        } else {
            d.selected != Some(i)
        } {
            continue;
        }
        let body = p.body()?;
        if let Some(matrix) = transform {
            let copy = body.copy()?;
            copy.transform(matrix)?;
            rotated.push(copy);
        }
        parts.push((i, p, body));
    }
    for (j, (i, p, original)) in parts.into_iter().enumerate() {
        let body = rotated.get(j).unwrap_or(original);
        let (lo, hi) = if transform.is_some() {
            body.bounds()?
        } else {
            (
                std::array::from_fn(|k| p.bounds(k)[0]),
                std::array::from_fn(|k| p.bounds(k)[1]),
            )
        };
        let (a, b) = (lo[axis], hi[axis]);
        let inside = a + 1e-7 < level && level < b - 1e-7;
        let keep = c.all && cut.mode == 1 && p.spec.component.no_cut && inside;
        if !inside || keep {
            if cut.mode == 1
                && (keep
                    || if v == 1 {
                        b <= level + 1e-7
                    } else {
                        a >= level - 1e-7
                    })
            {
                behind.push(body);
            }
            continue;
        }
        let regions = solidarcad_step::section(body, v, level)
            .map_err(|e| format!("{} · сечение: {e}", d.name(i)))?;
        // Keep the same hatch direction when adjacent planes cut different parts.
        let sign = if j % 2 == 0 { -1. } else { 1. };
        faces.extend(regions.into_iter().map(|rings| (rings, sign)));
        if cut.mode == 1 {
            let mut lo = lo.map(|x| x - 10.);
            let mut hi = hi.map(|x| x + 10.);
            if v == 1 {
                hi[axis] = level
            } else {
                lo[axis] = level
            }
            if let Some(part) = solidarcad_step::clip(body, lo, hi)
                .map_err(|e| format!("{} · отсечение: {e}", d.name(i)))?
            {
                clipped.push(part)
            }
        }
    }
    if faces.is_empty() && !(isolated && cut.mode == 1 && !behind.is_empty()) {
        return Err("Нет пересечения с материалом. Сместите плоскость внутрь тела.".into());
    }
    let mut unfolded_rims = vec![];
    let behind = if cut.mode == 1 {
        behind.extend(clipped.iter());
        if behind.is_empty() {
            return Err("Невозможно построить вид за плоскостью".into());
        }
        // In a broken section only the cut faces unfold. Project the retained
        // solid in the reference frame (ГОСТ 2.305-2008, 6.11).
        let mut aligned = Vec::new();
        if let Some(matrix) = rear {
            for body in &behind {
                let copy = body.copy()?;
                copy.transform(matrix)?;
                aligned.push(copy);
            }
            let aligned: Vec<_> = aligned.iter().collect();
            let mut projected = solidarcad_step::views(&aligned)?.swap_remove(v);
            let local = solidarcad_step::views(&behind)?.swap_remove(v);
            unfolded_rims = placed::unfold_rims(
                &faces,
                &mut projected,
                &local,
                [matrix[0][0], matrix[1][0] * level],
            );
            Some(projected)
        } else {
            Some(solidarcad_step::views(&behind)?.swap_remove(v))
        }
    } else {
        None
    };
    Ok(Geometry {
        contours: None,
        unfolded_rims,
        faces,
        behind,
        axes: vec![],
    })
}

impl Sheet {
    pub(super) fn cutting(
        &mut self,
        d: &Document,
        c: &Settings,
        f: Frame2,
        views: &mut [solidarcad_step::Projection],
    ) -> Result<()> {
        let cut = &c.cut;
        if cut.mode == 0 {
            return Ok(());
        }
        let v = cut.view;
        let level = cut.level;
        let geometry = geometry(d, c, cut, None, None)?;
        self.section_snaps(v, &geometry, c.hidden);
        let first_hatch = self.paths.len();
        let mut loops = Vec::new();
        for (region, sign) in geometry.faces {
            let rings: Vec<Vec<Pt>> = region
                .into_iter()
                .map(|r| r.into_iter().map(|q| f.point(v, q)).collect())
                .collect();
            let step = if cut.gap == 0. {
                2.5
            } else {
                cut.gap.clamp(1., 10.)
            };
            self.hatch(&rings, step, sign, None)?;
            if c.details.iter().any(|d| d.view == v) {
                self.art.sections.push((rings.clone(), step, sign));
            }
            loops.extend(rings);
        }
        self.art.hatch = first_hatch..self.paths.len();
        if let Some(projected) = geometry.behind {
            views[v] = projected;
        } else {
            views[v].paths.clear();
            views[v].circles.clear();
            views[v].uncertain = 0;
        }
        for ring in loops {
            if cut.mode == 2
                && let Some((center, r)) = circle(&ring)
            {
                views[v].circles.push((f.model(v, center), r / f.s));
            }
            if cut.mode == 2 {
                views[v]
                    .paths
                    .push((false, ring.into_iter().map(|p| f.model(v, p)).collect()));
            } else {
                self.paths.push((1, ring));
            }
        }
        let Frame2 {
            l,
            r,
            t,
            top,
            s,
            x0,
            y1,
            z1,
            dy,
            dz,
            ..
        } = f;
        let (a, b, pos) = match v {
            0 => (l, r, t + (y1 - level) * s),
            1 => (l, r, top + (z1 - level) * s),
            _ => (t, t + dy * s, l + (level - x0) * s),
        };
        let map = |u: f64, w: f64| if v == 2 { [w, u] } else { [u, w] };
        let direction = if v == 0 { -1. } else { 1. };
        for (base, sgn) in [(a, -1.), (b, 1.)] {
            let x = base + sgn * 7.;
            self.paths.push((
                6,
                vec![map(base + sgn * 2., pos), map(base + sgn * 10., pos)],
            ));
            self.paths
                .push((0, vec![map(x, pos - direction * 11.), map(x, pos)]));
            self.head(map(x, pos), map(x, pos - direction * 11.), 4.5, 0.75);
            let [u, w] = map(x, pos - direction * 14.);
            self.text(u, w, 5., "А");
        }
        let [x, y] = match v {
            0 => [
                (l + r) / 2.,
                if top >= 32. {
                    top - 23.
                } else {
                    top + dz * s + 10.
                },
            ],
            1 => [(l + r) / 2., t - 10.],
            _ => [f.side + dy * s / 2., top - 10.],
        };
        self.text(x, y, 5., "А–А");
        Ok(())
    }
}
#[test]
fn hatching_excludes_hole() {
    let mut sheet = Sheet::blank();
    let square = |a, b| vec![[a, a], [b, a], [b, b], [a, b], [a, a]];
    sheet
        .hatch(&[square(0., 20.), square(5., 15.)], 1., 1., None)
        .unwrap();
    assert!(sheet.paths.len() > 12);
    for (_, p) in sheet.paths {
        for i in 0..=20 {
            let t = i as f64 / 20.;
            assert!(!(0..2).all(|j| ((1. - t) * p[0][j] + t * p[1][j] - 10.).abs() < 4.999))
        }
    }
}

#[test]
fn three_planes() {
    let doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/pattern.sldrcad"
    ))
    .unwrap();
    let mut c = Settings::default();
    c.hidden = false;
    for view in 0..3 {
        for mode in 1..=2 {
            c.cut = Cut {
                mode,
                view,
                level: if view == 1 { 5.5 } else { 0. },
                gap: 2.5,
            };
            let s = Sheet::build(&doc, &c).unwrap_or_else(|e| panic!("{view} {mode}: {e}"));
            assert!(s.texts.iter().any(|t| t.2 == "А–А"));
        }
    }
    c.cut.level = 100.;
    assert!(Sheet::build(&doc, &c).is_err());
}
