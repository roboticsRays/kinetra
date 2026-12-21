//! Recover runs of literal segments before the first parametric operation.
//! The journal and Undo boundaries stay unchanged. For all other inputs use
//! the normal command handler, including its diagnostics at the original step.
use super::*;
use cad_values::Vec2;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Segment {
    points: [End; 2],
    #[serde(default)]
    construction: bool,
    #[serde(default)]
    infer: bool,
    #[serde(default)]
    closed: bool,
    #[serde(default = "connect")]
    connect: bool,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum End {
    Literal(Pt),
    Named(String),
}
fn connect() -> bool {
    true
}
fn segment(op: &Op) -> Option<Segment> {
    if op.0 != "line" || !op.1.is_object() {
        return None;
    }
    let line = Segment::deserialize(&op.1).ok()?;
    (!line.closed).then_some(line)
}

// The native line tool attaches to the earliest existing point within
// 1e-6 mm. Near misses require a solver pass, so defer those to the engine.
fn endpoint(sk: &sketch::Sketch, end: &End, connect: bool) -> Option<(Pt, Option<usize>, bool)> {
    let p = match end {
        End::Named(name) => {
            let i = sk.resolve_point(name)?;
            let q = sk.point(i)?;
            return Some(([q.x, q.y], Some(i), false));
        }
        End::Literal(p) => *p,
    };
    let i = nearest(sk, p, connect)?;
    Some((p, i.filter(|&k| k != 0), i == Some(0)))
}
fn nearest(sk: &sketch::Sketch, p: Pt, connect: bool) -> Option<Option<usize>> {
    if !connect {
        return Some(None);
    }
    for (i, q) in sk.points.iter().enumerate() {
        let q = [q.pos.x, q.pos.y];
        if p == q {
            return Some(Some(i));
        }
        if (p[0] - q[0]).abs() <= 1e-6 && dist(p, q) <= 1e-6 {
            return None;
        }
    }
    Some(None)
}

impl Book {
    pub(super) fn line_prefix(
        &self,
        s: &mut Session,
        actions: &[Action],
        end: usize,
    ) -> Option<usize> {
        const MIN: usize = 8;
        if end < MIN || self.clips.iter().any(|c| c.frozen.is_none()) {
            return None;
        }
        let mut lines = Vec::new();
        for a in actions {
            if a.start >= end || a.suppressed || a.count != 1 {
                break;
            }
            let Some(line) = segment(&self.ops[a.start]) else {
                break;
            };
            lines.push(line);
        }
        if lines.len() < MIN {
            return None;
        }
        let id = s.active_sketch?;
        let mut sk = s.doc.sketch(id).ok()?.clone();
        if sk.points.len() != 1 || !sk.curves.is_empty() || !sk.constraints.is_empty() {
            return None;
        }
        {
            let mut batch = sk.batch();
            for (line, action) in lines.iter().zip(actions) {
                let before = batch.sketch().points.len();
                let (a, start, anchor_a) = endpoint(batch.sketch(), &line.points[0], line.connect)?;
                let (b, finish, anchor_b) =
                    endpoint(batch.sketch(), &line.points[1], line.connect)?;
                let length = dist(a, b);
                if length < 1e-6 {
                    return None;
                }
                let axis = if line.infer {
                    let dx = b[0] - a[0];
                    let dy = b[1] - a[1];
                    let axis = if dy == 0. {
                        Some(true)
                    } else if dx == 0. {
                        Some(false)
                    } else {
                        if dx.abs().min(dy.abs()) <= length * 1.1e-9 {
                            return None;
                        }
                        None
                    };
                    // A closing segment may have an implied axis. A referenced
                    // start may infer a perpendicular. Leave those to sketch.line.
                    if axis.is_some() && start.is_some() && finish.is_some() {
                        return None;
                    }
                    if matches!(line.points[0], End::Named(_)) {
                        for c in batch.sketch().curves.iter() {
                            let sketch::CurveKind::Line { a: i, b: j } = c.kind else {
                                return None;
                            };
                            if start != Some(i) && start != Some(j) {
                                continue;
                            }
                            let u = batch.sketch().point(j)? - batch.sketch().point(i)?;
                            if axis.is_some() && (u.x == 0. || u.y == 0.) {
                                continue;
                            }
                            if (dx * u.x + dy * u.y).abs() <= length * u.x.hypot(u.y) * 1.1e-9 {
                                return None;
                            }
                        }
                    }
                    axis
                } else {
                    None
                };
                // Ordinary ends merge. At the fixed origin SolidCraft retains
                // the new endpoint and adds a coincident constraint instead.
                let i = batch
                    .add_line(
                        Vec2::new(a[0], a[1]),
                        Vec2::new(b[0], b[1]),
                        start,
                        finish,
                        None,
                    )
                    .ok()?;
                let curve = &batch.sketch().curves[i];
                let sketch::CurveKind::Line { a, b } = curve.kind else {
                    return None;
                };
                let mut ids = batch
                    .sketch()
                    .points
                    .iter()
                    .skip(before)
                    .map(|p| p.id.clone())
                    .collect::<Vec<_>>();
                ids.push(curve.id.clone());
                if let Some(horizontal) = axis {
                    let k = if horizontal {
                        sketch::ConstraintKind::Horizontal { l: i }
                    } else {
                        sketch::ConstraintKind::Vertical { l: i }
                    };
                    ids.push(batch.add_constraint(k, None).ok()?);
                }
                for (anchor, q) in [(anchor_b, b), (anchor_a, a)] {
                    if anchor {
                        ids.push(
                            batch
                                .add_constraint(
                                    sketch::ConstraintKind::Coincident { p: 0, q },
                                    None,
                                )
                                .ok()?,
                        );
                    }
                }
                if !action.created.is_empty() && action.created != ids {
                    return None;
                }
            }
        }
        for (c, l) in sk.curves.iter_mut().zip(&lines) {
            c.construction = l.construction;
        }
        *s.doc_mut().sketch_mut(id).ok()? = sk;
        s.refresh();
        s.undo.clear();
        s.log.clear();
        Some(lines.len())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn compare(ops: Vec<Op>, count: usize) {
        let mut book = Book::default();
        let mut slow = book.replay().unwrap();
        for op in ops {
            let reply = execute(&mut slow, &op.0, &op.1).unwrap();
            book.append_action(vec![op], history::outputs(&reply));
        }
        let mut fast = Book::default().replay().unwrap();
        assert_eq!(
            book.line_prefix(&mut fast, &book.actions, book.ops.len()),
            Some(count)
        );
        book.play_from(&mut fast, count, book.ops.len()).unwrap();
        let id = fast.active_sketch.unwrap();
        assert_eq!(slow.doc.sketch(id).unwrap(), fast.doc.sketch(id).unwrap());
        let a = Scene::read(&mut slow).unwrap();
        let b = Scene::read(&mut fast).unwrap();
        assert_eq!(a.points, b.points);
        assert_eq!(a.status, b.status);
        assert_eq!(a.areas, b.areas);
        let full = book.replay().unwrap();
        assert_eq!(slow.doc.sketch(id).unwrap(), full.doc.sketch(id).unwrap());
        let part = book.at(9).unwrap();
        assert_eq!(part.doc.sketch(id).unwrap().curves.len(), 9);
        book.actions[3].created = vec!["wrong".into()];
        assert!(book.replay().is_err());
    }
    #[test]
    fn separate_and_attached_lines_match_native_commands() {
        for connect in [false, true] {
            let mut ops = vec![];
            for k in 0..15 {
                ops.push(("line".into(),json!({"points":[[k,2*(k%2)],[k+1,2-2*(k%2)]],"connect":connect,"construction":k%4==3})));
            }
            ops.push(("constraint.horizontal".into(), json!({"line":"l6"})));
            compare(ops, 15);
        }
    }
    #[test]
    fn closed_loops_and_branches_match_native_commands() {
        let mut ops = vec![];
        for i in [3, 20, 40] {
            let corners = [[i, 0], [i + 10, 0], [i + 10, 10], [i, 10], [i, 0]];
            for pair in corners.windows(2) {
                ops.push(("line".into(), json!({"points":pair})))
            }
        }
        ops.push(("line".into(), json!({"points":[[13,10],[20,10]]})));
        ops.push(("circle.center".into(), json!({"center":[8,5],"radius":1})));
        compare(ops, 13)
    }
    #[test]
    fn inferred_axes_and_referenced_chain_match_native_commands() {
        let mut ops = vec![("line".into(), json!({"points":[[0,0],[4,2]],"infer":true}))];
        for i in 1..13 {
            ops.push((
                "line".into(),
                json!({"points":[format!("l{i}.end"),[4*(i+1),2+2*((i+1)/2)]],"infer":true}),
            ));
        }
        compare(ops, 13)
    }
    #[test]
    fn malformed_lines_are_checked_by_the_command_handler() {
        for v in [
            json!({"points":[[1,2],[5,4]],"path":"x"}),
            json!({"points":[[1,2],[1,2]]}),
        ] {
            let mut b = Book::default();
            for i in 0..9 {
                b.ops
                    .push(("line".into(), json!({"points":[[i,1],[i+1,3]]})));
            }
            b.ops.push(("line".into(), v));
            assert!(b.replay().err().unwrap().to_string().contains("10"));
        }
    }
}
