//! Re-evaluate only the selected source curves, including hidden ones.
//! The document graph has already solved each source before its consumers.
use super::*;
use std::collections::BTreeMap;

// Do not sort a sketch line by X/Y as for a pair of solid silhouettes.
// The two endpoints retain their identity even when a line rotates.
pub(super) fn reduce_edge(path: &mut Vec<Pt>) -> bool {
    if let [a, b] = path.as_slice() {
        return dist(*a, *b) >= 1e-6;
    }
    geometry::reduce(path)
}

// Projected vertices belong to their source. A temporary coincidence with
// the target origin or with another source must not merge their point IDs.
pub(super) fn operation(path: &[Pt], guide: bool) -> Op {
    let mut op = Studio2::project_op(path, guide);
    if matches!(op.0.as_str(), "line" | "circle.center" | "arc.three_point") {
        op.1["connect"] = json!(false);
    }
    op
}

fn source_paths(
    source: &Profile,
    target: &extrusion::Frame,
    ids: &BTreeSet<&str>,
) -> Result<BTreeMap<String, Vec<Pt>>> {
    let map = PlaneMap::new(source, target);
    let mut paths = BTreeMap::new();
    // Use the same upgrade as the displayed overlay for old point-only sketches.
    let mut legacy;
    let book = if let Some(book) = &source.book {
        book
    } else {
        legacy = Draft::new(source.clone(), None);
        legacy.studio_start();
        if let Some(book) = &legacy.spec.book {
            book
        } else {
            for trace in Sketch::polygon(&source.points).scene.lines {
                if ids.contains(trace.id.as_str()) {
                    paths.insert(
                        trace.id,
                        trace.path.into_iter().map(|p| map.project(p)).collect(),
                    );
                }
            }
            return Ok(paths);
        }
    };
    let session = book.replay()?;
    let state = session.model.state();
    let sk = &state
        .sketch(session.active_sketch.ok_or("Нет исходного эскиза")?)
        .ok_or("Нет геометрии исходного эскиза")?
        .sketch;
    for (i, c) in sk.curves.iter().enumerate() {
        if ids.contains(c.id.as_str()) {
            paths.insert(
                c.id.clone(),
                sk.polyline(i)
                    .into_iter()
                    .map(|p| map.project([p.x, p.y]))
                    .collect(),
            );
        }
    }
    let pose = assembly::Pose::from_frame(source.sketch_frame());
    for w in &sk.wires {
        if ids.contains(w.id.as_str()) {
            let path = w
                .pts
                .iter()
                .map(|p| {
                    let [x, y] = book.placed([p.x, p.y]);
                    preview3d::plane_point(target, pose.point([x, y, p.z + source.offset]))
                })
                .collect();
            paths.insert(w.id.clone(), path);
        }
    }
    Ok(paths)
}

// A change of curvature may change the number of samples chosen at 0.005 mm.
// Keep the journal's vertex count and endpoints. Split the least accurate
// chord first, as in the initial simplification, without changing other IDs.
fn fit_polyline(points: &[Pt], count: usize) -> Vec<Pt> {
    let last = points.len() - 1;
    if count > points.len() {
        // Retain every original vertex and subdivide the intervening edges.
        let mut out = vec![points[0]];
        for (i, pair) in points.windows(2).enumerate() {
            let steps = (i + 1) * (count - 1) / last - i * (count - 1) / last;
            for j in 1..steps {
                let t = j as f64 / steps as f64;
                out.push(std::array::from_fn(|k| {
                    pair[0][k] + t * (pair[1][k] - pair[0][k])
                }));
            }
            out.push(pair[1]);
        }
        return out;
    }
    let split = |i: usize, j: usize| {
        (i + 1..j)
            .map(|k| {
                (
                    nearest(&[points[i], points[j]], points[k]).to_bits(),
                    k,
                    i,
                    j,
                )
            })
            .max()
    };
    let mut candidates = std::collections::BinaryHeap::new();
    candidates.extend(split(0, last));
    let mut selected = BTreeSet::from([0, last]);
    while selected.len() < count {
        let Some((_, k, i, j)) = candidates.pop() else {
            break;
        };
        selected.insert(k);
        candidates.extend(split(i, k));
        candidates.extend(split(k, j));
    }
    selected.into_iter().map(|i| points[i]).collect()
}

impl Book {
    pub(in crate::editor::atelier) fn update_sketch_projections(
        &mut self,
        doc: &Document,
        target: &extrusion::Frame,
    ) -> Result<bool> {
        // One replay per source, even for a whole contour or several rings.
        let mut sources = BTreeMap::<u64, Vec<(&str, usize)>>::new();
        for link in &self.links {
            if !link.frozen
                && let Some(id) = &link.sketch_curve
            {
                sources
                    .entry(link.source_id)
                    .or_default()
                    .push((id, link.op));
            }
        }
        let mut changed = false;
        for (id, links) in sources {
            let src = doc
                .sketches
                .iter()
                .find(|p| p.model_id == id && id != 0)
                .ok_or_else(|| format!("Не найден исходный эскиз #{id}"))?;
            let ids = links.iter().map(|&(curve, _)| curve).collect();
            let paths = source_paths(src, target, &ids)?;
            for (curve, i) in links {
                let original = paths.get(curve).ok_or_else(|| {
                    format!("В эскизе #{id} отсутствует ребро {curve}. Восстановите его или разорвите связь проекции.")
                })?;
                let mut path = original.clone();
                if !reduce_edge(&mut path) {
                    return Err(format!("Ребро {curve} эскиза #{id} проецируется в точку").into());
                }
                let op = self.ops.get_mut(i).ok_or("Нет операции проекции эскиза")?;
                if op.0 == "line"
                    && path.len() > 3
                    && let Some(n) = op.1["points"].as_array().map(Vec::len)
                    && n > 3
                    && n != path.len()
                    && geometry::primitive(&path, false).is_none()
                {
                    path = fit_polyline(original, n);
                }
                let next = operation(&path, op.1["construction"] == true);
                // Changing the number of generated points can silently retarget
                // downstream dimensions. Let the user resolve a topology change.
                if op.0 != next.0
                    || (op.0 == "line"
                        && op.1["points"].as_array().map(Vec::len) != Some(path.len()))
                {
                    return Err(format!("Изменился тип или состав ребра {curve} эскиза #{id}. Пересоздайте проекцию или разорвите связь.").into());
                }
                if *op != next {
                    *op = next;
                    changed = true;
                }
            }
        }
        Ok(changed)
    }
}
