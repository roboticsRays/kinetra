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
impl Sheet {
    fn hatch(&mut self, rings: &[Vec<Pt>], step: f64, sign: f64) -> Result<()> {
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
        if v >= 3 || cut.mode > 2 {
            return Err("Недопустимая плоскость сечения".into());
        }
        let level = cut.level;
        let axis = [1, 2, 0][v];
        let mut clipped = vec![];
        let mut behind = vec![];
        let mut loops = vec![];
        let mut bodies = 0;
        for (i, p) in d.parts.iter().enumerate() {
            if if c.all {
                d.hidden.contains(&i)
            } else {
                d.selected != Some(i)
            } {
                continue;
            }
            let [a, b] = p.bounds(axis);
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
                    behind.push(p.body()?);
                }
                continue;
            }
            let regions = solidarcad_step::section(p.body()?, v, level)
                .map_err(|e| format!("{} · сечение: {e}", d.name(i)))?;
            if !regions.is_empty() {
                bodies += 1;
            }
            for region in regions {
                let rings: Vec<Vec<Pt>> = region
                    .into_iter()
                    .map(|r| r.into_iter().map(|q| f.point(v, q)).collect())
                    .collect();
                self.hatch(
                    &rings,
                    if cut.gap == 0. {
                        2.5
                    } else {
                        cut.gap.clamp(1., 10.)
                    },
                    if bodies % 2 == 1 { -1. } else { 1. },
                )?;
                loops.extend(rings);
            }
            if cut.mode == 1 {
                let mut lo = std::array::from_fn(|j| p.bounds(j)[0] - 10.);
                let mut hi = std::array::from_fn(|j| p.bounds(j)[1] + 10.);
                if v == 1 {
                    hi[axis] = level
                } else {
                    lo[axis] = level
                }
                if let Some(part) = solidarcad_step::clip(p.body()?, lo, hi)
                    .map_err(|e| format!("{} · отсечение: {e}", d.name(i)))?
                {
                    clipped.push(part)
                }
            }
        }
        if loops.is_empty() {
            return Err("Нет пересечения с материалом. Сместите плоскость внутрь тела.".into());
        }
        if cut.mode == 1 {
            behind.extend(clipped.iter());
            if behind.is_empty() {
                return Err("Невозможно построить вид за плоскостью".into());
            }
            views[v] = solidarcad_step::views(&behind)?.swap_remove(v);
        } else {
            views[v].paths.clear();
            views[v].circles.clear();
            views[v].uncertain = 0;
        }
        for ring in loops {
            if cut.mode == 2 && ring.len() > 12 {
                let mut lo = [f64::INFINITY; 2];
                let mut hi = [f64::NEG_INFINITY; 2];
                for p in &ring {
                    for j in 0..2 {
                        lo[j] = lo[j].min(p[j]);
                        hi[j] = hi[j].max(p[j])
                    }
                }
                let (x, y) = ((lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5);
                let q = (hi[0] - lo[0]) * 0.5;
                if ring
                    .iter()
                    .all(|p| ((p[0] - x).hypot(p[1] - y) - q).abs() < 0.005)
                {
                    views[v].circles.push((f.model(v, [x, y]), q / f.s));
                }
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
            for j in [-1., 1.] {
                self.paths.push((
                    0,
                    vec![map(x, pos), map(x + j * 0.65, pos - direction * 3.5)],
                ))
            }
            let [u, w] = map(x, pos - direction * 14.);
            self.text(u, w, 5., "А");
        }
        let [x, y] = match v {
            0 => [(l + r) / 2., top + dz * s + 9.],
            1 => [(l + r) / 2., t - 8.],
            _ => [f.side + dy * s / 2., top + dz * s + 9.],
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
        .hatch(&[square(0., 20.), square(5., 15.)], 1., 1.)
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
