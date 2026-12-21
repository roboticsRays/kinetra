use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Delta {
    pub added: Vec<Trace>,
    pub removed: Vec<Vec<Pt>>,
    pub lost: Vec<String>,
    pub summary: String,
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
        if let Some(msg) = self
            .cache
            .as_ref()
            .and_then(|b| b.selection_warning(&after.profiles))
        {
            summary.push_str(&format!(" · {msg}"));
        }
        after.lines.retain(|l| {
            current.get(&l.id).is_none_or(|old| {
                old.path != l.path
                    || (old.guide, old.infinite, old.axis) != (l.guide, l.infinite, l.axis)
            })
        });
        Ok(Delta {
            added: after.lines,
            removed,
            lost,
            summary,
        })
    }
    pub(super) fn preview_changes(&mut self, hit: Option<(&str, Pt)>) {
        let command = self.tool.as_str();
        let params = match command {
            "trim" | "extend" | "break" => hit.map(|(curve, at)| json!({"curve":curve,"at":at})),
            "mirror"
            | "offset"
            | "fillet"
            | "chamfer"
            | "chamfer.two_distance"
            | "chamfer.angle"
            | "pattern.rectangular"
            | "pattern.circular"
            | "move"
            | "scale"
            | "construction"
            | "infinite"
            | "centerline"
                if !self.picks.is_empty() || !self.pattern_edit.is_empty() =>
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
    pub(super) fn change_overlay(&self, paint: &Painter, rect: Rect, screen: impl Fn(Pt) -> Pos2) {
        let Some((_, preview)) = &self.change_preview else {
            return;
        };
        let origin = rect.left_top() + vec2(16., 40.);
        match preview {
            Ok(delta) => {
                for line in &delta.added {
                    let path = line.path.iter().copied().map(&screen).collect::<Vec<_>>();
                    if line.axis || line.guide || line.infinite {
                        display::auxiliary(paint, &path, line.axis, line.infinite, TEAL);
                    } else {
                        paint.add(Shape::line(path, Stroke::new(2.8, TEAL)));
                    }
                }
                for path in &delta.removed {
                    paint.add(Shape::line(
                        path.iter().copied().map(&screen).collect(),
                        Stroke::new(2.2, Color32::DARK_RED),
                    ));
                }
                paint.text(
                    origin,
                    Align2::LEFT_TOP,
                    &delta.summary,
                    FontId::proportional(13.),
                    INK,
                );
                if !delta.lost.is_empty() {
                    paint.text(
                        origin + vec2(0., 19.),
                        Align2::LEFT_TOP,
                        format!("Будут удалены условия · {}", delta.lost.join(", ")),
                        FontId::proportional(13.),
                        Color32::DARK_RED,
                    );
                }
            }
            Err(msg) => {
                paint.text(
                    origin,
                    Align2::LEFT_TOP,
                    msg.chars().take(105).collect::<String>(),
                    FontId::proportional(13.),
                    Color32::DARK_RED,
                );
            }
        }
    }
}
