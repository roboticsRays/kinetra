//! Pixel proximity for view.pick. Exact ray hits still come from the engine.
//! Work in physical pixels so a window pick and a model-frame pick use the
//! requested tolerance even when the desktop has fractional scaling.
use super::*;
use std::collections::BTreeSet;

type Point = [f64; 3];

struct Candidate {
    body: u64,
    edge: Option<usize>,
    point: Point,
    distance: f32,
    depth: f64,
}

impl Candidate {
    fn value(&self) -> V {
        let mut v =
            json!({"point":self.point,"distance_px":self.distance,"body":format!("B{}",self.body)});
        if let Some(i) = self.edge {
            v["index"] = json!(i);
        }
        v
    }
}

struct Sample {
    row: usize,
    pos: Vec2,
    origin: Point,
    dir: Point,
    surface: f64,
    preferred: Option<u64>,
    edge: Option<Candidate>,
    vertex: Option<Candidate>,
}

impl Sample {
    fn consider(
        &mut self,
        body: u64,
        edge: Option<usize>,
        point: Point,
        distance: f32,
        slack: f64,
    ) {
        let depth: f64 = (0..3)
            .map(|k| (point[k] - self.origin[k]) * self.dir[k])
            .sum();
        if depth < 0. || depth > self.surface + slack {
            return;
        }
        let slot = if edge.is_some() {
            &mut self.edge
        } else {
            &mut self.vertex
        };
        if slot.as_ref().is_none_or(|old| {
            if distance == old.distance && (depth - old.depth).abs() <= picking::TIE_MM {
                self.preferred == Some(body) && old.body != body
            } else {
                (distance, depth) < (old.distance, old.depth)
            }
        }) {
            *slot = Some(Candidate {
                body,
                edge,
                point,
                distance,
                depth,
            });
        }
    }

    fn finish(self, row: &mut V, pixel: &V) {
        if row["section_cap"] == true {
            return;
        }
        let miss = row.is_null();
        if miss && (self.edge.is_some() || self.vertex.is_some()) {
            *row = json!({"pixel":pixel,"body":null,"face":null});
        }
        for (key, hit) in [("edge", self.edge), ("vertex", self.vertex)] {
            if let Some(c) = hit
                && (miss || row["body"] == format!("B{}", c.body))
            {
                row[key] = c.value();
            }
        }
    }
}

fn along(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}

fn signed_distance(p: Point, clip: Option<(usize, f64, bool)>) -> f64 {
    clip.map_or(-1., |(k, v, rev)| if rev { v - p[k] } else { p[k] - v })
}

// One sweep over the scene for the entire batch. Reject pixels outside
// each segment's expanded interval before evaluating depth and distance.
pub(super) fn annotate(
    e: &Editor,
    proj: Projection,
    scale: f32,
    allowed: &BTreeSet<String>,
    positions: &[Vec2],
    radius: f32,
    rows: &mut [V],
    pixels: &[V],
) {
    let preferred = e
        .doc
        .selected
        .and_then(|i| e.doc.parts.get(i))
        .map(|p| p.spec.model_id);
    let mut samples = positions
        .iter()
        .enumerate()
        .map(|(row, &pos)| {
            let (origin, dir) = proj.ray(pos.into());
            let surface = if e.camera.style == Style::Wire {
                f64::INFINITY
            } else {
                rows[row]["depth"].as_f64().unwrap_or(f64::INFINITY)
            };
            Sample {
                row,
                pos: pos * scale,
                origin,
                dir,
                surface,
                preferred,
                edge: None,
                vertex: None,
            }
        })
        .collect::<Vec<_>>();
    samples.sort_by(|a, b| a.pos.x.total_cmp(&b.pos.x));
    let project = |v: Point| {
        let [x, y, _] = proj.point(v.map(|x| x as f32));
        vec2(x, y) * scale
    };
    for part in &e.doc.parts {
        let id = part.spec.model_id;
        if !allowed.contains(&format!("B{id}")) {
            continue;
        }
        let size = part.world_box().map_or(1., |(a, b)| {
            (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
        });
        let slack =
            solidcraft_engine::doc::display_quality::DisplayQuality::Coarse.chord(size) * 4.;
        for (index, line) in part.mesh.edges.iter().enumerate() {
            if line.len() < 2 || !part.mesh.edge_pickable(index) {
                continue;
            }
            let first = line[0];
            let last = line[line.len() - 1];
            // A closed circle has no pickable corner at the tessellation seam.
            if (first.x - last.x)
                .hypot(first.y - last.y)
                .hypot(first.z - last.z)
                > 1e-8
            {
                for p in [first, last] {
                    let p = [p.x, p.y, p.z];
                    if signed_distance(p, proj.clip) > 0. {
                        continue;
                    }
                    let screen = project(p);
                    let reach = radius + 1.;
                    let start = samples.partition_point(|s| s.pos.x < screen.x - reach);
                    for s in &mut samples[start..] {
                        if s.pos.x > screen.x + reach {
                            break;
                        }
                        let d = (screen - s.pos).length();
                        if d <= reach {
                            s.consider(id, None, p, d, slack);
                        }
                    }
                }
            }
            for segment in line.windows(2) {
                let mut a = [segment[0].x, segment[0].y, segment[0].z];
                let mut b = [segment[1].x, segment[1].y, segment[1].z];
                let da = signed_distance(a, proj.clip);
                let db = signed_distance(b, proj.clip);
                if da > 0. && db > 0. {
                    continue;
                }
                if da > 0. {
                    a = along(a, b, da / (da - db));
                } else if db > 0. {
                    b = along(a, b, da / (da - db));
                }
                let u = project(a);
                let v = project(b);
                let start = samples.partition_point(|s| s.pos.x < u.x.min(v.x) - radius);
                let d = v - u;
                for s in &mut samples[start..] {
                    if s.pos.x > u.x.max(v.x) + radius {
                        break;
                    }
                    if s.pos.y < u.y.min(v.y) - radius || s.pos.y > u.y.max(v.y) + radius {
                        continue;
                    }
                    let f = if d.length_sq() < 1e-10 {
                        // An edge viewed end-on must use its nearer end.
                        if proj.point(a.map(|q| q as f32))[2] >= proj.point(b.map(|q| q as f32))[2]
                        {
                            0.
                        } else {
                            1.
                        }
                    } else {
                        ((s.pos - u).dot(d) / d.length_sq()).clamp(0., 1.)
                    };
                    let distance = (s.pos - (u + f * d)).length();
                    if distance <= radius {
                        let t = proj.world_fraction(a, b, f as f64);
                        s.consider(id, Some(index), along(a, b, t), distance, slack);
                    }
                }
            }
        }
    }
    for s in samples {
        let i = s.row;
        s.finish(&mut rows[i], &pixels[i]);
    }
}
