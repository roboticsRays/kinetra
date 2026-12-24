use super::*;

pub(super) struct Pointer {
    pub p: Pt,
    pub start: Option<Pt>,
    pub end: bool,
    pub double: bool,
    pub tol: f64,
    pub modifiers: Modifiers,
}

pub(super) fn slide(cut: &mut PlacedCut, d: Pt, f: Frame2) {
    if let Ok(m) = cut.markers(f) {
        let [u, v] = m.look;
        let amount = (d[0] * u + d[1] * v) / f.s;
        for q in [&mut cut.a, &mut cut.b].into_iter().chain(&mut cut.bends) {
            shift(q, [amount * u, -amount * v]);
        }
    }
}

fn paint(s: &Sheet, ghost: &Sheet, painter: &Painter, rect: Rect, ink: Color32) {
    let scale = rect.width() / s.w as f32;
    let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * scale;
    for (pen, path) in &ghost.paths {
        PENS[*pen as usize].paint(painter, path.iter().copied().map(pos).collect(), scale, ink);
    }
    ghost.paint_arrows(painter, rect, scale, ink);
    for &(p, h, ref text, rot) in &ghost.texts {
        s.font.paint(
            painter,
            pos(p),
            h as f32 * scale,
            text,
            rot,
            false,
            s.skew() as f32,
            ink,
        );
    }
}

pub(super) fn paint_markers(
    s: &Sheet,
    painter: &Painter,
    rect: Rect,
    markers: &placed::Markers,
    id: char,
) {
    let mut ghost = Sheet::blank();
    markers.draw(&mut ghost, id);
    let ink = if markers.fits(s) {
        painter.colors().accent
    } else {
        painter.colors().error
    };
    let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * (rect.width() / s.w as f32);
    let points: Vec<_> = markers.path().map(pos).collect();
    for &p in &markers.corners {
        painter.circle_filled(pos(p), 4.5, Color32::WHITE);
        painter.circle_stroke(pos(p), 4.5, Stroke::new(1.7, ink));
    }
    painter.extend(Shape::dashed_line(&points, Stroke::new(1.2, ink), 6., 4.));
    paint(s, &ghost, painter, rect, ink);
}

pub(super) fn snap(s: &Sheet, f: Frame2, view: usize, p: Pt, pointer: &Pointer) -> Pt {
    let mut q = f.model(view, p);
    if !pointer.modifiers.alt {
        if let Some(target) = s.snap(f, view, p, pointer.tol) {
            return target;
        }
        let [a, b] = f.bounds(view);
        let mid = f.model(view, [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.]);
        for j in 0..2 {
            if (q[j] - mid[j]).abs() * f.s < pointer.tol {
                q[j] = mid[j];
            }
        }
    }
    q
}

pub(super) fn move_vertex(cut: &mut PlacedCut, j: usize, d: Pt, f: Frame2) {
    let mut p = cut.vertex(j);
    shift(&mut p, [d[0] / f.s, -d[1] / f.s]);
    cut.set_vertex(j, p);
}

pub(super) fn preview(
    doc: &Document,
    c: &Settings,
    s: &Sheet,
    cache: &mut placed::Cache,
    rect: Rect,
    painter: &Painter,
    cut: &PlacedCut,
    id: char,
) -> Result<()> {
    let f = s.frame.unwrap();
    let markers = cut.markers(f)?;
    paint_markers(s, painter, rect, &markers, id);
    let g = cache.get(doc, c, cut)?;
    let mut ghost = Sheet {
        font: s.font,
        w: s.w,
        h: s.h,
        ..Sheet::blank()
    };
    let (bounds, _) = cut.image(&g, f, &mut ghost, c, id)?;
    let ok = markers.fits(s) && bounds.fits(s, [0.; 2]);
    let ink = if ok {
        painter.colors().accent
    } else {
        painter.colors().error
    };
    paint(s, &ghost, painter, rect, ink);
    let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * (rect.width() / s.w as f32);
    painter.rect_stroke(
        Rect::from_two_pos(pos(bounds.a), pos(bounds.b)).expand(4.),
        0.,
        Stroke::new(1., ink),
        StrokeKind::Outside,
    );
    if !ok {
        return Err(
            "Проверьте границы листа, стрелки и основную надпись или уменьшите масштаб.".into(),
        );
    }
    Ok(())
}

impl Edit {
    pub(super) fn pop_trace(&mut self) {
        self.last_trace_click = None;
        self.warning.clear();
        if let Some(Draft::Trace(_, pts)) = &mut self.draft {
            pts.pop();
            if pts.is_empty() {
                self.draft = None;
            }
        }
    }
    pub(super) fn finish_trace(&mut self) {
        if let (Mode::Cut(slice, kind), Some(Draft::Trace(view, pts))) = (self.mode, &self.draft) {
            if pts.len() < 3 {
                self.warning = "Нужны начало, изгиб и конец линии.".into();
                return;
            }
            let cut = PlacedCut {
                view: *view,
                a: pts[0],
                b: pts[pts.len() - 1],
                bends: pts[1..pts.len() - 1].to_vec(),
                kind,
                slice,
                ..Default::default()
            };
            if let Err(e) = cut.validate() {
                self.warning = e.to_string();
                return;
            }
            self.warning.clear();
            self.draft = Some(Draft::Direction(cut));
        }
    }
    pub(in super::super) fn cutting(&self) -> bool {
        matches!(self.mode, Mode::Cut(..) | Mode::Local)
    }
    pub(in super::super) fn cut_tools(&mut self, ui: &mut Ui) {
        for (slice, kind, icon, name, tip) in [
            (
                false,
                Kind::Straight,
                "Cut",
                "Разрез",
                "Провести секущую линию и показать материал и контуры за плоскостью",
            ),
            (
                true,
                Kind::Straight,
                "Slice",
                "Сечение",
                "Показать только материал в секущей плоскости",
            ),
            (
                false,
                Kind::Stepped,
                "Cut",
                "Ступенчатый",
                "Задать параллельные плоскости и поперечные переходы",
            ),
            (
                false,
                Kind::Broken,
                "Slice",
                "Ломаный",
                "Совместить пересекающиеся плоскости поворотом",
            ),
        ] {
            let mode = Mode::Cut(slice, kind);
            if tool(ui, icon, name, self.mode == mode)
                .on_hover_text(tip)
                .clicked()
            {
                self.reset();
                self.mode = mode;
            }
        }
        if tool(ui, "Spline", "Местный", self.mode == Mode::Local)
            .on_hover_text("Обвести участок на проекции и задать глубину местного разреза")
            .clicked()
        {
            self.reset();
            self.mode = Mode::Local;
        }
    }
    pub(in super::super) fn cut_tree(&mut self, ui: &mut Ui, c: &Settings) {
        for (i, cut) in c.local_cuts.iter().enumerate() {
            let name = NAMES.get(cut.view).unwrap_or(&"?");
            let active = matches!(self.selected,Some(Pick::Local(k,_)) if k==i);
            if ui
                .selectable_label(
                    active,
                    format!("Местный {} · {name} · {} мм", i + 1, fmt(cut.depth)),
                )
                .clicked()
            {
                self.reset();
                self.selected = Some(Pick::Local(i, None));
            }
        }
        for (i, cut) in c.cuts.iter().enumerate() {
            let id = placed::letter(c, i).unwrap_or('?');
            let name = NAMES.get(cut.view).unwrap_or(&"?");
            let active = matches!(self.selected,Some(Pick::Cut(k)|Pick::CutLine(k)|Pick::Vertex(k,_)) if k==i);
            if ui
                .selectable_label(active, format!("{} {id}–{id} · {name}", cut.name()))
                .clicked()
            {
                self.reset();
                self.selected = Some(Pick::Cut(i));
            }
        }
    }

    pub(super) fn construct(
        &mut self,
        doc: &Document,
        c: &mut Settings,
        s: &Sheet,
        cache: &mut placed::Cache,
        rect: Rect,
        painter: &Painter,
        ptr: Pointer,
        slice: bool,
        kind: Kind,
    ) -> Result<()> {
        let f = s.frame.unwrap();
        let id = placed::letter(c, c.cuts.len())?;
        let pos = |[x, y]: Pt| rect.min + vec2(x as f32, y as f32) * (rect.width() / s.w as f32);
        let dot = |p| {
            painter.circle_filled(pos(p), 4., painter.colors().accent);
        };
        let p = ptr.p;
        if ptr.end || ptr.start.is_some() {
            self.warning.clear();
        }
        match self.draft.clone() {
            None => {
                let origin = ptr.start.unwrap_or(p);
                if let Some(i) = f.hit(origin, ptr.tol.max(12.)) {
                    let a = snap(s, f, i, origin, &ptr);
                    dot(f.point(i, a));
                    if ptr.end || ptr.start.is_some() {
                        self.draft = Some(if kind == Kind::Straight {
                            Draft::CutEnd(i, a)
                        } else {
                            self.last_trace_click = Some(origin);
                            Draft::Trace(i, vec![a])
                        });
                    }
                } else if ptr.end {
                    return Err("Начните линию на исходной проекции или рядом с её краем.".into());
                }
            }
            Some(Draft::Trace(view, mut points)) => {
                let prev = *points.last().unwrap();
                let mut q = snap(s, f, view, p, &ptr);
                let [dx, dy] = delta(q, prev).map(f64::abs);
                if kind == Kind::Stepped {
                    let fixed = if points.len() == 1 {
                        usize::from(dx >= dy)
                    } else {
                        usize::from((points[points.len() - 2][0] - prev[0]).abs() < 1e-6)
                    };
                    q[fixed] = prev[fixed];
                } else if ptr.modifiers.shift
                    || (!ptr.modifiers.alt && dx.min(dy) * f.s < ptr.tol * 0.65)
                {
                    let fixed = usize::from(dx >= dy);
                    q[fixed] = prev[fixed];
                }
                let line: Vec<_> = points
                    .iter()
                    .copied()
                    .chain([q])
                    .map(|q| pos(f.point(view, q)))
                    .collect();
                for &pt in &line {
                    painter.circle_filled(pt, 3.8, painter.colors().accent);
                }
                painter.add(Shape::line(line, Stroke::new(1.6, painter.colors().accent)));
                if ptr.end {
                    // egui counts successive clicks by time, even across the
                    // sheet. A finish gesture must repeat the *raw* location,
                    // which may differ from the constrained step corner.
                    if ptr.double
                        && self
                            .last_trace_click
                            .is_some_and(|last| distance(last, p) < ptr.tol)
                    {
                        self.finish_trace();
                    } else if distance(prev, q) * f.s > 1e-5 {
                        points.push(q);
                        self.last_trace_click = Some(p);
                        self.draft = Some(Draft::Trace(view, points));
                    } else {
                        return Err(
                            "Укажите другую точку или завершите линию клавишей Enter.".into()
                        );
                    }
                }
            }
            Some(Draft::CutEnd(view, a)) => {
                let mut b = snap(s, f, view, p, &ptr);
                let [dx, dy] = delta(b, a).map(f64::abs);
                if ptr.modifiers.shift || (!ptr.modifiers.alt && dx.min(dy) * f.s < ptr.tol * 0.65)
                {
                    let j = usize::from(dx >= dy);
                    b[j] = a[j];
                }
                let points = [a, b].map(|q| f.point(view, q));
                dot(points[0]);
                dot(points[1]);
                painter.line_segment(points.map(pos), Stroke::new(1.5, painter.colors().accent));
                let cut = PlacedCut {
                    view,
                    a,
                    b,
                    at: [0.; 2],
                    reverse: false,
                    slice,
                    hidden: false,
                    scale: 0,
                    gap: 0.,
                    ..Default::default()
                };
                if let Ok(markers) = cut.markers(f) {
                    painter.extend(Shape::dashed_line(
                        &markers.tips.map(pos),
                        Stroke::new(1., painter.colors().accent),
                        6.,
                        4.,
                    ));
                }
                if ptr.end {
                    cut.markers(f)?;
                    self.draft = Some(Draft::Direction(cut));
                }
            }
            Some(Draft::Direction(mut cut)) => {
                let mut trace = vec![cut.a];
                trace.extend_from_slice(&cut.bends);
                trace.push(cut.b);
                let m = match cut.markers(f) {
                    Ok(m) => m,
                    Err(e) => {
                        self.draft = Some(if cut.kind == Kind::Straight {
                            Draft::CutEnd(cut.view, cut.a)
                        } else {
                            Draft::Trace(cut.view, trace)
                        });
                        return Err(e);
                    }
                };
                // On an angled or offset line take the side of the nearest
                // working segment, never the side of a step riser.
                let path: Vec<_> = m.path().collect();
                let step = if kind == Kind::Stepped { 2 } else { 1 };
                let pair = path
                    .windows(2)
                    .step_by(step)
                    .min_by(|a, b| {
                        segment_distance(p, a[0], a[1]).total_cmp(&segment_distance(p, b[0], b[1]))
                    })
                    .unwrap();
                let [dx, dy] = delta(p, pair[0]);
                let [u, v] = delta(pair[1], pair[0]);
                let side = (dx * v - dy * u) / distance(pair[0], pair[1]);
                cut.reverse = side < 0.;
                let markers = cut.markers(f)?;
                paint_markers(s, painter, rect, &markers, id);
                if ptr.end {
                    if side.abs() < 0.2 {
                        return Err("Укажите сторону взгляда в стороне от линии.".into());
                    }
                    if !markers.fits(s) {
                        return Err("Стрелки выходят за поле чертежа. Выберите другую сторону или начните заново.".into());
                    }
                    if let Err(e) = cache.get(doc, c, &cut) {
                        self.draft = Some(if cut.kind == Kind::Straight {
                            Draft::CutEnd(cut.view, cut.a)
                        } else {
                            Draft::Trace(cut.view, trace)
                        });
                        return Err(format!("{e} Исправьте линию или нажмите Esc.").into());
                    }
                    self.draft = Some(Draft::Placement(cut));
                }
            }
            Some(Draft::Placement(mut cut)) => {
                cut.at = p;
                let check = preview(doc, c, s, cache, rect, painter, &cut, id);
                if ptr.end {
                    check?;
                    self.reset();
                    self.selected = Some(Pick::Cut(c.cuts.len()));
                    c.cuts.push(cut);
                }
            }
            _ => self.reset(),
        }
        Ok(())
    }
}
