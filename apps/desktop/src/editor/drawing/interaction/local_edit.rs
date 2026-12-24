//! Freehand and click-by-click input share the same model-space anchors.
use super::*;
use local::LocalCut;

pub(super) struct Trace {
    cut: LocalCut,
    freehand: bool,
    pub finish: bool,
}

pub(super) fn pick(s: &Sheet, p: Pt, tol: f64) -> Option<Pick> {
    for hit in s.art.locals.iter().rev() {
        if let Some((j, _)) = hit
            .boundary
            .anchors
            .iter()
            .enumerate()
            .map(|(i, &q)| (i, distance(q, p)))
            .filter(|&(_, d)| d < tol)
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            return Some(Pick::Local(hit.index, Some(j)));
        }
        if hit.boundary.hit(p, tol).is_some() {
            return Some(Pick::Local(hit.index, None));
        }
    }
    None
}

pub(super) fn highlight(
    s: &Sheet,
    i: usize,
    node: Option<usize>,
    p: &Painter,
    pos: impl Fn(Pt) -> Pos2,
) {
    let Some(hit) = s.art.locals.iter().find(|h| h.index == i) else {
        return;
    };
    let ink = p.colors().accent;
    p.add(Shape::line(
        hit.boundary.wave.iter().copied().map(&pos).collect(),
        Stroke::new(1.7, ink),
    ));
    for (j, &pt) in hit.boundary.anchors.iter().enumerate() {
        let center = pos(pt);
        let selected = node == Some(j);
        p.circle_filled(
            center,
            if selected { 5. } else { 4. },
            if selected { ink } else { Color32::WHITE },
        );
        p.circle_stroke(center, 4., Stroke::new(1.6, ink));
    }
}

// Ramer–Douglas–Peucker with a paper-space tolerance. Keep real corners,
// but do not turn every mouse event into a permanent control point.
fn simplify(points: &mut Vec<Pt>, eps: f64) {
    if points.len() < 4 {
        return;
    }
    let n = points.len();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut pending = vec![(0, n - 1)];
    while let Some((lo, hi)) = pending.pop() {
        if let Some((i, d)) = (lo + 1..hi)
            .map(|k| (k, segment_distance(points[k], points[lo], points[hi])))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            && d > eps
        {
            keep[i] = true;
            pending.extend([(lo, i), (i, hi)]);
        }
    }
    let mut flags = keep.into_iter();
    points.retain(|_| flags.next().unwrap());
}

impl Edit {
    pub(in super::super) fn local_warning(&mut self, warning: String) {
        self.warning = warning;
    }
    pub(super) fn pop_local(&mut self) {
        self.warning.clear();
        self.last_trace_click = None;
        if let Some(t) = &mut self.local_trace {
            t.cut.points.pop();
            if t.cut.points.is_empty() {
                self.local_trace = None;
            }
        }
    }
    pub(super) fn remove_node(&mut self, c: &mut Settings, i: usize, j: usize) {
        if let Some(cut) = c.local_cuts.get_mut(i)
            && j < cut.points.len()
        {
            if cut.points.len() > 3 {
                cut.points.remove(j);
                self.warning.clear();
                self.selected = Some(Pick::Local(i, None));
            } else {
                self.selected = Some(Pick::Local(i, Some(j)));
                self.warning = "Оставьте не менее трёх точек или удалите разрез целиком.".into();
            }
        }
    }
    pub(super) fn local_draft_panel(&mut self, ui: &mut Ui, scene: Option<&Sheet>) {
        if self.mode != Mode::Local {
            return;
        }
        ui.strong("Местный разрез");
        if let Some(trace) = &mut self.local_trace {
            trace.cut.options(ui, scene.and_then(|s| s.frame));
            ui.small(format!("Точек границы · {}", trace.cut.points.len()));
            if ui.button("Замкнуть границу").clicked() {
                trace.finish = true;
            }
            if ui.button("Убрать точку").clicked() {
                self.pop_local();
            }
        } else {
            ui.small("Нарисуйте замкнутую область от руки или щёлкайте по узлам контура. По умолчанию разрез проходит через середину модели.");
        }
    }
    pub(super) fn local_panel(
        &mut self,
        ui: &mut Ui,
        c: &mut Settings,
        scene: Option<&Sheet>,
        i: usize,
        j: Option<usize>,
    ) {
        let Some(cut) = c.local_cuts.get_mut(i) else {
            return;
        };
        let before = cut.clone();
        ui.strong(format!("Местный разрез {}", i + 1));
        cut.options(ui, scene.and_then(|s| s.frame));
        ui.small("Тяните за узел для изменения формы или за волну для перемещения. Двойной щелчок по волне добавляет узел.");
        let mut remove = None;
        if let Some(j) = j
            && let Some(pt) = cut.points.get_mut(j)
        {
            ui.label(format!("Узел {} · мм", j + 1));
            coords(ui, pt, ["U", "V"]);
            if ui.button("Удалить точку").clicked() {
                remove = Some(j);
            }
        }
        if *cut != before {
            self.warning.clear();
        }
        if let Some(j) = remove {
            self.remove_node(c, i, j);
        }
    }

    pub(super) fn trace_local(
        &mut self,
        ui: &mut Ui,
        s: &Sheet,
        response: &Response,
        c: &mut Settings,
        doc: &Document,
        projections: &mut layout::Projections,
        cursor: Option<Pt>,
        tol: f64,
    ) {
        let f = s.frame.unwrap();
        let rect = response.rect;
        let scale = rect.width() / s.w as f32;
        let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * scale;
        let paper = |p: Pos2| {
            let v = (p - rect.min) / scale;
            [v.x as f64, v.y as f64]
        };
        let painter = ui.painter_at(rect);
        let ink = ui.colors().accent;
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        let start = response.drag_started_by(PointerButton::Primary);
        let end = response.drag_stopped_by(PointerButton::Primary);
        let click = response.clicked_by(PointerButton::Primary);
        let mut first = false;
        if self.local_trace.is_none() && (start || click) {
            let origin = ui.input(|i| i.pointer.press_origin()).map(paper).or(cursor);
            let Some(p) = origin else { return };
            let Some(view) = f.hit(p, tol.max(6.)) else {
                self.warning = "Начните обводку на исходной проекции.".into();
                return;
            };
            if c.cut.mode != 0 && c.cut.view == view {
                self.warning = "Для местного разреза выберите обычный вид.".into();
                return;
            }
            self.local_trace = Some(Trace {
                cut: LocalCut::new(f, view, f.model(view, p)),
                freehand: start,
                finish: false,
            });
            self.last_trace_click = Some(p);
            self.warning.clear();
            first = true;
        }
        let Some(trace) = &mut self.local_trace else {
            return;
        };
        let view = trace.cut.view;
        let points = &mut trace.cut.points;
        let to_sheet = |p| f.point(view, p);
        let origin = to_sheet(points[0]);
        if start {
            trace.freehand = true;
        }
        if trace.freehand {
            let mut append = |p: Pt| {
                if distance(to_sheet(*points.last().unwrap()), p) > 0.65 {
                    points.push(f.model(view, p));
                }
            };
            ui.input(|input| {
                for event in &input.events {
                    if let Event::PointerMoved(p) = event {
                        append(paper(*p));
                    }
                }
            });
            if let Some(p) = cursor {
                append(p);
            }
            if end || !ui.input(|i| i.pointer.primary_down()) {
                trace.freehand = false;
                while points.len() > 3
                    && distance(to_sheet(*points.last().unwrap()), origin) < (tol * 0.7).max(1.)
                {
                    points.pop();
                }
                simplify(points, 0.8 / f.s);
                trace.finish = points.len() >= 3;
                if !trace.finish {
                    self.warning = "Обведите участок или укажите ещё одну точку.".into();
                }
            }
        } else if click
            && !first
            && let Some(p) = cursor
        {
            self.warning.clear();
            let repeated = (response.double_clicked_by(PointerButton::Primary)
                || response.triple_clicked_by(PointerButton::Primary))
                && self
                    .last_trace_click
                    .is_some_and(|last| distance(last, p) < tol);
            if points.len() >= 3 && (distance(p, origin) < tol || repeated) {
                trace.finish = true;
            } else if distance(p, to_sheet(*points.last().unwrap())) > 0.1 {
                points.push(f.model(view, p));
                self.last_trace_click = Some(p);
            }
        }
        let anchors: Vec<_> = points.iter().copied().map(to_sheet).collect();
        if anchors.len() >= 3
            && let Ok(boundary) = local::Boundary::new(anchors.clone(), trace.cut.amplitude)
        {
            painter.add(Shape::line(
                boundary.wave.iter().copied().map(pos).collect(),
                Stroke::new(1.6, ink),
            ));
        } else if anchors.len() > 1 {
            painter.add(Shape::line(
                anchors.iter().copied().map(pos).collect(),
                Stroke::new(1.5, ink),
            ));
        }
        if !trace.freehand {
            for &q in &anchors {
                painter.circle_filled(pos(q), 3.5, ink);
            }
            if let Some(p) = cursor.filter(|_| response.hovered()) {
                painter.extend(Shape::dashed_line(
                    &[pos(*anchors.last().unwrap()), pos(p)],
                    Stroke::new(1., ink),
                    5.,
                    3.,
                ));
            }
        }
        painter.circle_stroke(pos(origin), 6., Stroke::new(1.5, ink));
        if trace.finish {
            trace.finish = false;
            if anchors.len() < 3 {
                self.warning = "Укажите не менее трёх точек.".into();
                return;
            }
            let mut trial = c.clone();
            let index = trial.local_cuts.len();
            trial.local_cuts.push(trace.cut.clone());
            match Sheet::compose(doc, &trial, projections, 1) {
                Ok(ghost) => {
                    ghost.paint_paper(ui, rect);
                    *c = trial;
                    self.reset();
                    self.selected = Some(Pick::Local(index, None));
                }
                Err(e) => self.warning = e.to_string(),
            }
        }
    }
}
