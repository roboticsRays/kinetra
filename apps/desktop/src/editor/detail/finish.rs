use super::*;
use modify::{add, edge_at, screen, unit};

#[derive(PartialEq)]
struct Key {
    revision: u64,
    body: usize,
    slot: Option<usize>,
    edges: Vec<usize>,
    round: bool,
    size: f64,
    options: FinishSettings,
    expressions: [String; 4],
}
#[derive(Default)]
pub(super) struct Preview {
    pub(super) hidden: bool,
    last: Option<Key>,
    part: Option<Rc<Part>>,
    delay: PreviewDelay,
}
impl Preview {
    pub(super) fn invalid(&self) -> bool {
        !self.hidden && self.last.is_some() && self.part.is_none()
    }
}
impl Editor {
    pub(in crate::editor) fn finish_trial(&self, i: usize) -> Option<&Rc<Part>> {
        let state = &self.controls.finish;
        let key = state.last.as_ref()?;
        if state.hidden || key.body != i || key.revision != self.doc.revision {
            return None;
        }
        state.part.as_ref()
    }
    pub(super) fn preview_finish(&mut self, i: usize, ctx: &Context) {
        let ctl = &mut self.controls;
        let Some(Kind::Finish {
            round,
            size,
            options,
            ..
        }) = &ctl.current
        else {
            return;
        };
        if ctl.finish.hidden {ctl.missing=None;}
        if ctl.finish.hidden || ctl.slot.is_none() && ctl.picked.is_empty() {
            if ctl.finish.last.take().is_some() {
                ctl.finish.part = None;
                ctl.error.clear();
                self.texture = None;
            }
            return;
        }
        let key = Key {
            revision: self.doc.revision,
            body: i,
            slot: ctl.slot,
            round: *round,
            size: *size,
            options: *options,
            edges: ctl.picked.clone(),
            expressions: ctl.expressions.clone(),
        };
        if ctl.finish.last.as_ref() == Some(&key) {
            return;
        }
        if ctl
            .finish
            .delay
            .defer(ctx, ctx.input(|s| s.pointer.primary_down()))
        {
            return;
        }
        ctl.finish.last = Some(key);
        ctl.error.clear();
        self.controls.missing=None;
        let trial = self.detail_spec(i).and_then(|spec| spec.make().map_err(|e|{
            if e.is::<binding::Failure>() {
                let mut trial=self.doc.clone();
                if let Ok(part)=trial.parts[i].with_local_geometry(spec) {
                    trial.parts[i]=Rc::new(part);
                    return binding::capture(e,&trial);
                }
            }
            e
        }));
        self.controls.finish.part = match trial {
            Ok(p) => Some(Rc::new(p)),
            Err(err) => {
                self.controls.missing=binding::failure(&*err);
                self.controls.error = err.to_string();
                None
            }
        };
        self.texture = None;
        ctx.request_repaint();
    }

    pub(in crate::editor) fn finish_overlay(
        &mut self,
        ui: &mut Ui,
        res: &Response,
        p: &Painter,
        fit: bool,
    ) -> bool {
        let Some(Kind::Finish { edges, options, .. }) = &self.controls.current else {
            return false;
        };
        let Some(i) = self.doc.selected else {
            return false;
        };
        let r = res.rect;
        let Some(proj) = self.scene_projection(r) else {
            return true;
        };
        let xy = |q| screen(q, proj, r);
        let part = &self.doc.parts[i];
        let full = options.full;
        let separate = options.mode == SizeMode::Single && options.radii.is_some();
        let endpoints = if let Some(edge) = edges.last().filter(|_| self.controls.slot.is_some()) {
            Some(edge.ends.map(|q| part.spec.component.pose.point(q)))
        } else {
            self.controls
                .picked
                .last()
                .and_then(|&id| EdgeKey::from(&part.mesh, id).ok().map(|e| e.ends))
        };
        let anchor = if separate {
            let mut first = None;
            let n = if self.controls.slot.is_some() {
                edges.len()
            } else {
                self.controls.picked.len()
            };
            for j in 0..n {
                let q = if self.controls.slot.is_some() {
                    Some(part.spec.component.pose.point(edges[j].mid))
                } else {
                    EdgeKey::from(&part.mesh, self.controls.picked[j])
                        .ok()
                        .map(|k| k.mid)
                };
                if let Some(at) = q {
                    if j == 0 {
                        first = Some(at);
                    }
                    let label = xy(at) + vec2(-10., -10.);
                    p.circle_filled(label, 10., ui.colors().accent);
                    p.text(
                        label,
                        Align2::CENTER_CENTER,
                        (j + 1).to_string(),
                        FontId::proportional(13.),
                        Color32::WHITE,
                    );
                }
            }
            first
        } else if self.controls.slot.is_some() {
            edges.last().map(|k| part.spec.component.pose.point(k.mid))
        } else {
            self.controls
                .picked
                .last()
                .and_then(|&id| EdgeKey::from(&part.mesh, id).ok().map(|k| k.mid))
        };
        let draw = |mesh: &Mesh, id: usize, color: Color32| {
            if let Some(line) = mesh.edges.get(id) {
                let pts = line.iter().map(|q| xy([q.x, q.y, q.z])).collect::<Vec<_>>();
                p.add(Shape::line(pts.clone(), Stroke::new(4.5, Color32::WHITE)));
                p.add(Shape::line(pts, Stroke::new(2.6, color)));
            }
        };
        for &id in &self.controls.picked {
            draw(&part.mesh, id, BLUE);
        }
        if !full
            && let Some(q) = anchor
            && self.controls.expressions[0].is_empty()
        {
            let mid = part
                .world_box()
                .map(|(a, b)| add(a, add(b, a, -1.), 0.5))
                .unwrap_or_default();
            let d = unit(add(mid, q, -1.)).unwrap_or([0., 0., 1.]);
            // Keep the label outside a selected contour so a second click on
            // the same face can remove it, even on a narrow wall.
            let sign = if self.controls.picked.len() > 1 {
                -1.
            } else {
                1.
            };
            let axis = xy(add(q, d, sign)) - xy(q);
            let Some(Kind::Finish { size, options, .. }) = &mut self.controls.current else {
                return true;
            };
            let mut active = false;
            let (mut first, mut last) = (q, q);
            if options.mode == SizeMode::Variable
                && let Some(ends) = endpoints
            {
                first = ends[usize::from(options.flip)];
                last = ends[usize::from(!options.flip)];
                for (i, [t, rad]) in options.stations.iter_mut().enumerate() {
                    if *t == 0. {
                        continue;
                    }
                    let at = xy(add(first, add(last, first, -1.), *t));
                    p.circle(at, 4., BLUE, Stroke::new(1.5, Color32::WHITE));
                    let perp = vec2(-axis.y, axis.x) * if i % 2 == 0 { 1. } else { -1. };
                    active |= ui
                        .push_id(("station", i), |ui| {
                            self.controls.station_handles[i].show(
                                ui,
                                res,
                                at,
                                perp,
                                rad,
                                "мм",
                                0.001..=10000.,
                            )
                        })
                        .inner;
                }
            }
            if options.mode != SizeMode::Single {
                let angle = options.mode == SizeMode::Angle;
                let axis2 = if axis.length() < 0.02 {
                    vec2(1., 0.)
                } else {
                    -axis
                };
                let offset = if angle { vec2(0., -80.) } else { Vec2::ZERO };
                active |= ui
                    .push_id("secondary-finish", |ui| {
                        let (value, unit, max) = if angle {
                            (&mut options.angle, "°", 179.9)
                        } else {
                            (&mut options.second, "мм", 10000.)
                        };
                        self.controls.second_dimension.show(
                            ui,
                            res,
                            xy(last) + offset,
                            axis2,
                            value,
                            unit,
                            0.001..=max,
                        )
                    })
                    .inner;
            }
            if self
                .controls
                .dimension
                .show(ui, res, xy(first), axis, size, "мм", 0.001..=10000.)
                || active
            {
                return true;
            }
        }
        if !self.controls.picking() || fit {
            return true;
        }
        let Some(pos) = res.hover_pos().or_else(|| res.interact_pointer_pos()) else {
            return true;
        };
        if !r.contains(pos)
            || ui.input(|s| s.pointer.primary_down() && s.pointer.is_decidedly_dragging())
        {
            return true;
        }
        let hit = self
            .hits_at(r, pos)
            .unwrap_or_default()
            .into_iter()
            .find(|h| !h.is_cut());
        let Some(h) = hit else {
            return true;
        };
        let mesh = &self.doc.parts[h.body].mesh;
        let edge = edge_at(mesh, h.id, pos, r, proj);
        if full {
            self.preview_hit(res, h);
            match full_pick(mesh, h.id, edge) {
                Ok((pair, radius)) => {
                    for &id in &pair {
                        draw(mesh, id, Color32::from_rgb(0, 177, 223));
                    }
                    if res.clicked() {
                        self.select_hit(h);
                        self.controls.picked = pair.to_vec();
                        if let Some(Kind::Finish { size, .. }) = &mut self.controls.current {
                            *size = radius;
                        }
                        self.controls.error.clear();
                        self.texture = None;
                    }
                }
                Err(e) => {
                    if res.clicked() {
                        self.controls.error = e.to_string();
                        self.controls.picked.clear();
                    }
                }
            }
            return true;
        }
        if let Some(j) = edge {
            draw(mesh, j, Color32::from_rgb(0, 177, 223));
        } else {
            self.preview_hit(res, h);
        }
        if !res.clicked() {
            return true;
        }
        let ids = if let Some(j) = edge {
            vec![j]
        } else {
            mesh.edge_faces
                .iter()
                .enumerate()
                .filter_map(|(j, faces)| {
                    (faces.contains(&h.id) && EdgeKey::from(mesh, j).is_ok()).then_some(j)
                })
                .collect()
        };
        if ids.is_empty() {
            self.controls.error = "На грани нет доступных рёбер".into();
            return true;
        }
        if h.body != i {
            self.controls.picked.clear();
        }
        self.select_hit(h);
        let ctl = &mut self.controls;
        ctl.from_face = Some(h.id);
        if let Some(Kind::Finish { options, .. }) = &mut ctl.current
            && let Some(sizes) = options.radii
            && (ids.iter().all(|id| ctl.picked.contains(id)) || h.body != i)
        {
            if h.body != i || ctl.picked.first().is_some_and(|id| ids.contains(id)) {
                options.radii = None;
            } else {
                let mut new = sizes;
                for (slot, v) in new.iter_mut().zip(
                    ctl.picked
                        .iter()
                        .skip(1)
                        .zip(sizes)
                        .filter(|(k, _)| !ids.contains(k))
                        .map(|(_, x)| x),
                ) {
                    *slot = v;
                }
                options.radii = Some(new);
            }
        }
        if ids.iter().all(|id| ctl.picked.contains(id)) {
            ctl.picked.retain(|id| !ids.contains(id));
        } else {
            Controls::select_batch(&mut ctl.picked, ids, true, &mut self.message);
        }
        ctl.error.clear();
        self.message.clear();
        self.texture = None;
        ui.ctx().request_repaint();
        true
    }
}

impl FinishSettings {
    pub(super) fn round_options(&mut self, ui: &mut Ui, r: f64) {
        settings::field(ui, "Профиль", |ui| {
            settings::combo(
                ui,
                "blend-profile",
                &mut self.profile,
                &[
                    (0, "Касательность G1", true),
                    (1, "Кривизна G2", true),
                    (2, "По длине хорды", true),
                ],
            )
        });
        let mut enabled = self.setback > 0.;
        if ui.checkbox(&mut enabled, "Отступ от вершины").changed() {
            self.setback = if enabled { r * 2. } else { 0. };
        }
        if enabled {
            settings::field(ui, "Отступ", |ui| {
                settings::measure(
                    ui,
                    ui.max_rect(),
                    &mut self.setback,
                    true,
                    "мм",
                    1.,
                    0.001..=10000.,
                )
            });
            ui.small("Укажите три или более ребра с общей вершиной.");
        }
    }
    pub(super) fn station_fields(&mut self, ui: &mut Ui, r: f64) {
        let n = self.stations.iter().take_while(|v| v[0] > 0.).count();
        let mut remove = None;
        for i in 0..n {
            let lo = if i == 0 {
                0.1
            } else {
                self.stations[i - 1][0] * 100. + 0.1
            };
            let hi = if i + 1 == n {
                99.9
            } else {
                self.stations[i + 1][0] * 100. - 0.1
            };
            let [t, rad] = &mut self.stations[i];
            ui.horizontal(|ui| {
                ui.label(format!("№ {}", i + 1));
                let mut percent = *t * 100.;
                if ui
                    .add(
                        DragValue::new(&mut percent)
                            .speed(0.2)
                            .range(lo..=hi.max(lo))
                            .suffix(" %"),
                    )
                    .changed()
                {
                    *t = percent / 100.;
                }
                ui.add(
                    DragValue::new(rad)
                        .speed(0.05)
                        .range(0.001..=10000.)
                        .prefix("R ")
                        .suffix(" мм"),
                );
                if ui.small_button("×").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.stations[i..].rotate_left(1);
            self.stations[n - 1] = [0.; 2];
        } else if n < self.stations.len() && ui.button("+ Радиус на ребре").clicked() {
            // Bisect the widest unoccupied interval and preserve the current profile.
            let mut gap = (0., 0, [0., 0.]);
            let mut prev = [0., r];
            for i in 0..=n {
                let next = if i < n {
                    self.stations[i]
                } else {
                    [1., self.second]
                };
                if next[0] - prev[0] > gap.0 {
                    gap = (
                        next[0] - prev[0],
                        i,
                        [(next[0] + prev[0]) * 0.5, (next[1] + prev[1]) * 0.5],
                    );
                }
                prev = next;
            }
            self.stations[gap.1..].rotate_right(1);
            self.stations[gap.1] = gap.2;
        }
    }
}

pub(super) fn full_radius(mesh: &Mesh, ids: &[usize]) -> Result<f64> {
    Ok(super::cap::section(mesh,ids)?.radius)
}

fn full_pick(mesh: &Mesh, id: u32, near: Option<usize>) -> Result<([usize; 2], f64)> {
    Support::pick(mesh, id)?;
    let ids: Vec<_> = mesh
        .edge_faces
        .iter()
        .enumerate()
        .filter_map(|(i, f)| (f.contains(&id) && EdgeKey::from(mesh, i).is_ok()).then_some(i))
        .collect();
    if ids.len() > 64 {
        return Err("Слишком сложная граница".into());
    }
    let mut best = None;
    for (i, &a) in ids.iter().enumerate() {
        for &b in &ids[i + 1..] {
            if near.is_some_and(|e| e != a && e != b) {
                continue;
            }
            if let Ok(r) = full_radius(mesh, &[a, b])
                && r > 0.001
                && best.is_none_or(|(_, old)| r < old)
            {
                best = Some(([a, b], r));
            }
        }
    }
    best.ok_or_else(|| "Выберите плоский торец между двумя боковыми стенками".into())
}

#[test]
fn full_end_cap() -> Result<()> {
    let p = Profile {
        base: Some(model3::Op::new("box", None)),
        model_id: 1,
        ..Default::default()
    }
    .make()?;
    let mesh = p.local();
    let (pair, r) = mesh
        .edge_faces
        .iter()
        .flatten()
        .find_map(|&f| {
            full_pick(mesh, f, None)
                .ok()
                .filter(|(_, r)| (*r - 5.).abs() < 1e-5)
        })
        .ok_or("Нет средней грани")?;
    let b = p.body()?;
    let v = solidarcad_step::finish_contour(
        &b,
        &pair,
        r,
        solidarcad_step::EdgeTreatment::Constant {
            round: true,
            corner: false,
        },
        false,
    )?;
    assert!(v < 8000. && v > 7000., "{v}");
    Ok(())
}
