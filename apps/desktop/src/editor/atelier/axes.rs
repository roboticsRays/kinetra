//! The two datum axes are infinite in canvas space. The solver names them
//! x and y in every sketch plane, including a plane mounted on a face.
use super::*;

pub(super) fn is_axis(id: &str) -> bool {
    matches!(id, "x" | "y")
}

pub(super) fn snap_axis(reference: &str) -> Option<&str> {
    reference.strip_prefix("axis:").filter(|id| is_axis(id))
}

pub(super) fn accepts_axis(tool: &str) -> bool {
    matches!(
        tool,
        "@select"
            | "dimension"
            | "constraint.coincident"
            | "constraint.parallel"
            | "constraint.perpendicular"
            | "constraint.collinear"
            | "constraint.tangent"
            | "constraint.symmetry"
    )
}

pub(super) fn project(axis: &str, p: Pt) -> Pt {
    if axis == "x" { [p[0], 0.] } else { [0., p[1]] }
}

impl Studio2 {
    pub(super) fn axis_label(&self, id: &str) -> &'static str {
        match self.sketch_axis_labels[usize::from(id == "y")] {
            "Y" => "Ось Y",
            "Z" => "Ось Z",
            "U" => "Ось U",
            "V" => "Ось V",
            _ => "Ось X",
        }
    }

    pub(super) fn nearest_axis(&self, p: Pt, tol: f64) -> Option<&'static str> {
        if self.sketch_axes_hidden {
            return None;
        }
        let (x, y) = (p[0].abs(), p[1].abs());
        if y <= tol && y <= x {
            Some("x")
        } else if x <= tol {
            Some("y")
        } else {
            None
        }
    }

    // Axis picks are references, never targets for ordinary object dragging.
    pub(super) fn offer_axes(&self) -> bool {
        !self.sketch_axes_hidden
            && self.filters[1]
            && accepts_axis(&self.tool)
            && (self.tool != "constraint.symmetry" || self.picks.len() == 2)
            && (self.tool != "dimension" || self.picks.len() < 2)
    }

    pub(super) fn axis_only(&self) -> bool {
        self.picks.len() == 1 && is_axis(&self.picks[0])
    }

    pub(super) fn dimension_axis(&self) -> Option<(&str, &str)> {
        let [a, b] = self.picks.as_slice() else {
            return None;
        };
        if is_axis(a) {
            Some((a, b))
        } else if is_axis(b) {
            Some((b, a))
        } else {
            None
        }
    }

    // The automatic dimension type is needed before the label has been
    // placed, including when a value is typed immediately after picking.
    pub(super) fn axis_angle(&self) -> bool {
        self.axis_angle_lines().is_some()
    }

    fn axis_angle_lines(&self) -> Option<(usize, Pt, Pt)> {
        let (axis, id) = self.dimension_axis()?;
        if !self.straight_axis(id) || is_axis(id) {
            return None;
        }
        let l = self.scene.lines.iter().find(|l| l.id == id)?;
        let (a, b) = (*l.path.first()?, *l.path.last()?);
        let i = usize::from(axis == "x");
        ((b[i] - a[i]).abs() > 1e-9 * dist(a, b)).then_some((i, a, b))
    }

    // The solver picks one of four angles from the label position. Movement
    // within a sector needs a new layout, but no new solve.
    pub(super) fn axis_angle_sector(&self, p: Pt) -> Option<[bool; 2]> {
        let (i, a, b) = self.axis_angle_lines()?;
        let side = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        Some([p[i] >= 0., side >= 0.])
    }

    pub(super) fn axis_snap(&self, raw: Pt, r: f64) -> Option<interaction::Target> {
        if !self.palette.axes || dist(raw, [0., 0.]) <= r {
            return None;
        }
        let axis = self.nearest_axis(raw, r)?;
        Some(interaction::Target(
            project(axis, raw),
            Some(format!("axis:{axis}")),
            self.axis_label(axis),
        ))
    }

    pub(super) fn axis_anchors(&self) -> Vec<(Pt, String)> {
        if self.separate || spatial(&self.tool) || needed(&self.tool) == 0 {
            return Vec::new();
        }
        self.xy
            .iter()
            .zip(&self.palette.refs)
            .filter_map(|(&pt, name)| Some((pt, snap_axis(name.as_deref()?)?.to_owned())))
            .collect()
    }

    // A coordinate itself would stop tracking the axis after the first edit.
    // Bind only actual new nodes (never a radius handle, control click or an
    // existing point). Keep the creation and links in a single undo action.
    pub(super) fn attach_axes(
        &self,
        s: &mut Session,
        anchors: &[(Pt, String)],
    ) -> Result<Vec<(Op, V)>> {
        if anchors.is_empty() {
            return Ok(Vec::new());
        }
        let selected = {
            let state = s.model.state();
            let sk = &state
                .sketch(s.active_sketch.ok_or("Нет эскиза")?)
                .ok_or("Нет геометрии")?
                .sketch;
            let old: std::collections::HashSet<_> =
                self.scene.points.iter().map(|p| &p.0).collect();
            let mut selected = Vec::new();
            for (p, axis) in anchors {
                if let Some(point) = sk.points.iter().find(|q| {
                    q.link.is_none()
                        && !q.fixed
                        && !old.contains(&q.id)
                        && dist(*p, [q.pos.x, q.pos.y]) < 1e-6
                }) {
                    selected.push((point.id.clone(), axis));
                }
            }
            selected
        };
        let mut applied = Vec::new();
        for (point, axis) in selected {
            let params = json!({"a":point,"b":axis});
            let mut trial = s.scratch();
            let reply = execute(&mut trial, "constraint.coincident", &params)?;
            // E.g. a horizontal line whose first end already lies on X.
            if reply["redundant"] == true || reply["existing"] == true {
                continue;
            }
            *s = trial;
            applied.push((("constraint.coincident".to_owned(), params), reply));
        }
        Ok(applied)
    }
}
