use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Delta {
    pub added: Vec<Trace>,
    pub moved_points: Vec<Pt>,
    pub removed: Vec<Vec<Pt>>,
    pub lost: Vec<String>,
    pub summary: String,
    pub regions: Option<Vec<sketch::Profile>>,
}
impl Studio2 {
    pub(super) fn trial_change(&self, op: &Op) -> Result<Delta> {
        let mut s = self.session.as_ref().ok_or("Нет сеанса")?.scratch();
        execute(&mut s, &op.0, &op.1)?;
        let mut after = Scene::read(&mut s)?;
        if let Some(msg) = after.error {
            return Err(msg.into());
        }
        let current: BTreeMap<_, _> = self.scene.lines.iter().map(|l| (&l.id, l)).collect();
        let next: BTreeSet<_> = after.lines.iter().map(|l| &l.id).collect();
        let removed = self
            .scene
            .lines
            .iter()
            .filter(|l| !next.contains(&l.id))
            .map(|l| l.path.clone())
            .collect();
        let rules: BTreeSet<_> = after.rules.iter().map(|r| &r.0).collect();
        let lost = self
            .scene
            .rules
            .iter()
            .filter(|(id, _, _)| !rules.contains(id))
            .map(|r| r.0.clone())
            .collect();
        let mut summary = format!(
            "После применения · кривых {} · областей {} · размеров {} · связей {}",
            after.lines.len(),
            after.profiles.len(),
            after.dimension_ids.len(),
            after.rules.len().saturating_sub(after.dimension_ids.len())
        );
        let regions = self
            .cache
            .as_ref()
            .and_then(|b| {
                if op.0 == "move" && !self.copy {
                    b.resolve(&after.profiles).ok()
                } else if modify::corner(&op.0) {
                    b.corner_selection(&self.scene, &after)
                } else {
                    None
                }
            })
            .map(|ids| ids.into_iter().map(|i| after.profiles[i].clone()).collect());
        if self.has_modify_dialog() {
            summary = format!(
                "После применения · кривых {} · областей {}",
                after.lines.len(),
                after.profiles.len()
            );
        }
        if regions.is_none()
            && let Some(msg) = self
                .cache
                .as_ref()
                .and_then(|b| b.selection_warning(&after.profiles))
        {
            if !summary.is_empty() {
                summary.push_str(" · ");
            }
            summary.push_str(&msg);
        }
        after.lines.retain(|l| {
            current.get(&l.id).is_none_or(|old| {
                old.path != l.path
                    || (old.guide, old.infinite, old.axis) != (l.guide, l.infinite, l.axis)
            })
        });
        let mut moved_points = Vec::new();
        if op.0 == "move" && !after.view.hide_points {
            let before: BTreeMap<_, _> =
                self.scene.points.iter().map(|(id, p, _)| (id, p)).collect();
            for (id, point, _) in &after.points {
                if !after.hidden.contains(id) && before.get(id).copied() != Some(point) {
                    moved_points.push(*point);
                }
            }
        }
        Ok(Delta {
            added: after.lines,
            moved_points,
            removed,
            lost,
            summary,
            regions,
        })
    }
    pub(super) fn preview_changes(&mut self, hit: Option<(&str, Pt)>) {
        let command = self.tool.as_str();
        let params = match command {
            "trim" | "extend" | "break" => hit.map(|(curve, at)| json!({"curve":curve,"at":at})),
            "mirror"
            | "offset"
            | "fillet"
            | "chamfer.equal_distance"
            | "chamfer.two_distance"
            | "chamfer.distance_angle"
            | "pattern.rectangular"
            | "pattern.circular"
            | "move"
            | "scale"
            | "construction"
            | "infinite"
            | "centerline"
                if (!self.picks.is_empty() || !self.pattern_edit.is_empty())
                    && (!self.has_modify_dialog() || self.edit_ready()) =>
            {
                self.args().ok()
            }
            _ => None,
        };
        let Some(params) = params else {
            self.change_preview = None;
            return;
        };
        let op = (command.to_owned(), params);
        if self
            .change_preview
            .as_ref()
            .is_some_and(|(key, _)| *key == op)
        {
            return;
        }
        self.change_preview = Some((
            op.clone(),
            self.trial_change(&op).map_err(|e| e.to_string()),
        ));
    }
    pub(super) fn change_overlay(
        &self,
        paint: &Painter,
        rect: Rect,
        screen: impl Fn(Pt) -> Pos2,
        used: &mut Vec<Rect>,
    ) {
        let Some((_, preview)) = &self.change_preview else {
            return;
        };
        let mut origin = rect.left_top() + vec2(16., 78.);
        let mut caption = |text: String, color| {
            let galley = paint.layout(
                text,
                FontId::proportional(13.),
                color,
                (rect.width() - 145.).max(60.),
            );
            let area = display::place_dimension(
                Rect::from_min_size(origin, galley.size()),
                rect.shrink(5.),
                used,
            );
            used.push(area.expand(2.));
            paint.rect_filled(area.expand(2.), 3., paint.colors().panel.gamma_multiply(230. / 255.));
            paint.galley(area.min, galley, color);
            origin.y = area.bottom() + 5.;
        };
        match preview {
            Ok(delta) => {
                let preview_copy = self.is_pattern() || self.tool == "mirror";
                let ink = if self.tool == "move" {
                    Color32::from_rgb(0, 144, 154)
                } else if preview_copy {
                    Color32::from_rgb(116, 128, 145)
                } else if self.tool == "offset" {
                    Color32::from_rgb(193, 91, 94)
                } else if self.is_profile_edit() {
                    Color32::from_rgb(0, 157, 209)
                } else {
                    paint.colors().accent
                };
                for line in &delta.added {
                    let path = line.path.iter().copied().map(&screen).collect::<Vec<_>>();
                    if line.axis || line.guide || line.infinite {
                        display::auxiliary(paint, &path, line.axis, line.infinite, ink);
                    } else {
                        paint.add(Shape::line(
                            path,
                            Stroke::new(
                                if preview_copy {
                                    1.45
                                } else if self.is_profile_edit() {
                                    2.1
                                } else {
                                    2.8
                                },
                                ink,
                            ),
                        ));
                    }
                }
                for path in &delta.removed {
                    paint.add(Shape::line(
                        path.iter().copied().map(&screen).collect(),
                        Stroke::new(2.2, paint.colors().error),
                    ));
                }
                for &p in &delta.moved_points {
                    paint.circle(screen(p), 3.5, ink, Stroke::new(1., Color32::WHITE));
                }
                if !self.has_modify_dialog() {
                    caption(delta.summary.clone(), paint.colors().ink);
                }
                if !delta.lost.is_empty() && self.tool != "move" {
                    caption(
                        format!("Будут удалены условия · {}", delta.lost.join(", ")),
                        paint.colors().error,
                    );
                }
            }
            Err(msg) => {
                caption(msg.chars().take(105).collect(), paint.colors().error);
            }
        }
    }
}
