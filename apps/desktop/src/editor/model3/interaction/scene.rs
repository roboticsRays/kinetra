use super::*;
use crate::view::Projection;
#[derive(Clone)]
pub(super) struct SceneBounds {
    revision: u64,
    visible: Vec<usize>,
    lo: [f32; 3],
    hi: [f32; 3],
}
impl SceneBounds {
    fn new(e: &Editor, visible: Vec<usize>) -> Self {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for &i in &visible {
            for q in &e.doc.parts[i].mesh.positions {
                for (j, a) in [q.x as f32, q.y as f32, q.z as f32].into_iter().enumerate() {
                    lo[j] = lo[j].min(a);
                    hi[j] = hi[j].max(a);
                }
            }
        }
        Self {
            revision: e.doc.revision,
            visible,
            lo,
            hi,
        }
    }
}

pub(super) fn screen(q: [f64; 3], proj: Projection, r: Rect) -> Pos2 {
    let [x, y, _] = proj.point(q.map(|v| v as f32));
    r.min + vec2(x, y)
}
fn edge_at(mesh: &Mesh, face: u32, pos: Pos2, r: Rect, proj: Projection) -> Option<usize> {
    let mut best = None;
    let mut distance = 8.;
    for (id, pts) in mesh.edges.iter().enumerate() {
        if !mesh
            .edge_faces
            .get(id)
            .is_some_and(|faces| faces.contains(&face))
            || detail::EdgeKey::from(mesh, id).is_err()
        {
            continue;
        }
        for pair in pts.windows(2) {
            let [a, b] = [pair[0], pair[1]].map(|q| screen([q.x, q.y, q.z], proj, r));
            let v = b - a;
            let d =
                pos.distance(a + v * ((pos - a).dot(v) / v.length_sq().max(1e-10)).clamp(0., 1.));
            if d < distance {
                distance = d;
                best = Some(id);
            }
        }
    }
    best
}
impl Panel {
    fn scene_body(&mut self, e: &mut Editor, r: Rect, pos: Pos2) -> Result<bool> {
        let hits = e.hits_at(r, pos)?;
        let key = self.op.key.clone();
        let other = key == "split_body" && !self.live.need_body && self.active.is_some();
        let Some(&hit) = hits
            .iter()
            .find(|h| !h.is_cut() && (!other || Some(h.body) != self.active))
        else {
            return Ok(false);
        };
        let i = hit.body;
        if self.live.transform.pivot {
            self.pick_pivot(e, hit.point)?;
            return Ok(false);
        }
        if key == "press_pull" {
            let edge = e
                .scene_projection(r)
                .and_then(|proj| edge_at(&e.doc.parts[i].mesh, hit.id, pos, r, proj));
            e.select_hit(hit);
            if let Some(id) = edge {
                e.begin_finish(true);
                e.controls.picked.push(id);
            } else {
                e.start_direct("offset_face");
            }
            e.last_action = Some("press_pull");
            return Ok(true);
        }
        if matches!(self.target, Target::Edit(..)) {
            return Ok(false);
        }
        if self.live.reference == Reference::Destination {
            self.pick_destination(e, i, hit.id, hit.point)?;
        } else if self.live.reference == Reference::Source {
            if matches!(key.as_str(), "split_face" | "replace_face") {
                Support::pick(e.doc.parts[i].local(), hit.id)
                    .map_err(|_| "Выберите плоскую грань")?;
            }
            e.select_hit(hit);
            self.active = Some(i);
            self.target = Target::Append(i);
            self.op.attach(e, i);
            if key == "align" {
                let pose = e.doc.parts[i].spec.component.pose;
                self.op.args["from"] = json!(Pose::default().relative(pose).point(hit.point));
            }
            self.live.reference = Reference::Destination;
        } else if self.live.need_body {
            self.active = Some(i);
            self.target = Target::Append(i);
            self.live.need_body = false;
            self.op.tool = None;
            self.live.options.extras.clear();
            if key == "split_body" {
                self.reset_split(&e.doc.parts[i]);
            }
        } else if key == "combine" {
            self.toggle_tool(e, i)?;
        } else if key == "split_body" {
            let target = self.active.ok_or("Выберите тело")?;
            self.op.set_cutter(
                &e.doc.parts[i],
                e.doc.parts[target].spec.component.pose,
                hit.id as usize,
            )?;
        } else if (uses_face(&key) && !matches!(key.as_str(), "split_face" | "replace_face"))
            || matches!(
                key.as_str(),
                "move" | "scale" | "rib" | "web" | "emboss" | "cell_grid"
            )
        {
            e.select_hit(hit);
            self.active = Some(i);
            self.target = Target::Append(i);
            self.op.attach(e, i);
            self.live.need_face = false;
        } else if let Some(src) = self.op.derived.as_mut() {
            let id = e.doc.parts[i].spec.model_id;
            if let Some(idx) = src.inputs.iter().position(|v| v.id == id) {
                src.inputs.remove(idx);
            } else {
                src.inputs
                    .push(Operand::new(&e.doc.parts[i], Pose::default())?);
            }
        }
        self.live.render = None;
        self.error.clear();
        Ok(false)
    }
    fn reset_split(&mut self, part: &Part) {
        if let Some((lo, hi)) = part.local_box {
            self.op.args = json!({"plane":"XY","offset":linked::clean_default((lo[2]+hi[2])*0.5)});
        }
    }
    fn choose_section(&mut self, e: &Editor, i: usize) -> Result<()> {
        let src = &e.doc.sketches[i];
        if let Some(n) = self.op.sections.iter().position(|c| c.id == src.model_id) {
            if self.key() == "loft" {
                self.op.sections.remove(n);
            } else {
                self.op.sections.truncate(n);
                self.op.args.as_object_mut().unwrap().remove("curves");
            }
        } else {
            let pose = match self.target {
                Target::Append(i) | Target::Edit(i, Some(_)) => e.doc.parts[i].spec.component.pose,
                _ => Pose::default(),
            };
            let index = self
                .op
                .sections
                .len()
                .min(sections::bounds(self.key()).1 - 1);
            self.op.set_section(src, pose, index)?;
        }
        self.error.clear();
        Ok(())
    }
    fn draw_trial(&mut self, e: &mut Editor, ui: &Ui, r: Rect, p: &Painter) -> Projection {
        let doc = if self.live.preview && self.hint().is_none() {
            self.live.trial.as_deref().unwrap_or(&e.doc)
        } else {
            &e.doc
        };
        let visible = (0..e.doc.parts.len())
            .filter(|&i| e.in_scene(i))
            .collect::<Vec<_>>();
        if self
            .live
            .bounds
            .as_ref()
            .is_none_or(|b| b.revision != e.doc.revision || b.visible != visible)
        {
            self.live.bounds = Some(SceneBounds::new(e, visible));
            self.live.render = None;
        }
        let bounds = self.live.bounds.as_ref().unwrap();
        let (mut lo, mut hi) = (bounds.lo, bounds.hi);
        let mut cam = e.camera;
        if lo[0].is_finite() {
            cam.zoom *= 1.14;
        } else {
            (lo, hi) = e
                .sketch_overlay
                .visible_bounds(&e.doc)
                .unwrap_or(([-50., -50., -35.], [50., 50., 35.]));
        }
        let proj = Projection::new(cam, r.size().into(), lo, hi);
        let (size, cam) = preview_frame(
            ui,
            r,
            e.nav.fast,
            cam,
            e.nav.motion_until,
            self.is_dragging(),
        );
        if self
            .live
            .render
            .as_ref()
            .is_none_or(|(c, s, _)| *s != size || *c != cam)
        {
            let mut parts = doc
                .parts
                .iter()
                .enumerate()
                .filter(|(i, _)| {
                    !doc.hidden.contains(i) && (*i >= e.doc.parts.len() || e.in_scene(*i))
                })
                .map(|(i, part)| {
                    if Some(i) == self.active
                        && let Some((_, mesh)) = &self.live.motion
                    {
                        return if self.live.options.copy {
                            (&part.mesh, false)
                        } else {
                            (mesh.as_ref(), true)
                        };
                    }
                    (
                        &part.mesh,
                        if self.live.trial.is_some() && self.live.preview {
                            Some(i) == doc.selected
                        } else {
                            !self.live.need_body
                                && self.key() != "press_pull"
                                && (Some(i) == self.active || self.has_tool(part.spec.model_id))
                        },
                    )
                })
                .collect::<Vec<_>>();
            if self.live.options.copy
                && let Some((_, mesh)) = &self.live.motion
            {
                parts.push((mesh.as_ref(), true));
            }
            if !parts.is_empty() {
                let (img, _) = view::scene_framed(&parts, cam, size, None, None, Some((lo, hi)));
                self.live.render = Some((
                    cam,
                    size,
                    ui.ctx()
                        .load_texture("model-trial", img, TextureOptions::LINEAR),
                ));
            }
        }
        if let Some((_, _, texture)) = &self.live.render {
            p.image(
                texture.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        proj
    }
}
impl Editor {
    pub(in crate::editor) fn interaction_scene(
        &mut self,
        ui: &mut Ui,
        res: &Response,
        r: Rect,
        p: &Painter,
    ) -> bool {
        if !self
            .model_tool
            .as_ref()
            .is_some_and(|m| m.live.enabled && m.raw.is_none())
        {
            return false;
        }
        let mut m = self.model_tool.take().unwrap();
        let fit = !m.is_dragging() && self.navigate_scene(ui, res, r);
        if self.nav.grid {
            self.scene_grid(p, r);
        }
        let proj = m.draw_trial(self, ui, r, p);
        let overlay = self.paint_sketches(p, r);
        self.paint_datums(p, r, overlay);
        let mut done = false;
        if placeable(m.key()) && !matches!(m.target, Target::Edit(..)) {
            m.place_scene(self, ui, res, r, p, proj);
        } else if !m.transform_handles(self, ui, res, r, p, proj) {
            let pos = res.hover_pos().or_else(|| res.interact_pointer_pos());
            let sketch = if m.key() == "press_pull" || sections::uses_sketch(m.key()) {
                pos.and_then(|pos| {
                    self.sketch_overlay
                        .hit_profile(&self.doc, overlay?, p, r, pos)
                })
            } else {
                None
            };
            if m.key() == "press_pull"
                && let Some(i) = m
                    .live
                    .placement
                    .sketch
                    .take()
                    .or_else(|| sketch.filter(|_| res.clicked() && !fit))
            {
                self.last_sketch = Some(self.doc.sketches[i].model_id);
                self.begin_pull(None);
                if let (Some(cmd), Some(projection), Some(pos)) =
                    (&mut self.pull, overlay, pos.filter(|_| res.clicked()))
                {
                    cmd.select_at(&projection, (pos - r.min).into());
                }
                done = self.pull.is_some();
                if !done {
                    m.error = self.message.clone();
                }
                ui.ctx().request_repaint();
            } else if res.clicked()
                && !fit
                && let Some(pos) = pos
            {
                if let Some(i) = sketch {
                    if let Err(err) = m.choose_section(self, i) {
                        m.error = err.to_string();
                    }
                } else {
                    match m.scene_body(self, r, pos) {
                        Ok(ended) => done = ended,
                        Err(err) => m.error = err.to_string(),
                    }
                }
                ui.ctx().request_repaint();
            }
        }
        if !done {
            if let Some(s) = m.hint() {
                let rect = Rect::from_center_size(
                    r.center_bottom() - vec2(0., 40.),
                    vec2((r.width() - 16.).clamp(10., 440.), 36.),
                );
                p.rect_filled(rect, 6., Color32::WHITE);
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    s,
                    FontId::proportional(14.),
                    INK,
                );
            }
            self.model_tool = Some(m);
        }
        true
    }
}
