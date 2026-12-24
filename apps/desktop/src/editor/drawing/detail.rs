//! Enlarged details are linked to a model-space point, with their own
//! drawing scale and a paper-space destination. No dimensions are copied.
use super::*;

pub(super) const LETTERS: &str = "АБВГДЕЖЗИКЛМНПРСТУФХЦШЩЭЮЯ";
pub(super) const SIZES: [f64; 8] = [1., 2., 2.5, 4., 5., 10., 20., 40.];

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Detail {
    pub view: usize,
    pub center: Pt,
    pub radius: f64,
    pub scale: f64,
    pub at: Pt,
    pub shift: Pt,
}
impl Detail {
    pub fn new(f: Frame2, view: usize, center: Pt, at: Pt) -> Self {
        let scale = SIZES.into_iter().find(|s| *s >= 2. * f.s).unwrap_or(40.);
        let [x, y] = f.point(view, center);
        let [[a, b], [u, v]] = f.bounds(view);
        Self {
            view,
            center,
            radius: (10. / f.s).min(30. / scale),
            scale,
            at,
            shift: [
                if x * 2. > a + u { 16. } else { -16. },
                if y * 2. > v + b { 16. } else { -16. },
            ],
        }
    }
    pub fn size(self) -> f64 {
        self.radius * self.scale
    }
    pub fn fits(self, w: f64, h: f64) -> bool {
        let [x, y] = self.at;
        let r = self.size();
        x - r >= 22.
            && x + r <= w - 7.
            && y - r >= 20.
            && y + r <= h - 8.
            && (x + r < w - 192. || y + r <= h - 75.)
    }
    pub fn panel(&mut self, ui: &mut Ui) {
        ui.strong("Выносной элемент");
        ui.horizontal(|ui| {
            ui.label("Масштаб");
            ComboBox::from_id_salt("detail_scale")
                .selected_text(format!("{}:1", fmt(self.scale)))
                .show_ui(ui, |ui| {
                    for s in SIZES {
                        ui.selectable_value(&mut self.scale, s, format!("{}:1", fmt(s)));
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label("Радиус, мм");
            ui.add(
                DragValue::new(&mut self.radius)
                    .range(0.1..=1000.)
                    .speed(0.1),
            );
        });
        ui.small("Центр на исходном виде");
        coords(ui, &mut self.center, ["U", "V"]);
        ui.small("Полка обозначения");
        coords(ui, &mut self.shift, ["ΔX", "ΔY"]);
        ui.small("Центр на листе");
        coords(ui, &mut self.at, ["X", "Y"]);
    }
}

// Intersect a segment with a disk, including through-segments with both
// endpoints outside. Merely filtering vertices loses those segments.
fn clip(a: Pt, b: Pt, o: Pt, r: f64) -> Option<[Pt; 2]> {
    let [x, y] = [a[0] - o[0], a[1] - o[1]];
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-14 {
        return None;
    }
    let t = -(x * dx + y * dy) / len2;
    let dist2 = (x * dy - y * dx).powi(2) / len2;
    if dist2 >= r * r {
        return None;
    }
    let span = ((r * r - dist2) / len2).sqrt();
    let (lo, hi) = ((t - span).max(0.), (t + span).min(1.));
    (hi - lo > 1e-9).then(|| [lo, hi].map(|s| [a[0] + s * dx, a[1] + s * dy]))
}

impl Sheet {
    pub(super) fn details(&mut self, c: &Settings, f: Frame2) -> Result<()> {
        for (i, d) in c.details.iter().enumerate() {
            let letter = placed::letter(c, c.cuts.len() + i)?.to_string();
            if d.view >= 3 || d.radius <= 0. || !SIZES.contains(&d.scale) {
                return Err("Проверьте параметры выносного элемента".into());
            }
            if !f.visible[d.view] {
                continue;
            }
            if !d.fits(self.w, self.h) {
                return Err(format!(
                    "Выносной элемент {letter} заходит на рамку или основную надпись"
                )
                .into());
            }
            let o = f.point(d.view, d.center);
            let r = d.radius * f.s;
            let ratio = d.scale / f.s;
            let [x, y] = d.at;
            let project = |p: Pt| [x + (p[0] - o[0]) * ratio, y + (p[1] - o[1]) * ratio];
            let mut lines = Vec::new();
            let mut copy = |pen: u8, path: &[Pt]| {
                let mut run: Vec<Pt> = vec![];
                for w in path.windows(2) {
                    if let Some([a, b]) = clip(w[0], w[1], o, r) {
                        let a = project(a);
                        if !run.is_empty() && dimensions::distance(*run.last().unwrap(), a) > 1e-5 {
                            lines.push((pen, std::mem::take(&mut run)));
                        }
                        if run.is_empty() {
                            run.push(a);
                        }
                        run.push(project(b));
                    }
                }
                if !run.is_empty() {
                    lines.push((pen, run));
                }
            };
            for k in self.art.views[d.view].clone() {
                if self.art.locals.iter().any(|hit| hit.hatch.contains(&k)) {
                    continue;
                }
                let (pen, path) = &self.paths[k];
                copy(*pen, path);
            }
            for hit in self.art.locals.iter().filter(|hit| hit.view == d.view) {
                for line in hit.detail_hatch(ratio, (o, r))? {
                    copy(0, &line);
                }
            }
            for (pen, path) in &self.paths[self.art.axes[d.view].clone()] {
                copy(*pen, path);
            }
            if c.cut.mode != 0 && c.cut.view == d.view {
                // Regenerate hatches at paper pitch, never magnify their spacing.
                let mut scratch = Sheet::blank();
                for (rings, step, sign) in &self.art.sections {
                    scratch.hatch(rings, step / ratio, *sign, Some((o, r)))?;
                    if c.cut.mode == 1 {
                        for ring in rings {
                            copy(1, ring);
                        }
                    }
                }
                for (_, line) in &scratch.paths {
                    copy(0, line);
                }
            }
            if !lines.iter().any(|(pen, _)| *pen == 1) {
                return Err(format!("В области {letter} нет видимого контура").into());
            }
            self.paths.extend(lines);
            for ([u, v], rad) in [(o, r), (d.at, d.size())] {
                self.paths.push((
                    0,
                    (0..=144)
                        .map(|k| {
                            let a = k as f64 * std::f64::consts::TAU / 144.;
                            [u + rad * a.cos(), v + rad * a.sin()]
                        })
                        .collect(),
                ));
            }
            let [dx, dy] = d.shift;
            let length = dx.hypot(dy);
            if length < 0.01 {
                return Err("Укажите направление полки выносного элемента".into());
            }
            let [a, b] = [o[0] + r * dx / length, o[1] + r * dy / length];
            let [u, v] = [a + dx, b + dy];
            let side = if dx < 0. { -1. } else { 1. };
            if u.min(u + side * 11.) < 21.
                || u.max(u + side * 11.) > self.w - 6.
                || v < 14.
                || v > self.h - 7.
            {
                return Err("Полка выносного элемента за рамкой".into());
            }
            self.line(0, a, b, u, v);
            self.line(0, u, v, u + side * 11., v);
            self.text(u + side * 5.5, v - 4., 5., &letter);
            self.text(
                x,
                y - d.size() - 8.,
                5.,
                &format!("{letter} ({}:1)", fmt(d.scale)),
            );
        }
        Ok(())
    }
}

#[test]
fn clip_across_and_outside() {
    assert_eq!(
        clip([0., 3.], [12., 3.], [6., 3.], 3.),
        Some([[3., 3.], [9., 3.]])
    );
    assert!(clip([0., 5.], [12., 5.], [6., 3.], 1.).is_none());
}
