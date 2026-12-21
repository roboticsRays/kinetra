//! Sweep a section along solved sketch curves. Only their IDs and the section
//! dimensions live in the feature. Display polylines never define the solid.
use super::*;
use assembly::Pose;
use cad_values::{Loop2, Plane, Region2, Vec2 as Point2, Vec3};
use kernel::PathSeg;
use solidarcad_step::{Body, BooleanOp};
use solidcraft_engine::geom::{Loop2Geom, Seg2Geom, Vec3Geom};
use std::collections::{BTreeSet, VecDeque};

mod panel;
mod scene;
#[cfg(test)]
mod tests;
pub(super) use panel::State;

const JOINT: f64 = 1e-5;
struct Curve {
    id: String,
    spans: Vec<PathSeg>,
}

fn curves(
    book: &atelier::Book,
    vars: &[atelier::Variable],
    pose: Pose,
    selected: Option<&[String]>,
) -> Result<Vec<Curve>> {
    let (session, id, _) = book.cutting_session(vars)?;
    let state = session.model.state();
    let sk = &state.sketch(id).ok_or("Нет геометрии эскиза")?.sketch;
    let world = |p| {
        let [x, y] = book.placed(p);
        Vec3::from(pose.point([x, y, 0.]))
    };
    let origin = world([0., 0.]);
    let plane = Plane {
        origin,
        x: world([1., 0.]) - origin,
        y: world([0., 1.]) - origin,
    };
    let mut list = Vec::new();
    for (i, c) in sk.curves.iter().enumerate() {
        if c.construction || selected.is_some_and(|ids| !ids.contains(&c.id)) {
            continue;
        }
        let segs = sk.exact_segs(i).unwrap_or_else(|| sk.segs(i));
        if !segs.is_empty() {
            list.push(Curve {
                id: c.id.clone(),
                spans: segs.iter().map(|s| PathSeg::of_sketch(&plane, s)).collect(),
            });
        }
    }
    Ok(list)
}

impl Curve {
    fn ends(&self) -> (Vec3, Vec3) {
        (self.spans[0].start(), self.spans.last().unwrap().end())
    }
}

// Grow in both directions. At a junction the user must choose a branch.
fn chain(list: &[Curve], seed: usize) -> VecDeque<(usize, bool)> {
    let mut order = VecDeque::from([(seed, false)]);
    let mut used = vec![false; list.len()];
    used[seed] = true;
    let (mut head, mut tail) = list[seed].ends();
    for front in [false, true] {
        while head.dist(tail) > JOINT && order.len() <= 1000 {
            let at = if front { head } else { tail };
            let mut next = list.iter().enumerate().filter_map(|(i, c)| {
                if used[i] {
                    return None;
                }
                let (a, b) = c.ends();
                if a.dist(at) <= JOINT {
                    Some((i, front, b))
                } else if b.dist(at) <= JOINT {
                    Some((i, !front, a))
                } else {
                    None
                }
            });
            let Some((i, flip, end)) = next.next() else {
                break;
            };
            if next.next().is_some() {
                break;
            }
            used[i] = true;
            if front {
                order.push_front((i, flip));
                head = end;
            } else {
                order.push_back((i, flip));
                tail = end;
            }
        }
    }
    order
}

fn ordered(list: &[Curve], ids: &[String], reverse: bool) -> Result<Vec<PathSeg>> {
    if ids.is_empty() || ids.len() > 1000 || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
    {
        return Err("Выберите от 1 до 1000 разных кривых".into());
    }
    if list.len() != ids.len() {
        return Err("Кривая траектории удалена или стала вспомогательной".into());
    }
    let seed = list
        .iter()
        .position(|c| c.id == ids[0])
        .ok_or("Начало пути потеряно")?;
    let order = chain(list, seed);
    if order.len() != list.len() {
        return Err("Выберите одну непрерывную цепочку без ветвлений".into());
    }
    let from_end = order.len() > 1 && order.back().unwrap().0 == seed;
    let mut path = Vec::new();
    for (i, flip) in order {
        let spans = &list[i].spans;
        if flip {
            path.extend(spans.iter().rev().map(PathSeg::reversed));
        } else {
            path.extend_from_slice(spans);
        }
    }
    // A selected end curve can itself be drawn towards the open end.
    if reverse ^ from_end {
        path = path.iter().rev().map(PathSeg::reversed).collect();
    }
    Ok(path)
}

fn trim(path: &mut Vec<PathSeg>, fraction: f64) -> Result<()> {
    if !(fraction > 0. && fraction <= 1.) {
        return Err("Доля пути должна быть больше 0 и не больше 1".into());
    }
    if fraction == 1. {
        return Ok(());
    }
    let lengths = path
        .iter()
        .map(|s| s.length().filter(|n| *n > 0.))
        .collect::<Option<Vec<_>>>()
        .ok_or("Кривая нулевой длины")?;
    let mut left = lengths.iter().sum::<f64>() * fraction;
    for (i, len) in lengths.into_iter().enumerate() {
        if left > len + 1e-9 {
            left -= len;
            continue;
        }
        path.truncate(i + 1);
        let t = (left / len).min(1.);
        if t >= 1. - 1e-12 {
            break;
        }
        match &mut path[i] {
            PathSeg::Line { a, b } => *b = *a + (*b - *a) * t,
            PathSeg::Arc { angle, .. } => *angle *= t,
            PathSeg::Curve { plane, seg } => {
                // Bezier parameter and arc length generally differ.
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..36 {
                    let mid = (lo + hi) * 0.5;
                    if PathSeg::of_sketch(plane, &seg.split_at(mid).0)
                        .length()
                        .ok_or("Не удалось измерить кривую")?
                        < left
                    {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                *seg = seg.split_at((lo + hi) * 0.5).0;
            }
            _ => return Err("Невозможно укоротить эту кривую".into()),
        }
        break;
    }
    Ok(())
}

fn region(section: &str, size: f64, wall: Option<f64>) -> Result<Region2> {
    if !(size > 0. && size.is_finite()) {
        return Err("Задайте положительный размер профиля".into());
    }
    let sides = match section {
        "circle" => 0,
        "square" => 4,
        "triangle" => 3,
        "hexagon" => 6,
        _ => return Err("Выберите профиль трубы".into()),
    };
    // Size is the diameter, square/triangle side, or hexagon width across flats.
    let radius = if sides == 3 {
        size / (2. * 3_f64.sqrt())
    } else {
        size / 2.
    };
    let contour = |r| {
        if sides == 0 {
            return Loop2::circle(Point2::ZERO, r);
        }
        let half = std::f64::consts::PI / sides as f64;
        let outer = r / half.cos();
        let pts = (0..sides)
            .map(|i| {
                let (s, c) = (half * (2 * i + 1) as f64).sin_cos();
                Point2::new(outer * c, outer * s)
            })
            .collect::<Vec<_>>();
        Loop2::polygon(&pts)
    };
    let mut holes = Vec::new();
    if let Some(w) = wall {
        if !(w > 0. && w < radius) {
            return Err(if sides == 0 {
                "Толщина стенки трубы должна быть положительной и меньше радиуса".into()
            } else {
                format!("Толщина стенки должна быть больше 0 и меньше {radius:.3} мм").into()
            });
        }
        holes.push(contour(radius - w).reversed());
    }
    Ok(Region2 {
        outer: contour(radius),
        holes,
    })
}

impl Op {
    fn pipe_path(&self) -> Result<Vec<PathSeg>> {
        let [src] = self.sections.as_slice() else {
            return Err("Укажите траекторию трубы".into());
        };
        let ids: Vec<String> = serde_json::from_value(self.args["curves"].clone())?;
        let list = curves(&src.book, &src.variables, src.local, Some(&ids))?;
        let mut path = ordered(&list, &ids, self.args["reverse"] == true)?;
        trim(
            &mut path,
            self.args
                .get("fraction")
                .map_or(Some(1.), V::as_f64)
                .ok_or("Проверьте долю пути")?,
        )?;
        Ok(path)
    }

    pub(super) fn build_pipe(&self, p: &Profile, base: Option<&Body>) -> Result<(Body, f64)> {
        if self.tool.is_some()
            || self.chain.is_some()
            || self.args.as_object().unwrap().keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "section"
                        | "diameter"
                        | "wall"
                        | "curves"
                        | "fraction"
                        | "reverse"
                        | "operation"
                )
            })
        {
            return Err("Проверьте параметры трубы".into());
        }
        let mut design = solidcraft_engine::doc::Document::new("Труба");
        atelier::parameters::install(&p.variables, &mut design)?;
        let length = |v: &V| -> Result<f64> {
            if let Some(n) = v.as_f64() {
                return Ok(n);
            }
            Ok(design.eval(
                v.as_str().ok_or("Укажите размер")?,
                solidcraft_engine::doc::expr::Kind::Length,
            )?)
        };
        let section = self.args["section"].as_str().ok_or("Укажите профиль")?;
        let profile = region(
            section,
            length(&self.args["diameter"])?,
            self.args.get("wall").map(length).transpose()?,
        )?;
        let path = self.pipe_path()?;
        let (origin, t) = path[0]
            .along(0.)
            .ok_or("Не удалось определить направление пути")?;
        let normal = Vec3::from(self.sections[0].local.frame()[2]);
        let x = normal
            .cross(t)
            .normalized()
            .ok_or("Проверьте начало пути")?;
        let plane = Plane {
            origin,
            x,
            y: t.cross(x),
        };
        let swept = kernel::sweep(&plane, &profile, &path)
            .map_err(|e| format!("Проверьте размер профиля и повороты пути. {e}"))?;
        let (tube, _) = Body::from_record(swept.try_record()?, true)?;
        let result = match (
            base,
            self.args
                .get("operation")
                .and_then(V::as_str)
                .unwrap_or("new"),
        ) {
            (None, "new") => tube,
            (Some(b), mode) => {
                let operation = match mode {
                    "join" => BooleanOp::Union,
                    "cut" => BooleanOp::Subtract,
                    "intersect" => BooleanOp::Intersect,
                    _ => return Err("Выберите операцию с телом".into()),
                };
                let (copy, _) = Body::from_record(&b.to_record()?.0, true)?;
                solidarcad_step::boolean(copy, tube, operation)?
                    .ok_or("Нет результата операции с телом")?
            }
            _ => return Err("Выберите целевое тело".into()),
        };
        let volume = result.volume(1e-9)?;
        if !volume.is_finite() || volume <= 0. {
            return Err("Нет объёма трубы".into());
        }
        Ok((result, volume))
    }
}
