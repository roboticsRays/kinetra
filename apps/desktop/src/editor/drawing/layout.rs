use super::*;
use section::Frame2;
use solidarcad_step::Projection;
use std::rc::Weak;

const GAPS: Pt = [48., 36.];
pub(super) const NAMES: [&str; 3] = ["Спереди", "Сверху", "Слева"];

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Placement {
    pub top_view: bool,
    pub left_view: bool,
    // Paper offsets of the aligned group and of the two dependent views.
    pub shift: Pt,
    pub spacing: Pt,
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            top_view: true,
            left_view: true,
            shift: [0.; 2],
            spacing: GAPS,
        }
    }
}
impl Placement {
    pub fn reset(&mut self) {
        self.shift = [0.; 2];
        self.spacing = GAPS;
    }
}
impl Frame2 {
    pub fn bounds(self, i: usize) -> [Pt; 2] {
        let [x, y] = match i {
            1 => [self.l, self.t],
            2 => [self.side, self.top],
            _ => [self.l, self.top],
        };
        let w = if i == 2 {
            self.dy * self.s
        } else {
            self.r - self.l
        };
        let h = if i == 1 { self.dy } else { self.dz } * self.s;
        [[x, y], [x + w, y + h]]
    }
    pub fn hit(self, [x, y]: Pt, tol: f64) -> Option<usize> {
        (0..3).find(|&i| {
            let [[l, t], [r, b]] = self.bounds(i);
            self.visible[i] && x >= l - tol && x <= r + tol && y >= t - tol && y <= b + tol
        })
    }
    pub fn model(self, i: usize, [x, y]: Pt) -> Pt {
        let [a, b] = self.bounds(i)[0];
        let u = if i == 2 { -self.y1 } else { self.x0 };
        let v = if i == 1 { self.y1 } else { self.z1 };
        [u + (x - a) / self.s, v - (y - b) / self.s]
    }
}

// Reuse the kernel result for changes to lettering, scale, annotations or layout.
// Weak references distinguish geometry revisions without retaining old bodies.
#[derive(Default)]
pub(super) struct Projections {
    parts: Vec<Weak<Part>>,
    views: Vec<Projection>,
    pub(super) cuts: placed::Cache,
    all: bool,
}
impl Projections {
    pub fn get(&mut self, d: &Document, c: &Settings) -> Result<Vec<Projection>> {
        let parts: Vec<_> = d
            .parts
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                if c.all {
                    !d.hidden.contains(i)
                } else {
                    Some(*i) == d.selected
                }
            })
            .map(|(_, p)| p)
            .collect();
        if parts.is_empty() {
            return Err("Нет видимых тел".into());
        }
        if self.all != c.all
            || self.parts.len() != parts.len()
            || !self
                .parts
                .iter()
                .zip(&parts)
                .all(|(a, b)| a.as_ptr() == Rc::as_ptr(b))
        {
            self.views = solidarcad_step::views(
                &parts.iter().map(|p| p.body()).collect::<Result<Vec<_>>>()?,
            )?;
            self.all = c.all;
            self.cuts = placed::Cache::new(&self.views);
            self.parts = parts.into_iter().map(Rc::downgrade).collect();
        }
        Ok(self.views.clone())
    }
}
fn range(view: &Projection, axis: usize) -> [f64; 2] {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in view.paths.iter().flat_map(|(_, p)| p).map(|p| p[axis]) {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    // A sampled arc may miss its quadrant. Use the analytic radius as well.
    for (p, r) in &view.circles {
        lo = lo.min(p[axis] - r);
        hi = hi.max(p[axis] + r);
    }
    [lo, hi]
}
pub(super) fn arrange(
    views: &[Projection],
    c: &Settings,
    w: f64,
    h: f64,
) -> Result<(Frame2, &'static str)> {
    let [x0, x1] = range(&views[0], 0);
    let [z0, z1] = range(&views[0], 1);
    let [y0, y1] = range(&views[1], 1);
    let (dx, dy, dz) = (x1 - x0, y1 - y0, z1 - z0);
    let p = c.placement;
    // The cutting plane and its result must both be on the sheet.
    let top_view = p.top_view || c.cut.mode != 0;
    let left_view = p.left_view || (c.cut.mode != 0 && c.cut.view == 2);
    let visible = [true, top_view, left_view];
    let [gx, gy] = p.spacing.map(|g| g.clamp(15., 300.));
    let cols = if left_view { dy } else { 0. };
    let rows = if top_view { dy } else { 0. };
    let extra_x = if left_view { gx } else { 0. };
    let extra_y = if top_view { gy } else { 0. };
    let border = if c.dims || c.cut.mode > 0 { 21. } else { 7. };
    let right = if c.diameters
        && views
            .iter()
            .enumerate()
            .any(|(i, v)| visible[i] && !v.circles.is_empty())
    {
        32.
    } else {
        12.
    };
    let area = [20. + border, 5. + border, w - 5. - right, h - 78.];
    let aw = area[2] - area[0];
    let ah = area[3] - area[1];
    // On A3 the area to the left of the title block can accommodate
    // the lower view and its dimensions. Only use it to gain a scale step.
    let beside_stamp = |scale: f64| {
        let needed = (dz + rows) * scale + extra_y;
        top_view
            && !c.a4
            && needed > ah + 1e-8
            && needed <= h - 24. - area[1]
            && dz * scale + extra_y <= ah
            && area[0] + dx * scale + 27. <= w - 190.
    };
    let (label, s) = SCALES
        .iter()
        .enumerate()
        .skip(1)
        .find(|(i, (_, s))| {
            (c.scale == 0 || c.scale == *i)
                && (dx + cols) * s + extra_x <= aw + 1e-8
                && ((dz + rows) * s + extra_y <= ah + 1e-8 || beside_stamp(*s))
        })
        .map(|(_, item)| *item)
        .ok_or("Виды не помещаются. Выберите автомасштаб, уменьшите интервалы или выберите А3.")?;
    // Keep the main view fixed when only the spacing is edited.
    let origin = |axis: usize, space: f64, length: f64, gap: f64| {
        let free = (space - length * s - gap).max(0.);
        let baseline = if gap > 0. { gap - GAPS[axis] } else { 0. };
        area[axis] + ((free + baseline) * 0.5 + p.shift[axis]).clamp(0., free)
    };
    let mut l = origin(0, aw, dx + cols, extra_x);
    let mut top = origin(1, ah, dz + rows, extra_y);
    if beside_stamp(s) {
        l = l.min(w - 190. - 27. - dx * s);
        top = origin(1, h - 24. - area[1], dz + rows, extra_y).min(area[3] - dz * s);
    }
    // Leave room for the repeated designation above the first extension.
    let limit = if beside_stamp(s) { h - 24. } else { area[3] };
    if c.finish.duplicate
        && l < 92.
        && c.dims
        && top < 38.
        && 38. + (dz + rows) * s + extra_y <= limit
    {
        top = 38.;
    }
    let r = l + dx * s;
    Ok((
        Frame2 {
            l,
            top,
            r,
            side: r + gx,
            t: top + dz * s + gy,
            x0,
            y1,
            z1,
            s,
            dy,
            dz,
            visible,
        },
        label,
    ))
}
