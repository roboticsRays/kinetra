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
        let Some(Kind::Finish { round, size, .. }) = &ctl.current else {
            return;
        };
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
        let trial = self.detail_spec(i).and_then(|spec| spec.make());
        self.controls.finish.part = match trial {
            Ok(p) => Some(Rc::new(p)),
            Err(err) => {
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
        let Some(Kind::Finish { edges, .. }) = &self.controls.current else {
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
        let anchor = if self.controls.slot.is_some() {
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
        if let Some(q) = anchor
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
            let Some(Kind::Finish { size, .. }) = &mut self.controls.current else {
                return true;
            };
            if self
                .controls
                .dimension
                .show(ui, res, xy(q), axis, size, "мм", 0.001..=10000.)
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
