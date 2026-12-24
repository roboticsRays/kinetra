use super::*;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub(super) enum Mode {
    Fix,
    Horizontal,
    Vertical,
    Dx,
    Dy,
    Distance,
    Parallel,
    Perpendicular,
    Equal,
}
use Mode::*;
impl Mode {
    fn label(self) -> &'static str {
        match self {
            Fix => "Фиксация",
            Horizontal => "Горизонталь",
            Vertical => "Вертикаль",
            Dx => "Размер U",
            Dy => "Размер V",
            Distance => "Длина",
            Parallel => "Параллельность",
            Perpendicular => "Перпендикулярность",
            Equal => "Равная длина",
        }
    }
    fn pair(self) -> bool {
        matches!(self, Parallel | Perpendicular | Equal)
    }
    fn dimension(self) -> bool {
        matches!(self, Dx | Dy | Distance)
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub(super) struct Rule {
    pub(super) mode: Mode,
    pub(super) a: usize,
    pub(super) b: usize,
    pub(super) value: Pt,
}
impl Rule {
    fn equation(&self, p: &[Pt]) -> Result<([(usize, Pt); 4], f64)> {
        let r = self;
        let n = p.len();
        let (a, b) = (r.a, r.b);
        let mut g = [(a, [0.; 2]); 4];
        let e = if r.mode.pair() {
            let (i, j) = ((a + 1) % n, (b + 1) % n);
            let u = diff(p[i], p[a]);
            let v = diff(p[j], p[b]);
            if length(u).min(length(v)) < 1e-9 {
                return Err("Нулевая длина стороны".into());
            }
            let (du, dv, res) = match r.mode {
                Parallel => ([v[1], -v[0]], [-u[1], u[0]], u[0] * v[1] - u[1] * v[0]),
                Perpendicular => (v, u, u[0] * v[0] + u[1] * v[1]),
                _ => (unit(u), neg(unit(v)), length(u) - length(v)),
            };
            g = [(a, neg(du)), (i, du), (b, neg(dv)), (j, dv)];
            res
        } else {
            let d = diff(p[b], p[a]);
            let (grad, res) = match r.mode {
                Horizontal => ([0., 1.], d[1]),
                Vertical => ([1., 0.], d[0]),
                Dx => ([1., 0.], d[0] - r.value[0]),
                Dy => ([0., 1.], d[1] - r.value[0]),
                _ => (
                    if length(d) < 1e-12 { [1., 0.] } else { unit(d) },
                    length(d) - r.value[0],
                ),
            };
            g[0] = (a, neg(grad));
            g[1] = (b, grad);
            res
        };

        Ok((g, e))
    }
    pub(super) fn valid_for(&self, n: usize) -> bool {
        self.a < n && self.b < n && (!self.mode.pair() || n >= 3)
    }
    pub(super) fn transform(&mut self, axis: usize, sign: f64, offset: f64) {
        if self.mode == Fix {
            self.value[axis] = sign * self.value[axis] + offset
        }
        if self.mode == [Dx, Dy][axis] {
            self.value[0] *= sign
        }
    }
    fn title(&self) -> String {
        let a = self.a + 1;
        let b = self.b + 1;
        let what = self.mode.label();
        match self.mode {
            Fix => format!("{what} {a}"),
            m if m.pair() => format!("{what} {a} / {b}"),
            m if m.dimension() => format!("{what} {a}–{b}  {:.3}", self.value[0]),
            _ => format!("{what} {a}–{b}"),
        }
    }
}
fn diff(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn length(v: Pt) -> f64 {
    v[0].hypot(v[1])
}
fn neg(v: Pt) -> Pt {
    [-v[0], -v[1]]
}
fn unit(v: Pt) -> Pt {
    let l = length(v).max(1e-12);
    [v[0] / l, v[1] / l]
}

impl Profile {
    // Rank of the local constraint Jacobian, with two rows per fixed vertex.
    pub(super) fn freedom(&self) -> Option<(usize, usize)> {
        use std::collections::BTreeMap;
        let mut basis: BTreeMap<usize, BTreeMap<usize, f64>> = BTreeMap::new();
        let mut redundant = 0;
        for r in &self.rules {
            let rows = if r.mode == Fix {
                vec![
                    BTreeMap::from([(2 * r.a, 1.)]),
                    BTreeMap::from([(2 * r.a + 1, 1.)]),
                ]
            } else {
                let mut row = BTreeMap::new();
                for (i, v) in r.equation(&self.points).ok()?.0 {
                    for k in 0..2 {
                        *row.entry(2 * i + k).or_insert(0.) += v[k];
                    }
                }
                vec![row]
            };
            for mut row in rows {
                loop {
                    row.retain(|_, v| v.abs() > 1e-9);
                    let Some((&col, &coeff)) = row.first_key_value() else {
                        redundant += 1;
                        break;
                    };
                    if let Some(base) = basis.get(&col) {
                        for (k, v) in base {
                            *row.entry(*k).or_default() -= coeff * v;
                        }
                        row.remove(&col);
                    } else {
                        for v in row.values_mut() {
                            *v /= coeff;
                        }
                        basis.insert(col, row);
                        break;
                    }
                }
            }
        }
        Some((self.points.len() * 2 - basis.len(), redundant))
    }

    pub(super) fn check_rules(&self) -> Result<()> {
        if self.rules.is_empty() {
            return Ok(());
        }
        let mut s = self.clone();
        s.solve(None)?;
        if s.points
            .iter()
            .zip(&self.points)
            .any(|(&a, &b)| length(diff(a, b)) > 1e-6)
        {
            return Err("Координаты не удовлетворяют ограничениям".into());
        }
        Ok(())
    }
    // Project each scalar residual onto its free coordinates. Shared vertices
    // of adjacent edges must accumulate both derivatives before projection.
    fn solve(&mut self, drag: Option<usize>) -> Result<()> {
        let n = self.points.len();
        if self.rules.len() > 256 || n > 512 {
            return Err("Превышен предел эскиза".into());
        }
        let mut fixed = vec![None; n];
        let mut p = self.points.clone();
        for r in &self.rules {
            if r.a >= n
                || r.b >= n
                || !r.value.iter().all(|v| v.is_finite())
                || (r.mode != Fix && r.a == r.b)
                || (r.mode == Distance && r.value[0] <= 0.)
                || (r.mode.pair() && (self.tool != Tool::Poly || n < 3))
            {
                return Err("Проверьте номера точек и размер".into());
            }
            if r.mode == Fix {
                if fixed[r.a].is_some_and(|v| v != r.value) {
                    return Err("Несовместимые фиксации".into());
                }
                fixed[r.a] = Some(r.value);
                p[r.a] = r.value;
            }
        }
        if let Some(i) = drag {
            fixed[i] = Some(p[i])
        }
        for _ in 0..400 {
            let mut max_err = 0f64;
            for r in &self.rules {
                if r.mode == Fix {
                    continue;
                }
                let (mut g, e) = r.equation(&p)?;
                if !e.is_finite() {
                    return Err("Некорректный размер".into());
                }
                max_err = max_err.max(e.abs());
                if e.abs() < 1e-10 {
                    continue;
                }
                for k in 0..4 {
                    if fixed[g[k].0].is_some() {
                        g[k].1 = [0.; 2];
                        continue;
                    }
                    for j in 0..k {
                        if g[k].0 == g[j].0 {
                            for axis in 0..2 {
                                g[j].1[axis] += g[k].1[axis]
                            }
                            g[k].1 = [0.; 2];
                            break;
                        }
                    }
                }
                let norm: f64 = g.iter().map(|(_, v)| v[0] * v[0] + v[1] * v[1]).sum();
                if norm > 1e-20 {
                    for (idx, v) in g {
                        for t in 0..2 {
                            p[idx][t] -= e * v[t] / norm
                        }
                    }
                }
            }
            if max_err < 1e-8 && p.iter().flatten().all(|x| x.is_finite() && x.abs() < 1e7) {
                self.points = p;
                return Ok(());
            }
        }
        Err("Конфликт или нет сходимости. Проверьте размеры и фиксации.".into())
    }
}
#[derive(Default)]
pub(super) struct Selection {
    pub a: usize,
    pub b: usize,
    pub error: String,
    pub next: bool,
}
impl Draft {
    pub(super) fn constrain_edit(&mut self, before: Vec<Pt>) {
        if self.spec.rules.is_empty() || self.spec.points == before {
            return;
        }
        let moved = before
            .iter()
            .zip(&self.spec.points)
            .position(|(a, b)| a != b);
        if let Some(i) = moved
            && self.spec.rules.iter().any(|r| r.mode == Fix && r.a == i)
        {
            self.spec.points = before;
            self.pick.error = "Точка зафиксирована".into();
            return;
        }
        match self.spec.solve(moved) {
            Ok(()) => self.pick.error.clear(),
            Err(e) => {
                self.pick.error = e.to_string();
                self.spec.points = before;
            }
        }
    }
    fn update_rules(&mut self, rules: Vec<Rule>) {
        let prev = std::mem::replace(&mut self.spec.rules, rules);
        match self.spec.solve(None) {
            Ok(()) => self.pick.error.clear(),
            Err(e) => {
                self.spec.rules = prev;
                self.pick.error = e.to_string()
            }
        }
    }
    pub(super) fn rule_panel(&mut self, ui: &mut Ui) {
        let n = self.spec.points.len();
        if n == 0 {
            return;
        }
        ui.separator();
        heading(ui, "ОГРАНИЧЕНИЯ");
        if let Some((free, extra)) = self.spec.freedom() {
            ui.colored_label(
                if free == 0 { ui.colors().accent } else { ui.colors().accent },
                format!("Степеней свободы точек · {free}"),
            );
            if extra > 0 {
                ui.small(format!("Зависимых уравнений · {extra}"));
            }
        }
        self.pick.a = self.pick.a.min(n - 1);
        self.pick.b = self.pick.b.min(n - 1);
        if n > 1 && self.pick.a == self.pick.b {
            self.pick.b = (self.pick.a + 1) % n
        }
        ui.horizontal(|ui| {
            for (label, k) in [("A", &mut self.pick.a), ("B", &mut self.pick.b)] {
                let mut value = *k + 1;
                ui.label(label);
                ui.add(DragValue::new(&mut value).range(1..=n));
                *k = value - 1;
            }
        });
        let (a, b) = (self.pick.a, self.pick.b);
        let v = self.spec.points[a];
        let d = diff(self.spec.points[b], v);
        let mut rules = self.spec.rules.clone();
        ui.horizontal_wrapped(|ui| {
            for mode in [
                Fix,
                Horizontal,
                Vertical,
                Dx,
                Dy,
                Distance,
                Parallel,
                Perpendicular,
                Equal,
            ] {
                if mode != Fix && n < 2 {
                    continue;
                }
                if mode.pair() && (!self.closed || self.spec.tool != Tool::Poly) {
                    continue;
                }
                if matches!(mode, Horizontal | Vertical) && self.spec.tool == Tool::Rect {
                    continue;
                }
                let label = if mode == Distance && self.spec.tool == Tool::Circle {
                    "Радиус"
                } else {
                    mode.label()
                };
                if ui.small_button(label).clicked() {
                    let value = match mode {
                        Fix => v,
                        Dx => [d[0], 0.],
                        Dy => [d[1], 0.],
                        Distance => [length(d), 0.],
                        _ => [0.; 2],
                    };
                    let rule = Rule {
                        a,
                        b: if mode == Fix { a } else { b },
                        mode,
                        value,
                    };
                    if !rules.contains(&rule) {
                        rules.push(rule)
                    }
                }
            }
        });
        ui.small("A и B — номера точек. Для пары сторон укажите их начальные вершины. U, V — оси эскиза.");
        let mut remove = None;
        for (i, r) in rules.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("×").clicked() {
                        remove = Some(i)
                    }
                    if r.mode.dimension() {
                        ui.small(format!(
                            "{} {}–{}",
                            if self.spec.tool == Tool::Circle && r.mode == Distance {
                                "R"
                            } else {
                                r.mode.label()
                            },
                            r.a + 1,
                            r.b + 1
                        ));
                        ui.add(DragValue::new(&mut r.value[0]).speed(0.1).suffix(" мм"));
                    } else {
                        ui.small(r.title());
                    }
                });
            });
        }
        if let Some(i) = remove {
            rules.remove(i);
        }
        if rules != self.spec.rules {
            self.update_rules(rules)
        }
        if !self.pick.error.is_empty() {
            ui.colored_label(ui.colors().error, &self.pick.error);
        }
    }
    pub(super) fn marks(&self, paint: &Painter, c: Pos2) {
        for (k, r) in self.spec.rules.iter().enumerate() {
            let a = self.screen(c, self.spec.points[r.a]);
            let b = self.screen(c, self.spec.points[r.b]);
            let pos = if r.mode == Fix {
                a + vec2(-10., 16.)
            } else {
                a.lerp(b, 0.5) + vec2(0., 18. * (k % 3) as f32)
            };
            let text = match r.mode {
                Fix => "Ф".into(),
                Horizontal => "Г".into(),
                Vertical => "В".into(),
                Parallel => "∥".into(),
                Perpendicular => "⊥".into(),
                Equal => "=".into(),
                _ => format!(
                    "{} {:.2}",
                    if r.mode == Distance && self.spec.tool == Tool::Circle {
                        "R"
                    } else {
                        r.mode.label()
                    },
                    r.value[0]
                ),
            };
            paint.text(
                pos,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(13.),
                Color32::from_rgb(127, 52, 162),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(mode: Mode, a: usize, b: usize, x: f64) -> Rule {
        Rule {
            mode,
            a,
            b,
            value: [x, 0.],
        }
    }
    #[test]
    fn dimensions_and_conflict() {
        let mut d = Draft::new(
            Profile {
                points: vec![[0., 0.], [8., 8.]],
                tool: Tool::Rect,
                ..Default::default()
            },
            None,
        );
        d.track(false);
        d.update_rules(vec![
            rule(Fix, 0, 0, 0.),
            rule(Dx, 0, 1, 25.),
            rule(Dy, 0, 1, 10.),
        ]);
        assert_eq!(d.spec.points[1], [25., 10.]);
        let mut rules = d.spec.rules.clone();
        rules.push(rule(Dx, 0, 1, 20.));
        d.update_rules(rules);
        assert!(!d.pick.error.is_empty());
        assert_eq!(d.spec.rules.len(), 3);
        assert_eq!(d.spec.points[1], [25., 10.]);
        d.rewind(false);
        assert_eq!(d.spec.points[1], [8., 8.]);
        d.rewind(true);
        assert_eq!(d.spec.points[1], [25., 10.]);
        d.back();
        assert_eq!(d.spec.rules.len(), 1);
    }
    #[test]
    fn geometric_relations() {
        for mode in [Parallel, Perpendicular, Equal] {
            let mut s = Profile {
                points: vec![[0., 0.], [8., 1.], [9., 6.], [1., 8.]],
                rules: vec![rule(mode, 0, if mode == Parallel { 2 } else { 1 }, 0.)],
                ..Default::default()
            };
            s.solve(None).unwrap();
            let p = s.points;
            let a = diff(p[1], p[0]);
            let b = diff(p[2], p[1]);
            let c = diff(p[3], p[2]);
            assert!(
                match mode {
                    Parallel => (a[0] * c[1] - a[1] * c[0]).abs(),
                    Perpendicular => (a[0] * b[0] + a[1] * b[1]).abs(),
                    _ => (length(a) - length(b)).abs(),
                } < 1e-7
            );
        }
    }
    #[test]
    fn resize_closed_polygon() {
        let mut f: File =
            serde_json::from_str(include_str!("../../../../examples/assembly.sldrcad")).unwrap();
        let s = &mut f.sketches[0];
        assert_eq!(s.freedom(), Some((0, 0)));
        s.rules[5].value[0] = 58.;
        s.solve(None).unwrap();
        assert!((s.make().unwrap().volume - 58. * 24. * 4.).abs() < 1e-4);
    }
}
