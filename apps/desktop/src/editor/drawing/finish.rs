//! Mechanical sheet presentation. All coordinates and drawing weights are in mm.
use super::*;
use std::ops::Range;

pub(super) const FRAME_INK: Color32 = Color32::from_rgb(0, 100, 148);
pub(super) const SKEW: f64 = 0.2679491924311227; // tan 15°

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Finish {
    pub inclined: bool,
    pub registers: bool,
    pub duplicate: bool,
    pub blue: bool,
    pub assembly: Option<bool>,
}
impl Default for Finish {
    fn default() -> Self {
        Self {
            inclined: true,
            registers: true,
            duplicate: true,
            blue: false,
            assembly: None,
        }
    }
}
impl Finish {
    pub fn standard(&self) -> bool {
        *self == Self::default()
    }
    pub fn panel(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.inclined, "Наклон 75°");
            ui.checkbox(&mut self.registers, "Боковые графы");
            ui.checkbox(&mut self.duplicate, "Повтор обозначения");
        });
        ui.checkbox(&mut self.blue, "Синяя рамка в PDF и SVG")
            .on_hover_text(
                "При выключенном флажке экспорт монохромный. На экране рамка всегда синяя.",
            );
        ui.horizontal_wrapped(|ui| {
            ui.label("Чертёж");
            ui.selectable_value(&mut self.assembly, None, "Авто")
                .on_hover_text("Для одного тела — деталь, для нескольких видимых тел — сборка");
            ui.selectable_value(&mut self.assembly, Some(false), "Деталь");
            ui.selectable_value(&mut self.assembly, Some(true), "Сборка");
        });
    }
}

#[derive(Default)]
pub(super) struct Artwork {
    pub finish: Finish,
    pub cuts: Vec<placed::Hit>,
    pub locals: Vec<local::Hit>,
    pub frame_end: usize,
    pub reversed: Option<usize>,
    pub views: [Range<usize>; 3],
    pub axes: [Range<usize>; 3],
    pub hatch: Range<usize>,
    pub arrows: Vec<[Pt; 3]>,
    pub sections: Vec<(Vec<Vec<Pt>>, f64, f64)>,
}

impl Sheet {
    pub(super) fn skew(&self) -> f64 {
        if self.frame.is_some() && self.art.finish.inclined {
            SKEW
        } else {
            0.
        }
    }
    pub(super) fn blue_line(&self, index: usize) -> bool {
        self.art.finish.blue && index < self.art.frame_end
    }
    // Reference and inventory registers live in the 20 mm binding margin.
    pub(super) fn registers(&mut self, code: &str) {
        if self.art.finish.registers {
            let margin_bottom = self.h - 5.;
            let mut column = |mut bottom: f64, fields: &[(f64, &str)]| {
                for &(h, label) in fields {
                    let top = bottom - h;
                    self.line(1, 8., top, 20., top);
                    self.line(1, 8., top, 8., bottom);
                    self.line(0, 13., top, 13., bottom);
                    self.texts
                        .push(([10.5, top + h / 2.], 2.5, label.into(), true));
                    bottom = top;
                }
            };
            column(
                margin_bottom,
                &[
                    (25., "Инв. № подл."),
                    (35., "Подп. и дата"),
                    (25., "Взам. инв. №"),
                    (25., "Инв. № дубл."),
                    (35., "Подп. и дата"),
                ],
            );
            column(125., &[(60., "Справ. №"), (60., "Перв. примен.")]);
            self.line(1, 8., 125., 20., 125.);
            self.line(1, 8., self.h - 5., 20., self.h - 5.);
        }
        if self.art.finish.duplicate && !code.trim().is_empty() {
            self.line(1, 20., 19., 90., 19.);
            self.line(1, 90., 5., 90., 19.);
            self.art.reversed = Some(self.texts.len());
            self.cell(55., 12., 65., 5., code);
        }
        self.text(self.w - 80., self.h - 2.5, 2.5, "Копировал");
        self.art.frame_end = self.paths.len();
    }
    // Solid arrowheads are independent of the line pen. Do not turn
    // them into contours or snap candidates when editing the model.
    pub(super) fn head(&mut self, tip: Pt, tail: Pt, length: f64, half: f64) {
        let len = dimensions::distance(tip, tail);
        if len < 0.0001 {
            return;
        }
        let (u, v) = ((tail[0] - tip[0]) / len, (tail[1] - tip[1]) / len);
        let x = tip[0] + u * length;
        let y = tip[1] + v * length;
        self.art.arrows.push([
            tip,
            [x - v * half, y + u * half],
            [x + v * half, y - u * half],
        ]);
    }
    // A circular end view also determines the axis in both adjacent views.
    pub(super) fn projected_axes(
        &mut self,
        f: Frame2,
        cut: &section::Cut,
        views: &[solidarcad_step::Projection],
    ) {
        let mut round = [false; 3];
        for (i, view) in views.iter().enumerate() {
            let [[l, t], [r, b]] = f.bounds(i);
            round[i] = view.circles.iter().any(|&(pt, radius)| {
                let [x, y] = f.point(i, pt);
                [x - l, r - x, y - t, b - y]
                    .iter()
                    .all(|d| (d - radius * f.s).abs() < 0.002)
            });
        }
        for i in 0..3 {
            let start = self.paths.len();
            if cut.mode > 0 && cut.view == i {
                self.bore_axes(f, i, cut.level);
            }
            self.art.axes[i] = start..self.paths.len();
            if !f.visible[i] || round[i] {
                continue;
            }
            let [[l, t], [r, b]] = f.bounds(i);
            for (v, vertical) in match i {
                0 => [(1, true), (2, false)],
                1 => [(0, true), (2, false)],
                _ => [(0, false), (1, true)],
            } {
                if !round[v] {
                    continue;
                }
                let (x, y) = ((l + r) * 0.5, (t + b) * 0.5);
                for sign in [-1., 1.] {
                    if vertical {
                        self.line(3, x, y, x, y + sign * ((b - t) * 0.5 + 3.));
                    } else {
                        self.line(3, x, y, x + sign * ((r - l) * 0.5 + 3.), y);
                    }
                }
            }
            self.art.axes[i].end = self.paths.len();
        }
    }

    // A circular hole appears in a longitudinal cut as two parallel
    // generators. Only draw its axis when both survive clipping.
    fn bore_axes(&mut self, f: Frame2, i: usize, level: f64) {
        let [[l, t], [r, b]] = f.bounds(i);
        let mut seen: Vec<(bool, f64, Pt)> = Vec::new();
        for j in 0..self.rounds.len() {
            let (view, [u, v], radius) = self.rounds[j];
            // Project XZ, XY and (-Y,Z) onto the cutting plane.
            let (normal, point, vertical) = match (i, view) {
                (0, 1) => (v, [u, 0.], true),
                (0, 2) => (-u, [0., v], false),
                (1, 0) => (v, [u, 0.], true),
                (1, 2) => (v, [0., -u], false),
                (2, 0) => (u, [0., v], false),
                (2, 1) => (u, [-v, 0.], true),
                _ => continue,
            };
            if (normal - level).abs() > 0.001 {
                continue;
            }
            let [x, y] = f.point(i, point);
            let (at, mid) = if vertical {
                (x, (l + r) * 0.5)
            } else {
                (y, (t + b) * 0.5)
            };
            // The main axis is drawn across the complete part.
            if (at - mid).abs() < 0.002 {
                continue;
            }
            for span in self.generators(i, vertical, at, radius * f.s) {
                if seen.iter().any(|&(dir, p, ab)| {
                    dir == vertical
                        && (at - p).abs() < 0.002
                        && dimensions::distance(ab, span) < 0.002
                }) {
                    continue;
                }
                seen.push((vertical, at, span));
                let [a, b] = span;
                if vertical {
                    self.line(3, at, a - 2., at, b + 2.);
                } else {
                    self.line(3, a - 2., at, b + 2., at);
                }
            }
        }
    }

    /// Intervals bounded by opposite visible edges, in paper coordinates.
    pub(super) fn generators(&self, view: usize, vertical: bool, at: f64, radius: f64) -> Vec<Pt> {
        generator_spans(
            self.paths[self.art.views[view].clone()]
                .iter()
                .filter(|(pen, _)| *pen == 1)
                .map(|(_, path)| path.as_slice()),
            vertical,
            at,
            radius,
            2.,
        )
    }
}

pub(super) fn generator_spans<'a>(
    paths: impl Iterator<Item = &'a [Pt]>,
    vertical: bool,
    at: f64,
    radius: f64,
    min_length: f64,
) -> Vec<Pt> {
    let mut edges = [vec![], vec![]];
    let axis = usize::from(!vertical);
    for path in paths {
        for seg in path.windows(2) {
            let [a, b] = [seg[0][axis], seg[1][axis]];
            let [h, k] = [seg[0][1 - axis], seg[1][1 - axis]];
            if (a - b).abs() > 0.002 || (h - k).abs() < min_length {
                continue;
            }
            for (j, w) in [at - radius, at + radius].into_iter().enumerate() {
                if (a - w).abs() < 0.002 {
                    edges[j].push([h.min(k), h.max(k)]);
                }
            }
        }
    }
    let [mut left, right] = edges;
    left.retain(|a| right.iter().any(|b| dimensions::distance(*a, *b) < 0.002));
    left
}
