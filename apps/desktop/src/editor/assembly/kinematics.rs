//! Close kinematic loops in joint coordinates. A spanning tree places each
//! movable body once. Every other edge must predict exactly the same frame.
//! Only the numerical frames and coordinates are touched during iteration.
use super::*;
use mechanism::AxisId;

pub(super) type MotionStep<'a> = (&'a Document, &'a Document, &'a [(AxisId, f64)]);

#[derive(Debug)]
struct Unreachable;
impl std::fmt::Display for Unreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Положение недостижимо. Проверьте ход, углы и закрепления механизма.")
    }
}
impl std::error::Error for Unreachable {}

impl Mate {
    pub(super) fn kinematic_edge(&self) -> bool {
        !self.disabled && (self.kind.is_pair() || matches!(self.kind, Rigid | Parent))
    }

    fn independent_axes(&self) -> usize {
        if !self.kind.is_pair() {
            0
        } else if self.is_screw() {
            1
        } else {
            self.kind.coordinate_count()
        }
    }

    pub(super) fn assign(&mut self, values: V) {
        let mut plan = Plan {
            values,
            limits: self.ranges(),
            screw: self.info.screw,
        };
        if let Some(lead) = plan.screw {
            plan.values[1] = lead.angle(values[0]);
        }
        self.value = values[0];
        self.info.rotation = plan.rotation(self.kind);
        self.info.plane = self.info.plane.map(|p| p.with_plan(plan));
        self.info.ball = self.info.ball.map(|b| b.with_plan(plan));
    }
}

struct Edge {
    body: usize,
    slot: usize,
    mate: Mate,
}

impl Edge {
    fn relative(&self) -> Pose {
        self.mate
            .info
            .mount
            .as_ref()
            .map_or(self.mate.relative, |a| a.apply(&self.mate))
    }
}

struct Network {
    poses: Vec<Pose>,
    edges: Vec<Edge>,
    // true when walking from the support to the moving component
    walk: Vec<(usize, bool)>,
    closures: Vec<usize>,
    // Two explicitly geared coordinates can also be passive members of a loop.
    links: Vec<((usize, usize), (usize, usize), f64, f64)>,
}

struct Variable {
    edge: usize,
    axis: usize,
    range: Limits,
}

impl Document {
    // A fast pointer move can cross a passive stop in one frame. Approach
    // the stop from the last accepted pose. Typed values remain exact.
    pub(super) fn drag_axis(&self, previous: &Self, axis: AxisId, target: f64) -> Result<Self> {
        let sample = |v| self.sample_segment(previous, &[(axis, v)]);
        let failure = match sample(target) {
            Err(error) if error.is::<Unreachable>() => error,
            other => return other,
        };
        let mut lo = previous.coordinate(axis);
        let mut hi = target;
        let mut best = None;
        for _ in 0..8 {
            if (hi - lo).abs() < 0.001 {
                break;
            }
            let mid = (lo + hi) * 0.5;
            match sample(mid) {
                Ok(d) => {
                    best = Some(d);
                    lo = mid;
                }
                Err(e) if e.is::<Unreachable>() => hi = mid,
                Err(e) => return Err(e),
            }
        }
        best.ok_or(failure)
    }

    pub(super) fn solve_kinematics(&mut self, motion: Option<MotionStep<'_>>) -> Result<Vec<bool>> {
        // Most assemblies are ordered from parent to child. No second
        // parent, reverse edge or fixed endpoint means no loop can exist.
        if self.parts.iter().enumerate().all(|(i, p)| {
            let mut active = p.spec.component.mates.iter().filter(|m| m.kinematic_edge());
            active
                .next()
                .is_none_or(|m| m.target < i && active.next().is_none() && !self.grounded(i))
        }) {
            return Ok(Vec::new());
        }
        let n = self.parts.len();
        let mut adjacent = vec![Vec::new(); n];
        let mut edges = Vec::new();
        let mut outgoing = vec![0usize; n];
        for (i, p) in self.parts.iter().enumerate() {
            for (k, m) in p.spec.component.mates.iter().enumerate() {
                if !m.kinematic_edge() {
                    continue;
                }
                if m.target >= n || m.target == i {
                    return Err("Некорректная ссылка сопряжения".into());
                }
                adjacent[i].push(edges.len());
                adjacent[m.target].push(edges.len());
                outgoing[i] += 1;
                edges.push((i, k, m.target));
            }
        }
        if edges.is_empty() {
            return Ok(Vec::new());
        }
        let mut solved = vec![false; n];
        let mut visited = vec![false; n];
        let mut used = vec![false; edges.len()];
        // A propagated input is prescribed at both ends of a motion link.
        // Once these inputs are known, disconnected mechanisms have
        // independent unknowns. Keep a single system for passive links.
        let coupled = self.views.mechanism.links.iter().any(|link| {
            link.ends.iter().any(|ch| {
                let Some((original, _, requested)) = motion else {
                    return true;
                };
                let Some(id) = ch.resolve(self) else {
                    return true;
                };
                ch.resolve(original) != Some(id)
                    || ((self.coordinate(id) - original.coordinate(id)).abs() <= 1e-10
                        && !requested.iter().any(|&(axis, _)| axis == id))
            })
        });
        #[cfg(test)]
        let coupled = coupled || BANK_VARIANT.get() != "current";
        let mut completed = Vec::new();
        let mut network = Network {
            poses: self.parts.iter().map(|p| p.spec.component.pose).collect(),
            edges: Vec::new(),
            walk: Vec::new(),
            closures: Vec::new(),
            links: Vec::new(),
        };
        for seed in 0..n {
            if adjacent[seed].is_empty() || visited[seed] {
                continue;
            }
            let mut rows = vec![seed];
            visited[seed] = true;
            let mut cursor = 0;
            let mut degree = 0;
            while cursor < rows.len() {
                let i = rows[cursor];
                cursor += 1;
                degree += outgoing[i];
                for &e in &adjacent[i] {
                    let (a, _, b) = edges[e];
                    let other = if i == a { b } else { a };
                    if !visited[other] {
                        visited[other] = true;
                        rows.push(other);
                    }
                }
            }
            // The common case (one parent per component, no closure) stays
            // on the existing direct solver, including ordinary rigid groups.
            let mut roots: Vec<_> = rows.iter().copied().filter(|&i| self.grounded(i)).collect();
            if degree < rows.len() && roots.len() < 2 && rows.iter().all(|&i| outgoing[i] <= 1) {
                continue;
            }
            if !rows.iter().any(|&i| {
                self.parts[i]
                    .spec
                    .component
                    .mates
                    .iter()
                    .any(|m| m.kinematic_edge() && (m.kind.is_pair() || m.info.mount.is_some()))
            }) {
                continue;
            }
            if roots.is_empty() {
                // A floating mechanism needs a reference frame, not an extra
                // physical constraint. Prefer a support that owns no joint.
                roots.push(
                    *rows
                        .iter()
                        .min_by_key(|&&i| (outgoing[i] != 0, self.parts[i].spec.model_id))
                        .unwrap(),
                );
            }
            for &i in &roots {
                solved[i] = true;
            }
            let mut cursor = 0;
            while cursor < roots.len() {
                let i = roots[cursor];
                cursor += 1;
                for &e in &adjacent[i] {
                    if std::mem::replace(&mut used[e], true) {
                        continue;
                    }
                    let (body, slot, target) = edges[e];
                    let mut mate = self.parts[body].spec.component.mates[slot].clone();
                    mate.check_limits()?;
                    if mate.kind.is_pair() && mate.info.mount.is_none() {
                        // Older face pairs encode their zero frame via two
                        // faces. Resolve it once, without changing the file.
                        mate.refresh_faces(&self.parts[body], &self.parts[target])
                            .map_err(|err|binding::mate(err,self.parts[body].spec.model_id,slot))?;
                        let a = self.parts[body].reference(mate.a, mate.axis_support(0))?;
                        let b = mate.orient_axis(
                            self.parts[target].reference(mate.b, mate.axis_support(1))?,
                        );
                        let q = mate.value;
                        mate.value = 0.;
                        mate.relative = mate.pair_pose(a, b);
                        mate.info.mount = Some(placed::Mount {
                            point: b.p,
                            normal: b.n,
                        });
                        mate.value = q;
                    }
                    let id = network.edges.len();
                    network.edges.push(Edge { body, slot, mate });
                    let other = if i == target { body } else { target };
                    if solved[other] {
                        network.closures.push(id);
                    } else {
                        solved[other] = true;
                        roots.push(other);
                        network.walk.push((id, i == target));
                    }
                }
            }
            if !coupled {
                network.solve(self, motion, false)?;
                completed.append(&mut network.edges);
                network.walk.clear();
                network.closures.clear();
            }
        }
        if !network.edges.is_empty() {
            network.solve(self, motion, true)?;
            completed = network.edges;
        }
        if completed.is_empty() {
            return Ok(Vec::new());
        }
        for e in &completed {
            let current = &self.parts[e.body].spec.component.mates[e.slot];
            let before = current.coordinates();
            let after = e.mate.coordinates();
            for j in 0..current.independent_axes() {
                if (before[j] - after[j]).abs() > 1e-12 {
                    self.set_axis((e.body, e.slot, j), after[j])?;
                }
            }
        }
        if let Some((original, _, _)) = motion
            && !self.views.mechanism.links.is_empty()
        {
            self.propagate(original)?;
        }
        for (i, &handled) in solved.iter().enumerate() {
            if !handled || self.grounded(i) {
                continue;
            }
            let p = &self.parts[i];
            let pose = network.poses[i];
            if pose != p.spec.component.pose {
                let mut spec = p.spec.clone();
                spec.component.pose = pose;
                self.parts[i] = Rc::new(p.with_local_geometry(spec)?);
            }
        }
        Ok(solved)
    }
}

impl Network {
    fn residual(&mut self) -> Vec<f64> {
        for &(id, forward) in &self.walk {
            let e = &self.edges[id];
            let (i, t) = (e.body, e.mate.target);
            let rel = e.relative();
            if forward {
                self.poses[i] = self.poses[t].compose(rel);
            } else {
                self.poses[t] = self.poses[i].compose(Pose::default().relative(rel));
            }
        }
        let mut r = Vec::with_capacity(self.closures.len() * 12 + self.links.len());
        for &id in &self.closures {
            let e = &self.edges[id];
            let expected = self.poses[e.mate.target].compose(e.relative());
            let actual = self.poses[e.body];
            r.extend(sub(expected.t, actual.t));
            // Compare the entire frame (including a half-turn), with an
            // angular weight of 50 mm per radian.
            for j in 0..3 {
                r.extend(mul(sub(expected.r[j], actual.r[j]), 50.));
            }
        }
        let q = |(e, j): (usize, usize)| self.edges[e].mate.coordinates()[j];
        for &(a, b, ratio, offset) in &self.links {
            r.push((q(b) - ratio * q(a) - offset) / ratio.abs().max(1.));
        }
        r
    }

    fn set(&mut self, edge: usize, j: usize, v: f64) {
        let m = &mut self.edges[edge].mate;
        let mut q = m.coordinates();
        q[j] = v;
        m.assign(q);
    }

    // Damped least squares chooses the nearby solution when several joints
    // can compensate for the same displacement. Never accept a stretched loop.
    fn close(&mut self, vars: &[Variable]) -> bool {
        let n = vars.len();
        let norm = |a: &[f64]| a.iter().map(|x| x * x).sum::<f64>();
        let mut damping = 1e-6;
        let mut r = self.residual();
        for _ in 0..50 {
            if r.iter().all(|v| v.abs() < 1e-9) {
                return true;
            }
            if n == 0 {
                return false;
            }
            let q: Vec<_> = vars
                .iter()
                .map(|v| self.edges[v.edge].mate.coordinates()[v.axis])
                .collect();
            let mut columns = Vec::with_capacity(n);
            for (v, &x) in vars.iter().zip(&q) {
                let h = 1e-5;
                self.set(v.edge, v.axis, x + h);
                let mut col = self.residual();
                self.set(v.edge, v.axis, x);
                for (y, b) in col.iter_mut().zip(&r) {
                    *y = (*y - b) / h;
                }
                columns.push(col);
            }
            let mut improved = false;
            for _ in 0..8 {
                let mut step = correction(&columns, &r, damping);
                // At a stop, drop outward directions and recompute the
                // correction with the remaining degrees of freedom.
                for _ in 0..n {
                    let mut blocked = false;
                    for (i, v) in vars.iter().enumerate() {
                        if step[i] != 0.
                            && v.range.clamp(q[i] + step[i]) == q[i]
                            && step[i].abs() > 1e-12
                        {
                            columns[i].fill(0.);
                            blocked = true;
                        }
                    }
                    if !blocked {
                        break;
                    }
                    step = correction(&columns, &r, damping);
                }
                let scale = step.iter().fold(1_f64, |s, v| s.max(v.abs() / 24.));
                for (i, v) in vars.iter().enumerate() {
                    self.set(v.edge, v.axis, v.range.clamp(q[i] + step[i] / scale));
                }
                let trial = self.residual();
                if norm(&trial) < norm(&r) {
                    r = trial;
                    damping = (damping * 0.15).max(1e-12);
                    improved = true;
                    break;
                }
                damping *= 10.;
            }
            if !improved {
                return false;
            }
        }
        false
    }

    fn solve(&mut self, d: &Document, motion: Option<MotionStep<'_>>, coupled: bool) -> Result<()> {
        // A saved pose, including a multi-axis revert, is already a solution.
        // Keep the authored angles and whole turns exactly as stored.
        let closed = self.residual().iter().all(|v| v.abs() < 1e-9);
        if self.closures.is_empty() || (closed && motion.is_none_or(|(_, _, axes)| axes.is_empty()))
        {
            return Ok(());
        }
        let (original, previous, requested) = motion.unwrap_or((d, d, &[]));
        let links = if coupled {
            d.views.mechanism.links.as_slice()
        } else {
            &[]
        };
        for link in links {
            let lookup = |channel: mechanism::Channel| {
                let (i, k, j) = channel.resolve(d)?;
                Some((
                    self.edges.iter().position(|e| e.body == i && e.slot == k)?,
                    j,
                ))
            };
            if let (Some(a), Some(b)) = (lookup(link.ends[0]), lookup(link.ends[1])) {
                let q = |(e, j): (usize, usize)| self.edges[e].mate.coordinates()[j];
                self.links
                    .push((a, b, link.ratio, q(b) - link.ratio * q(a)));
            }
        }
        // A rigid follower on a side branch cannot influence a closure.
        let mut needed = vec![false; d.parts.len()];
        let mut active = vec![false; self.edges.len()];
        for &id in &self.closures {
            let e = &self.edges[id];
            needed[e.body] = true;
            needed[e.mate.target] = true;
            active[id] = true;
        }
        for &(id, forward) in self.walk.iter().rev() {
            let e = &self.edges[id];
            let (child, parent) = if forward {
                (e.body, e.mate.target)
            } else {
                (e.mate.target, e.body)
            };
            if needed[child] {
                active[id] = true;
                needed[parent] = true;
            }
        }
        for &((a, _), (b, _), _, _) in &self.links {
            active[a] = true;
            active[b] = true;
        }
        let mut vars = vec![];
        let mut drives = vec![];
        let mut steps = 1;
        for (id, e) in self.edges.iter_mut().enumerate() {
            if !active[id] {
                continue;
            }
            let m = &mut e.mate;
            let old = |doc: &Document| {
                doc.parts
                    .get(e.body)?
                    .spec
                    .component
                    .mates
                    .get(e.slot)
                    .filter(|a| !a.disabled && a.kind == m.kind && a.target == m.target)
                    .map(Mate::coordinates)
            };
            let prior = old(original);
            let dest = m.coordinates();
            let mut seed = old(previous).unwrap_or(dest);
            let mut limits = m.ranges();
            if let Some(lead) = m.info.screw {
                limits[0] = lead.effective([limits[0], limits[1]])?[0];
            }
            for j in 0..m.independent_axes() {
                let range = limits[j];
                seed[j] = range.clamp(seed[j]);
                let fixed = prior.is_none_or(|q| (q[j] - dest[j]).abs() > 1e-10)
                    || requested
                        .iter()
                        .any(|&(axis, _)| axis == (e.body, e.slot, j));
                if fixed {
                    let delta = dest[j] - seed[j];
                    steps = steps.max(
                        (delta.abs() / if m.kind.angular(j) { 8. } else { 5. }).ceil() as usize,
                    );
                    drives.push((id, j, seed[j], dest[j]));
                } else if range.min.is_some() && range.min == range.max {
                    seed[j] = dest[j];
                } else {
                    vars.push(Variable {
                        edge: id,
                        axis: j,
                        range,
                    });
                }
            }
            m.assign(seed);
        }
        let steps = steps.min(180);
        for step in 1..=steps {
            for &(id, j, a, b) in &drives {
                self.set(
                    id,
                    j,
                    if step == steps {
                        b
                    } else {
                        a + (b - a) * step as f64 / steps as f64
                    },
                );
            }
            if !self.close(&vars) {
                return Err(Unreachable.into());
            }
        }
        Ok(())
    }
}

// Solve the smaller of the coordinate and residual systems by Cholesky.
// The positive diagonal keeps redundant joints and singular poses well-defined.
fn correction(j: &[Vec<f64>], r: &[f64], lambda: f64) -> Vec<f64> {
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let dual = r.len() < j.len();
    let mut x: Vec<_> = if dual {
        r.iter().map(|v| -v).collect()
    } else {
        j.iter().map(|c| -dot(c, r)).collect()
    };
    let n = x.len();
    let mut l = vec![vec![0.; n]; n];
    for i in 0..n {
        for k in 0..=i {
            let a = if dual {
                j.iter().map(|c| c[i] * c[k]).sum()
            } else {
                dot(&j[i], &j[k])
            };
            let v = a - dot(&l[i][..k], &l[k][..k]);
            l[i][k] = if i == k {
                (v.max(0.) + lambda).sqrt()
            } else {
                v / l[k][k]
            };
        }
        x[i] = (x[i] - dot(&l[i][..i], &x[..i])) / l[i][i];
    }
    for i in (0..n).rev() {
        x[i] = (x[i] - (i + 1..n).map(|k| l[k][i] * x[k]).sum::<f64>()) / l[i][i];
    }
    if dual {
        j.iter().map(|c| dot(c, &x)).collect()
    } else {
        x
    }
}
