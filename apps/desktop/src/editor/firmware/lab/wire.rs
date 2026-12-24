//! Curved cable geometry is shared by drawing, hit-testing and preview.
//! Only the editable waypoints are stored in the document.
use super::canvas::{View, at};
use super::*;
pub(super) const MAX_BENDS: usize = 16;
pub(super) struct BendDrag {
    pub wire: usize,
    pub index: usize,
    pub before: Scene,
}

pub(super) fn nodes(scene: &Scene, w: &Wire) -> Vec<Pos2> {
    std::iter::once(at(scene, w.a))
        .chain(w.via.iter().copied())
        .chain([at(scene, w.b)])
        .map(Pos2::from)
        .collect()
}
pub(super) fn rounded(path: &[Pos2]) -> Vec<Pos2> {
    if path.len() < 3 {
        return path.to_vec();
    }
    let mut line = vec![path[0]];
    for window in path.windows(3) {
        let [prev, center, next] = [window[0], window[1], window[2]];
        let (a, b) = (prev - center, next - center);
        let radius = 13.0_f32.min(a.length() * 0.45).min(b.length() * 0.45);
        if radius < 0.01 {
            continue;
        }
        let (start, end) = (
            center + a.normalized() * radius,
            center + b.normalized() * radius,
        );
        line.push(start);
        for n in 1..=10 {
            let t = n as f32 / 10.;
            line.push(start.lerp(center, t).lerp(center.lerp(end, t), t));
        }
    }
    line.push(*path.last().unwrap());
    line.dedup_by(|a, b| a.distance(*b) < 0.02);
    line
}
fn distance(p: Pos2, pair: &[Pos2]) -> f32 {
    sim::distance(p.into(), pair[0].into(), pair[1].into())
}
pub(super) fn near(scene: &Scene, w: &Wire, xy: Pos2) -> bool {
    rounded(&nodes(scene, w))
        .windows(2)
        .any(|s| distance(xy, s) <= 6.)
}
fn bend_at(w: &Wire, p: Pos2) -> Option<usize> {
    w.via.iter().position(|&b| Pos2::from(b).distance(p) < 10.)
}
fn segment_at(s: &Scene, w: &Wire, p: Pos2) -> usize {
    nodes(s, w)
        .windows(2)
        .enumerate()
        .min_by(|(_, a), (_, b)| distance(p, a).total_cmp(&distance(p, b)))
        .map_or(0, |(i, _)| i)
}
impl Lab {
    pub(super) fn bend_hit(&self, p: Point) -> Option<usize> {
        if self.tools.pending.is_some() {
            return None;
        }
        let Selection::Wire(w) = self.tools.selected? else {
            return None;
        };
        bend_at(&self.scene.wires[w], p.into())
    }
    pub(super) fn begin_bend(&mut self, wire: usize, from: Point) {
        self.tools.selected = Some(Selection::Wire(wire));
        let before = self.scene.clone();
        let w = &before.wires[wire];
        let index = if let Some(index) = bend_at(w, from.into()) {
            index
        } else {
            if w.via.len() >= MAX_BENDS {
                self.fail("Достигнут предел в 16 изгибов. Удалите лишнюю точку.".into());
                return;
            }
            let index = segment_at(&before, w, from.into());
            self.scene.wires[wire].via.insert(index, from);
            index
        };
        self.tools.bend = Some((wire, index));
        self.tools.bending = Some(BendDrag {
            wire,
            index,
            before,
        });
    }
    pub(super) fn move_bend(&mut self, mut pt: Point, snap: bool) {
        if let Some(BendDrag { wire, index, .. }) = self.tools.bending.as_ref() {
            if snap {
                let line = nodes(&self.scene, &self.scene.wires[*wire]);
                for axis in 0..2 {
                    for n in [line[*index], line[*index + 2]] {
                        if (n[axis] - pt[axis]).abs() < 6. {
                            pt[axis] = n[axis];
                            break;
                        }
                    }
                }
            }
            self.scene.wires[*wire].via[*index] = pt;
        }
    }
    pub(super) fn end_bend(&mut self, cancel: bool) {
        if let Some(drag) = self.tools.bending.take() {
            if cancel {
                self.scene = drag.before;
                self.tools.bend = None;
            } else {
                self.remember(drag.before)
            }
        }
    }
    pub(super) fn remove_bend(&mut self) -> bool {
        if let Some((w, i)) = self.tools.bend.take()
            && self.tools.selected == Some(Selection::Wire(w))
            && i < self.scene.wires[w].via.len()
        {
            self.change(|s| {
                s.wires[w].via.remove(i);
            });
            true
        } else {
            false
        }
    }
    pub(super) fn draw_wire(&self, p: &Painter, v: View, i: usize, w: &Wire) {
        let selected = self.tools.selected == Some(Selection::Wire(i));
        let path = nodes(&self.scene, w);
        let c = COLORS[w.color];
        stroke(p, v, &path, c, selected);
        if selected {
            for (j, &pt) in w.via.iter().enumerate() {
                let pos = v.screen(pt);
                let r = (v.scale * 5.).clamp(4., 8.);
                p.circle(pos, r, WHITE, Stroke::new(1.7, p.colors().accent));
                if self.tools.bend == Some((i, j)) {
                    p.circle_filled(pos, r * 0.57, p.colors().accent);
                }
            }
        } else if v.scale > 0.54
            && let Some(h) = [w.a, w.b].into_iter().find(|h| h.0 == 0)
            && let Some(pair) = path
                .windows(2)
                .filter(|s| (s[1].y - s[0].y).abs() < 0.1 && (s[1].x - s[0].x).abs() > 125.)
                .max_by(|a, b| a[0].distance(a[1]).total_cmp(&b[0].distance(b[1])))
        {
            let ctr = v.screen(pair[0].lerp(pair[1], 0.5).into());
            // Keep the wire pigment, but lift its caption off a dark canvas.
            let c = p.colors().pair(c, c.lerp_to_gamma(Color32::WHITE, 0.52));
            let text = p.layout_no_wrap(
                self.scene.controller.pin_name(h.1),
                FontId::proportional((12. * v.scale).clamp(10., 17.)),
                c,
            );
            let r = Rect::from_center_size(ctr, text.size() + vec2(14., 6.));
            p.rect(r, 5., p.colors().panel, Stroke::new(1.25, c), StrokeKind::Inside);
            p.galley(ctr - text.size() * 0.5, text, c);
        }
    }
}
pub(super) fn stroke(p: &Painter, v: View, path: &[Pos2], c: Color32, selected: bool) {
    let scale = v.scale;
    let pts: Vec<_> = rounded(path)
        .into_iter()
        .map(|pos| v.screen(pos.into()))
        .collect();
    if pts.len() < 2 {
        return;
    }
    let width = (7. * scale).max(3.);
    let shadow = pts.iter().map(|q| *q + vec2(0., 2.1 * scale)).collect();
    p.add(Shape::line(
        shadow,
        Stroke::new(width + 1., Color32::from_black_alpha(42)),
    ));
    if selected {
        p.add(Shape::line(
            pts.clone(),
            Stroke::new(width + 5., Color32::from_rgb(128, 192, 255)),
        ));
    }
    let edge = c.gamma_multiply(0.65).to_opaque();
    p.add(Shape::line(pts.clone(), Stroke::new(width, edge)));
    p.add(Shape::line(pts.clone(), Stroke::new(width * 0.76, c)));
    p.add(Shape::line(
        pts.iter().map(|q| *q - vec2(0., width * 0.14)).collect(),
        Stroke::new(width * 0.16, Color32::from_white_alpha(85)),
    ));
    for pt in [pts[0], *pts.last().unwrap()] {
        p.circle(
            pt,
            width * 0.8,
            c,
            Stroke::new((1.2 * scale).max(1.), Color32::from_rgb(20, 41, 66)),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curved_path_endpoints_and_tight_bends() {
        let path = [
            pos2(0., 0.),
            pos2(0., 60.),
            pos2(40., 60.),
            pos2(40., 62.),
            pos2(40., 62.),
            pos2(60., 62.),
        ];
        let out = rounded(&path);
        assert_eq!(out.first(), path.first());
        assert_eq!(out.last(), path.last());
        assert!(!out.contains(&path[1]));
        assert!(out.iter().all(|p| p.is_finite() && p.x >= 0. && p.y <= 62.));
    }
    #[test]
    fn route_change_keeps_terminals_and_is_reversible() {
        let mut lab = Lab::new(Scene::blink());
        let initial = lab.scene.clone();
        let w = 2;
        lab.begin_bend(w, [644., 336.]);
        lab.move_bend([644., 362.], false);
        lab.end_bend(false);
        let edited = lab.scene.clone();
        assert_eq!(edited.wires[w].via, vec![[644., 362.]]);
        assert_eq!(edited.wires[w].a, initial.wires[w].a);
        assert_eq!(edited.wires[w].b, initial.wires[w].b);
        assert_eq!(Scene::decode(&edited.encode().unwrap()).unwrap(), edited);
        lab.begin_bend(w, [644., 362.]);
        lab.move_bend([645., 396.], true);
        lab.end_bend(true);
        assert_eq!(lab.scene, edited);
        lab.history(false);
        assert_eq!(lab.scene, initial);
        lab.history(true);
        assert_eq!(lab.scene, edited);
        lab.begin_bend(w, [644., 362.]);
        lab.end_bend(false);
        assert!(lab.remove_bend());
        assert_eq!(lab.scene, initial);
    }
}
