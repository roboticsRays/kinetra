//! Direct manipulation starts only after egui distinguishes a drag from a click.
use super::*;
use crate::editor::model_tree::Scope;

pub(in crate::editor) struct ComponentDrag {
    revision: u64,
    body: usize,
    rows: Vec<usize>,
    grab: Pos2,
    last: Pos2,
    point: V,
    projection: Projection,
    pub(in crate::editor) camera: Camera,
    pub(in crate::editor) preview: Option<Box<Document>>,
}

impl Document {
    // A rigid follower is also a handle for its leader. Move every independent
    // body in the occurrence. The solver places dependent bodies exactly once.
    fn drag_members(&self, body: usize) -> Result<Vec<usize>> {
        let mut rows = vec![body];
        let mut cursor = 0;
        while cursor < rows.len() {
            let i = rows[cursor];
            cursor += 1;
            let part = &self.parts[i];
            if self.grounded(i) {
                return Err(format!("«{}» закреплён", self.name(i)).into());
            }
            if self.views.modules.drive_pose(part.spec.model_id).is_some() {
                return Err("Положение компонента задаёт вал".into());
            }
            let scope = self.body_scope(i);
            if matches!(scope, Scope::Component(_))
                && !rows[..cursor - 1]
                    .iter()
                    .any(|&j| self.body_scope(j) == scope)
            {
                for j in self.scope_rows(scope) {
                    if !rows.contains(&j) {
                        rows.push(j);
                    }
                }
            }
            for m in &part.spec.component.mates {
                if !m.disabled && matches!(m.kind, Rigid | Parent) && !rows.contains(&m.target) {
                    rows.push(m.target);
                }
            }
        }
        Ok(rows)
    }

    fn translated_component(&self, rows: &[usize], delta: V) -> Result<Document> {
        let mut d = self.clone();
        for &i in rows {
            let part = &self.parts[i];
            if self.grounded(i) {
                return Err("Компонент закреплён".into());
            }
            if part
                .spec
                .component
                .mates
                .iter()
                .any(|m| !m.disabled && (matches!(m.kind, Rigid | Parent) || m.kind.is_pair()))
            {
                continue;
            }
            let mut spec = part.spec.clone();
            spec.component.pose.t = add(spec.component.pose.t, delta);
            d.parts[i] = Rc::new(part.with_local_geometry(spec)?);
        }
        d.solve_pose(self)?;
        d.check_contacts(self)?;
        Ok(d)
    }
}

impl ComponentDrag {
    pub(super) fn moved(&self, original: &Document) -> bool {
        self.revision == original.revision && self.preview.as_ref().is_some_and(|d| {
            d.parts[self.body].spec.component.pose != original.parts[self.body].spec.component.pose
        })
    }

    fn offset(&self, r: Rect, pos: Pos2) -> V {
        // Intersect both rays with the screen-parallel plane through the grab.
        // Using the original projection prevents cumulative drift and handles perspective.
        let proj = &self.projection;
        let normal = proj.ray(proj.origin).1;
        let at = |p: Pos2| {
            let (origin, dir) = proj.ray((p - r.min).into());
            add(
                origin,
                mul(dir, dot(sub(self.point, origin), normal) / dot(dir, normal)),
            )
        };
        sub(at(pos), at(self.grab))
    }
}

impl Editor {
    fn start_component_drag(&mut self, r: Rect, grab: Pos2, pos: Pos2) -> Result<()> {
        let Some(projection) = self.scene_projection(r) else {
            return Ok(());
        };
        let Some(hit) = self.hits_at(r, grab)?.first().copied() else {
            return Ok(());
        };
        let body = hit.body;
        // A single loose solid in a part document retains the normal orbit gesture.
        if self.doc.parts.len() == 1
            && !self.is_assembly()
            && !matches!(self.doc.body_scope(body), Scope::Component(_))
        {
            return Ok(());
        }
        let rows = self.doc.drag_members(body)?;
        self.take_edit()?;
        for &i in &rows {
            let candidates = self.doc.parts[i]
                .spec
                .component
                .mates
                .iter()
                .enumerate()
                .filter(|(_, m)| m.draggable() && !rows.contains(&m.target));
            // Choose the closest direction across all handles on this body.
            // A slider can own both its guide and the connecting rod's pin.
            let mut found = false;
            let grip = candidates
                .flat_map(|(k, _)| {
                    found = true;
                    self.joint_grips(r, &projection, Some((i, k)))
                })
                .max_by(|(_,_,a), (_,_,b)| {
                    let score = |g: &Grip| {
                        let direction = if g.slide.is_some() {
                            g.line
                        } else {
                            (grab - g.center).rot90()
                        };
                        direction.normalized().dot(pos - grab).abs()
                    };
                    score(a).total_cmp(&score(b))
                });
            if let Some((_, k, grip)) = grip {
                self.begin_joint_drag(i, k, grip, projection, grab);
                return Ok(());
            }
            if found {
                return Err("Не удалось определить ось соединения".into());
            }
        }
        self.message.clear();
        self.assembly.placement.component = Some(ComponentDrag {
            revision: self.doc.revision,
            body,
            rows,
            grab,
            last: grab,
            point: hit.point,
            projection,
            camera: self.camera,
            preview: None,
        });
        Ok(())
    }

    pub(in crate::editor) fn handle_component_drag(&mut self, ui: &Ui, res: &Response, r: Rect) {
        let pos = ui.input(|s| s.pointer.interact_pos());
        if !ui.input(|s| s.pointer.primary_down()) {
            self.assembly.placement.blocked_drag = false;
        }
        if res.drag_started_by(PointerButton::Primary)
            && !self.joint_interaction()
            && !self.assembly.open
            && self.history_editable()
            && self.can_drag_component()
            && !self.body_command()
            && !self.direct_datum()
            && !self.direct_shape()
            && !self.controls.picking()
            && self.controls.mirror.is_none()
            && self.config_panel.is_none()
            && !self.solo
            && !ui.input(|s| s.modifiers.any())
            && let Some(grab) = ui
                .input(|s| s.pointer.press_origin())
                .filter(|p| r.contains(*p))
            && let Some(pos) = pos
            && let Err(err) = self.start_component_drag(r, grab, pos)
        {
            self.assembly.placement.blocked_drag = true;
            self.message = err.to_string();
        }
        let Some(mut drag) = self.assembly.placement.component.take() else {
            return;
        };
        if drag.revision != self.doc.revision
            || ui.input(|s| s.key_pressed(Key::Escape) || !s.focused)
        {
            self.assembly.placement.blocked_drag = ui.input(|s| s.pointer.primary_down());
            self.texture = None;
            self.message.clear();
            return;
        }
        if let Some(p) = pos
            && p != drag.last
        {
            drag.last = p;
            if p.distance(drag.grab) < 0.1 {
                drag.preview = None;
                self.texture = None;
                self.message.clear();
            } else {
                match self.doc.translated_component(&drag.rows, drag.offset(r, p)) {
                    Ok(mut d) => {
                        d.selected = Some(drag.body);
                        drag.camera = d.motion_camera(self.camera, &drag.projection, r);
                        drag.preview = Some(Box::new(d));
                        self.texture = None;
                        self.message.clear();
                    }
                    Err(e) => self.message = e.to_string(),
                }
            }
        }
        if ui.input(|s| s.pointer.primary_down()) {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            self.assembly.placement.component = Some(drag);
        } else if drag.moved(&self.doc) && let Some(d) = drag.preview {
            self.texture = None;
            self.change(*d);
            if self.doc.revision != drag.revision {
                self.camera = drag.camera;
            }
        }
    }

    pub(super) fn begin_joint_drag(
        &mut self,
        i: usize,
        k: usize,
        grip: Grip,
        projection: Projection,
        grab: Pos2,
    ) {
        if !self.begin_edit() { return; }
        let value = grip.reading(&self.doc.parts[i].spec.component.mates[k]).0;
        self.assembly.placement.active = Some((i, k));
        self.assembly.placement.drag = Some(Drag {
            original: Box::new(self.doc.clone()),
            i,
            k,
            grip,
            camera: self.camera,
            projection,
            grab,
            last: grab,
            value,
            applied: value,
            changed: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assembly() -> Result<Document> {
        let mut d = Document::default();
        for id in 1..=3 {
            let x = 20. * id as f64;
            let s = Profile {
                tool: Tool::Rect,
                points: vec![[x, 0.], [x + 10., 10.]],
                depth: 10.,
                model_id: id,
                ..Default::default()
            };
            d.parts.push(Rc::new(s.make()?));
        }
        d.sync_build(&Document::default());
        Ok(d)
    }

    #[test]
    fn movement_validates_changed_sketches() -> Result<()> {
        let mut d = assembly()?;
        d.sketches.push(Profile {
            model_id: 4,
            tool: Tool::Rect,
            points: vec![[0., 0.], [8., 8.]],
            ..Default::default()
        });
        d.sync_build(&Document::default());
        d.solve()?;
        let mut changed = d.clone();
        changed.sketches[0].points[0][0] = f64::INFINITY;
        assert!(changed.solve_pose(&d).is_err());
        assert!(changed.solve().is_err());
        Ok(())
    }

    #[test]
    fn assembly_drag_container_and_nested_ground_are_atomic() -> Result<()> {
        let mut d = assembly()?;
        let parent = Scope::Component(100);
        d.views.tree.containers.insert(100, None);
        d.views.tree.containers.insert(101, Some(100));
        d.views.tree.owners.extend([(1, 100), (2, 101)]);
        let rows = d.drag_members(0)?;
        assert_eq!(rows, [0, 1]);
        let delta = [13., -7., 4.];
        let moved = d.translated_component(&rows, delta)?;
        assert_eq!(moved.parts[0].spec.component.pose.t, delta);
        assert_eq!(moved.parts[1].spec.component.pose.t, delta);
        assert!(Rc::ptr_eq(&d.parts[2], &moved.parts[2]));
        d.set_grounded(Scope::Component(101), None, true)?;
        d.set_grounded(parent, None, true)?;
        let mut saved = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
        assert!(saved.grounded(0) && saved.grounded(1) && !saved.grounded(2));
        saved.set_grounded(parent, None, false)?;
        assert!(!saved.grounded(0) && saved.grounded(1));
        assert!(saved.drag_members(0).is_err());
        assert!(saved.translated_component(&rows, delta).is_err());
        Ok(())
    }

    #[test]
    fn assembly_drag_rigid_follower_and_grounded_joint() -> Result<()> {
        let d = assembly()?;
        let mut w = Wizard {
            members: vec![1, 0],
            kind: Some(Rigid),
            pivot: Some(Ref {
                p: [0.; 3],
                n: BASIS[2],
            }),
            ..Default::default()
        };
        let (rigid, _, _) = d.add_placed(&w)?;
        let delta = [1., 2., 3.];
        let moved = rigid.translated_component(&rigid.drag_members(1)?, delta)?;
        for i in [0, 1] {
            assert_eq!(moved.parts[i].spec.component.pose.t, delta);
        }
        w.kind = Some(Prismatic);
        let (mut slider, i, k) = d.add_placed(&w)?;
        slider.set_grounded(Scope::Root, Some(i), true)?;
        assert!(slider.with_joint_value(i, k, 5.).is_err());
        slider.set_grounded(Scope::Root, Some(i), false)?;
        assert_eq!(
            slider.with_joint_value(i, k, 5.)?.parts[i]
                .spec
                .component
                .pose
                .t[2],
            5.
        );
        Ok(())
    }
}
