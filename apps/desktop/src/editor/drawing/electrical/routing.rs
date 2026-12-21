//! Orthogonal routing in paper coordinates. Each net grows a tree. A new
//! branch can cross another net only across the middle of a straight run.
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) const LEFT: u8 = 1;
pub(super) const RIGHT: u8 = 2;
pub(super) const UP: u8 = 4;
pub(super) const DOWN: u8 = 8;
const H: u8 = LEFT | RIGHT;
const V: u8 = UP | DOWN;
const BLOCK: u8 = H | V;

#[derive(Clone, Copy)]
pub(super) struct Terminal {
    pub(super) at: Pt,
    net: Option<usize>,
    pub(super) lead: u8,
}
impl Terminal {
    pub(super) fn new(at: Pt, net: Option<usize>, lead: u8) -> Self {
        Self {
            at: at.map(precise),
            net,
            lead,
        }
    }
}
pub(super) fn precise(v: f64) -> f64 {
    (v * 10000.).round() / 10000.
}
struct Grid {
    x: Vec<f64>,
    y: Vec<f64>,
    // 0 is free, H and V are crossable, everything else is occupied.
    used: Vec<u8>,
    near: Vec<u8>,
}
fn axis(i: usize, limit: f64, pins: &[Terminal], boxes: &[Bounds], guides: &[Pt]) -> Vec<f64> {
    let lo = if i == 0 { 22.5 } else { 7.5 };
    let mut a = vec![lo, limit];
    a.extend(guides.iter().map(|p| p[i]));
    for pin in pins {
        a.push(pin.at[i]);
    }
    for b in boxes {
        // A sample strictly inside every rectangle rules out jumping over
        // narrow obstacles even when there are no other coordinates nearby.
        a.extend([b.lo[i], b.center()[i], b.hi[i]]);
    }
    a.retain(|v| *v >= lo && *v <= limit);
    a.sort_by(f64::total_cmp);
    a.dedup_by(|a, b| *a == *b);
    let mut res = vec![];
    for pair in a.windows(2) {
        let [l, r] = [pair[0], pair[1]];
        res.push(l);
        let n = ((r - l) / 6.).ceil() as usize;
        for j in 1..n {
            res.push(l + (r - l) * j as f64 / n as f64);
        }
    }
    res.push(limit);
    res
}
fn dimension(dir: u8) -> usize {
    usize::from(dir & V != 0)
}
impl Grid {
    fn new(s: &Sheet, pins: &[Terminal], boxes: &[Bounds], guides: &[Pt]) -> Result<Self> {
        let x = axis(0, s.w - 7.5, pins, boxes, guides);
        let y = axis(1, s.h - 7.5, pins, boxes, guides);
        if x.len().saturating_mul(y.len()) > 1_500_000 {
            return Err("Упростите ручные маршруты на листе".into());
        }
        let mut used = vec![0; x.len() * y.len()];
        for b in boxes {
            let from = x.partition_point(|v| *v <= b.lo[0]);
            let to = x.partition_point(|v| *v < b.hi[0]);
            for row in y.partition_point(|v| *v <= b.lo[1])..y.partition_point(|v| *v < b.hi[1]) {
                used[row * x.len() + from..row * x.len() + to].fill(BLOCK);
            }
        }
        Ok(Self {
            x,
            y,
            near: vec![0; used.len()],
            used,
        })
    }
    // Penalise parallel runs closer than 2.5 mm. A perpendicular crossing
    // remains possible, and narrow passages remain available as a last resort.
    fn keep_clear(&mut self, id: usize, mask: u8) {
        let n = self.x.len();
        let col = id % n;
        let row = id / n;
        let [x, y] = self.at(id);
        if mask & H != 0 {
            for j in
                self.y.partition_point(|v| *v <= y - 2.5)..self.y.partition_point(|v| *v < y + 2.5)
            {
                self.near[j * n + col] |= H;
            }
        }
        if mask & V != 0 {
            for i in
                self.x.partition_point(|v| *v <= x - 2.5)..self.x.partition_point(|v| *v < x + 2.5)
            {
                self.near[row * n + i] |= V;
            }
        }
    }
    fn id(&self, [x, y]: Pt) -> Option<usize> {
        let i = self.x.binary_search_by(|v| v.total_cmp(&x)).ok()?;
        let j = self.y.binary_search_by(|v| v.total_cmp(&y)).ok()?;
        Some(j * self.x.len() + i)
    }
    fn at(&self, id: usize) -> Pt {
        [self.x[id % self.x.len()], self.y[id / self.x.len()]]
    }
    fn adjacent(&self, id: usize) -> [(usize, u8, u8); 4] {
        let n = self.x.len();
        [
            (if id % n != 0 { id - 1 } else { id }, LEFT, RIGHT),
            (if id % n + 1 < n { id + 1 } else { id }, RIGHT, LEFT),
            (id.checked_sub(n).unwrap_or(id), UP, DOWN),
            (if id + n < self.used.len() { id + n } else { id }, DOWN, UP),
        ]
    }
    // A* keeps separate costs for horizontal and vertical arrival. This
    // lets the path prefer fewer corners, even over a slightly shorter run.
    fn path(
        &self,
        start: usize,
        lead: u8,
        tree: &[u8],
        goal: Bounds,
        via: Option<usize>,
    ) -> Option<Vec<usize>> {
        let mut prev = vec![usize::MAX; self.used.len() * 2];
        let mut cost = vec![u32::MAX; prev.len()];
        let root = start * 2 + dimension(lead);
        cost[root] = 0;
        let mut queue = BinaryHeap::from([Reverse((0, 0, root))]);
        while let Some(Reverse((_, g, state))) = queue.pop() {
            if cost[state] != g {
                continue;
            }
            let i = state / 2;
            if via.map_or(tree[i] != 0, |v| v == i) {
                let mut path = vec![];
                let mut v = state;
                while v != usize::MAX {
                    path.push(v / 2);
                    v = prev[v];
                }
                return Some(path);
            }
            for (j, dir, _) in self.adjacent(i) {
                if j == i || (via.is_some() && via != Some(j) && tree[j] != 0) {
                    continue;
                }
                let axis = dimension(dir);
                let turn = state % 2 != axis;
                if i != start && self.used[i] != 0 && turn {
                    continue;
                }
                let crossing = self.used[j] != 0;
                if crossing && (self.used[j] != if axis == 0 { V } else { H } || tree[j] != 0) {
                    continue;
                }
                let next = j * 2 + axis;
                let p = self.at(j);
                let distance = (p[axis] - self.at(i)[axis]).abs();
                let mut score = g
                    + (distance * 100.).ceil() as u32
                    + u32::from(turn) * 700
                    + u32::from(crossing) * 750
                    + u32::from(self.near[i] & self.near[j] & dir != 0) * 1800;
                if tree[j] != 0 && tree[j] & (if axis == 0 { H } else { V }) == 0 {
                    score += 350;
                }
                if score < cost[next] {
                    cost[next] = score;
                    prev[next] = state;
                    let h = (0..2)
                        .map(|k| (p[k] - p[k].clamp(goal.lo[k], goal.hi[k])).abs())
                        .sum::<f64>();
                    queue.push(Reverse((score + (h * 100.) as u32, score, next)));
                }
            }
        }
        None
    }
    // Route from the leaf through the requested bends, then join the
    // existing tree. Reserve each leg so subsequent legs cannot retrace it.
    fn guided(
        &mut self,
        start: usize,
        lead: u8,
        tree: &[u8],
        goal: Bounds,
        guides: &[usize],
    ) -> Result<Vec<usize>> {
        if guides.is_empty() {
            return self
                .path(start, lead, tree, goal, None)
                .ok_or_else(|| "Нет прохода для линии. Передвиньте изгиб или элемент.".into());
        }
        let mut chain = vec![start];
        let mut blocked = Vec::new();
        let mut direction = lead;
        for via in guides
            .iter()
            .rev()
            .copied()
            .map(Some)
            .chain(std::iter::once(None))
        {
            let current = *chain.last().unwrap();
            let target = if let Some(id) = via {
                self.used[id] = 0;
                Bounds::around(self.at(id), 0., 0.)
            } else {
                goal
            };
            let leg = self
                .path(current, direction, tree, target, via)
                .ok_or("Нет прохода для линии. Передвиньте изгиб или элемент.")?;
            for &id in &leg[1..] {
                blocked.push((id, self.used[id]));
                self.used[id] = BLOCK;
            }
            if leg.len() > 1 {
                direction = if self.at(leg[0])[0] == self.at(leg[1])[0] {
                    V
                } else {
                    H
                };
            }
            chain.extend(leg.into_iter().rev().skip(1));
        }
        for (i, prev) in blocked {
            self.used[i] = prev;
        }
        chain.reverse();
        Ok(chain)
    }

    fn wire(
        &mut self,
        s: &mut Sheet,
        net: &[(usize, u8)],
        branches: &[(String, Vec<usize>)],
        wires: &mut Vec<Wire>,
    ) -> Result<()> {
        let mut tree = vec![0u8; self.used.len()];
        let (root, dir) = net[0];
        let mut goal = Bounds::around(self.at(root), 0., 0.);
        self.used[root] = 0;
        tree[root] = dir;
        // A dragged branch can place its first guide on the trunk.
        // Leave that cell available to earlier branches of the same net.
        for (_, guides) in branches.iter().skip(1) {
            if let Some(&j) = guides.first() {
                self.used[j] = 0;
            }
        }
        for (&(start, lead), (key, guides)) in net[1..].iter().zip(branches) {
            if let Some(&j) = guides.first() {
                self.used[j] = BLOCK;
            }
            self.used[start] = 0;
            let path = self.guided(start, lead, &tree, goal, guides)?;
            tree[start] = lead;
            let mut line = vec![self.at(path[0])];
            let mut last_dir = 0;
            for step in path.windows(2) {
                let (i, j) = (step[0], step[1]);
                let (_, dir, back) = self.adjacent(i).into_iter().find(|t| t.0 == j).unwrap();
                if last_dir != 0 && (last_dir != dir || guides.contains(&i)) {
                    line.push(self.at(i));
                }
                last_dir = dir;
                tree[i] |= dir;
                tree[j] |= back;
                for (k, v) in self.at(j).into_iter().enumerate() {
                    goal.lo[k] = goal.lo[k].min(v);
                    goal.hi[k] = goal.hi[k].max(v);
                }
            }
            line.push(self.at(start));
            wires.push(Wire {
                key: key.clone(),
                points: line.clone(),
            });
            s.paths.push((0, line));
        }
        for (i, mask) in tree.into_iter().enumerate() {
            if mask == 0 {
                continue;
            }
            if mask.count_ones() >= 3 {
                let [x, y] = self.at(i);
                for r in [0.2, 0.4, 0.6, 0.8] {
                    s.ring(x, y, r);
                }
            }
            self.keep_clear(i, mask);
            self.used[i] = if self.used[i] != 0 { BLOCK } else { mask };
        }
        // Future nets must not cross a connection exactly at its terminal.
        for &(i, _) in net {
            self.used[i] = BLOCK;
        }
        Ok(())
    }
}

pub(super) fn connect(
    s: &mut Sheet,
    pins: &[Terminal],
    obstacles: &[Bounds],
    names: &[String],
    distributed: bool,
    routes: &BTreeMap<String, Vec<Pt>>,
) -> Result<Vec<Wire>> {
    let count = names.len();
    let mut degrees = vec![0; count];
    for n in pins.iter().filter_map(|p| p.net) {
        degrees[n] += 1;
    }
    // The inflated outline ends exactly at the tip of a terminal. No
    // line may double back through its lead or cut another lead in half.
    let mut boxes: Vec<_> = obstacles
        .iter()
        .map(|b| {
            let b = b.pad(2.);
            Bounds {
                lo: b.lo.map(precise),
                hi: b.hi.map(precise),
            }
        })
        .collect();
    for p in pins {
        if boxes.iter().any(|b| b.pad(-0.00001).inside(p.at))
            || p.at[0] < 23.
            || p.at[0] > s.w - 8.
            || p.at[1] < 8.
            || p.at[1] > s.h - 8.
        {
            return Err("Оставьте место у вывода".into());
        }
        if p.net.is_none_or(|n| degrees[n] < 2) {
            s.ring(p.at[0], p.at[1], 0.65);
            boxes.push(Bounds::around(p.at, 1.5, 1.5));
        }
    }
    if distributed {
        for p in pins {
            if let Some(n) = p.net
                && degrees[n] > 1
            {
                let [x, y] = p.at;
                let (dx, dy) = match p.lead {
                    RIGHT => (-1., 0.),
                    LEFT => (1., 0.),
                    UP => (0., 1.),
                    _ => (0., -1.),
                };
                s.line(0, x, y, x + dx * 13., y + dy * 13.);
                s.text(
                    x + dx * 7. + dy.abs() * 2.5,
                    y + dy * 7. - dx.abs() * 2.5,
                    2.5,
                    &(n + 1).to_string(),
                );
            }
        }
        s.text(
            120.,
            s.h - 14.,
            3.5,
            "Одинаковые номера обозначают одну электрическую цепь.",
        );
        return Ok(vec![]);
    }
    let mut anchors = vec![];
    let mut plans = vec![vec![]; count];
    for (n, &degree) in degrees.iter().enumerate() {
        for branch in 1..degree {
            let key = format!("{}#{branch}", names[n]);
            let points = routes.get(&key).map(Vec::as_slice).unwrap_or_default();
            if points.len() > 128 || anchors.len() + points.len() > 1024 {
                return Err("Слишком много изгибов".into());
            }
            let start = anchors.len();
            anchors.extend(points.iter().map(|v| v.map(precise)));
            plans[n].push((key, start..anchors.len()));
        }
    }
    let mut grid = Grid::new(s, pins, &boxes, &anchors)?;
    let mut nets = vec![vec![]; count];
    for p in pins {
        if let Some(n) = p.net
            && degrees[n] >= 2
        {
            let id = grid.id(p.at).ok_or("Вывод за рамкой листа")?;
            if grid.used[id] != 0 {
                return Err("Выводы пересекаются".into());
            }
            grid.used[id] = BLOCK;
            nets[n].push((id, p.lead));
        }
    }
    let mut ids = vec![];
    for &p in &anchors {
        let id = grid.id(p).ok_or("Точка изгиба за пределами листа")?;
        if grid.used[id] != 0 {
            return Err(
                "Точка изгиба занята. Отодвиньте её от вывода, надписи или корпуса.".into(),
            );
        }
        grid.used[id] = BLOCK;
        ids.push(id);
    }
    let mut order: Vec<_> = (0..count).filter(|&n| nets[n].len() > 1).collect();
    order.sort_by_key(|&n| {
        (
            plans[n].iter().all(|(_, range)| range.is_empty()),
            nets[n].len(),
        )
    });
    let mut wires = vec![];
    for n in order {
        let branches: Vec<_> = plans[n]
            .iter()
            .map(|(key, r)| (key.clone(), ids[r.clone()].to_vec()))
            .collect();
        grid.wire(s, &nets[n], &branches, &mut wires)?;
    }
    Ok(wires)
}
