//! One path evaluator for preview, edits and dependency-driven rebuilds.
use super::*;
use crate::editor::modify::{Point as P, add, cross, dot, unit};
mod reference;
pub(in crate::editor) use reference::Binding;

fn length(d: P) -> f64 {
    dot(d, d).sqrt()
}

/// Arc-length parametrisation. Transport the section frame between successive
/// tangents so turns larger than 180 degrees keep the correct rotation axis.
pub(in crate::editor) struct Route {
    pub samples: Vec<(f64, P, Pose)>,
    pub length: f64,
    pub closed: bool,
    arc: Option<(P, P, f64)>,
}
impl Route {
    pub fn new(guide: &Guide) -> Result<Self> {
        let line = &guide.line;
        if let Some((r, span)) = guide.circle
            && line.len() > 1
        {
            // Exact distance and tangent for circular edges, independent of tessellation.
            let (o, mut axis) = (guide.origin, guide.dir);
            if dot(cross(add(line[0], o, -1.), add(line[1], o, -1.)), axis) < 0. {
                axis = axis.map(|x| -x);
            }
            let mut route = Self {
                length: r * span,
                closed: (span - std::f64::consts::TAU).abs() < 1e-8,
                arc: Some((o, axis, r)),
                samples: vec![(0., line[0], Pose::default())],
            };
            for i in 1..=256 {
                let t = route.length * (i as f64 / 256.);
                let pose = route.at(t);
                route.samples.push((t, pose.t, pose));
            }
            return Ok(route);
        }
        let mut points = vec![];
        for &p in line {
            if points.last().is_none_or(|&q| length(add(p, q, -1.)) > 1e-9) {
                points.push(p);
            }
        }
        if points.len() < 2 {
            return Err("У траектории нет длины".into());
        }
        let dirs: Vec<_> = points
            .windows(2)
            .map(|p| unit(add(p[1], p[0], -1.)).ok_or("Недопустимый участок траектории"))
            .collect::<std::result::Result<_, _>>()?;
        let n = dirs.len();
        let closed = length(add(points[0], points[n], -1.)) < 1e-6;
        let mut samples = vec![];
        let mut distance = 0.;
        let mut pose = Pose::default();
        for (i, &p) in points.iter().enumerate() {
            if i > 0 {
                distance += length(add(p, points[i - 1], -1.));
                if i < n || closed {
                    let (a, b) = (dirs[i - 1], dirs[i % n]);
                    let v = cross(a, b);
                    if let Some(axis) = unit(v) {
                        pose.rotate(axis, length(v).atan2(dot(a, b)), [0.; 3]);
                    } else if dot(a, b) < 0. {
                        return Err("Траектория разворачивается на месте".into());
                    }
                }
            }
            samples.push((distance, p, pose));
        }
        Ok(Self {
            samples,
            length: distance,
            arc: None,
            closed,
        })
    }
    pub fn at(&self, s: f64) -> Pose {
        let s = if self.closed {
            s.rem_euclid(self.length)
        } else {
            s.clamp(0., self.length)
        };
        if let Some((o, axis, r)) = self.arc {
            let mut pose = Pose::default();
            pose.rotate(axis, s / r, [0.; 3]);
            pose.t = add(o, pose.dir(add(self.samples[0].1, o, -1.)), 1.);
            return pose;
        }
        let i = self
            .samples
            .partition_point(|a| a.0 <= s)
            .saturating_sub(1)
            .min(self.samples.len() - 2);
        let (s0, p, mut pose) = self.samples[i];
        let (s1, q, _) = self.samples[i + 1];
        pose.t = add(p, add(q, p, -1.), (s - s0) / (s1 - s0));
        pose
    }
    pub fn available(&self, start: f64, reverse: bool, both: bool) -> f64 {
        if self.closed {
            return self.length / if both { 2. } else { 1. };
        }
        if both {
            start.min(self.length - start)
        } else if reverse {
            start
        } else {
            self.length - start
        }
    }
}

// Remember the user's intent even if, on a later edit, a fixed length
// happens to equal the available distance or an offset reaches mid-path.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(in crate::editor) struct Fit {
    full: bool,
    anchor: Anchor,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Anchor {
    Offset,
    Middle,
    End,
}
impl Route {
    pub fn fit(&self, start: f64, value: f64, extent: bool, both: bool) -> Fit {
        let available = self.available(start, value < 0., both);
        let anchor = if (start - self.length).abs() < 1e-7 {
            Anchor::End
        } else if both && (start - self.length * 0.5).abs() < 1e-7 {
            Anchor::Middle
        } else {
            Anchor::Offset
        };
        Fit {
            full: extent && (value.abs() - available).abs() < 1e-7,
            anchor,
        }
    }
    pub fn placements(
        &self,
        count: usize,
        value: f64,
        extent: bool,
        both: bool,
        start: f64,
        follow: bool,
    ) -> Result<Vec<Pose>> {
        let n = (count - 1) as i32;
        let available = self.available(start, value < 0., both);
        let full = self.closed && extent && (value.abs() - available).abs() < 1e-7;
        let pitch = if full {
            if both {
                value * 2. / (2 * n + 1) as f64
            } else {
                value / count as f64
            }
        } else if extent {
            value / n as f64
        } else {
            value
        };
        let distance = pitch.abs() * n as f64;
        if !(0. ..=self.length + 1e-7).contains(&start)
            || value.abs() < 1e-8
            || !value.is_finite()
            || distance > available + 1e-7
            || self.closed && distance >= available - 1e-8
        {
            return Err(
                "Массив выходит за пределы пути. Уменьшите шаг или измените начало.".into(),
            );
        }
        let base = self.at(start);
        let inv = Pose::default().relative(base);
        let first = if both { -n } else { 1 };
        Ok((first..=n)
            .filter(|&i| i != 0)
            .map(|i| {
                let here = self.at(start + pitch * i as f64);
                if follow {
                    here.compose(inv)
                } else {
                    {
                        let mut pose = Pose::default();
                        pose.t = add(here.t, base.t, -1.);
                        pose
                    }
                }
            })
            .collect())
    }
}
// Do not replay a sketch or traverse every edge on each unrelated solve.
// A weak reference never keeps a removed body alive. The sketch snapshot
// also includes its mounting frame and evaluated document parameters.
#[derive(Clone)]
enum Input {
    Body(std::rc::Weak<Part>),
    Sketch(Rc<Profile>),
}
#[derive(Clone, Default)]
pub(in crate::editor) struct Cache {
    inputs: [Option<Input>; 2],
    poses: Vec<Pose>,
}
impl PartialEq for Cache {
    fn eq(&self, other: &Self) -> bool {
        self.poses == other.poses
            && self
                .inputs
                .iter()
                .zip(&other.inputs)
                .all(|(a, b)| match (a, b) {
                    (Some(Input::Body(a)), Some(Input::Body(b))) => a.ptr_eq(b),
                    (Some(Input::Sketch(a)), Some(Input::Sketch(b))) => a == b,
                    (None, None) => true,
                    _ => false,
                })
    }
}
impl Definition {
    // Resolve only changed inputs. Ordinary edits must not copy long paths
    // or the set of suppressed cells on every graph pass.
    pub(super) fn refreshed_guides(&self, doc: &Document) -> Result<Option<Self>> {
        let mut updated = None;
        for slot in 0..2 {
            let Some(guide) = &self.guides[slot] else {
                continue;
            };
            let Some(binding) = &guide.binding else {
                continue;
            };
            let cached = &self.path_cache.inputs[slot];
            let input = if let Some(id) = binding.body() {
                let i = doc
                    .row_id(id)
                    .ok_or("Не найдено тело с направляющей массива")?;
                let body = Rc::downgrade(&doc.parts[i]);
                if matches!(cached,Some(Input::Body(prev)) if prev.ptr_eq(&body)) {
                    continue;
                }
                Some(Input::Body(body))
            } else if let Some(id) = binding.sketch() {
                let sketch = doc
                    .sketches
                    .iter()
                    .find(|p| p.model_id == id)
                    .ok_or("Не найден эскиз массива")?;
                if matches!(cached,Some(Input::Sketch(prev)) if prev.as_ref()==sketch) {
                    continue;
                }
                Some(Input::Sketch(Rc::new(sketch.clone())))
            } else {
                // Node geometry is reconstructed after the first graph pass.
                if binding
                    .axis_id()
                    .is_some_and(|id| doc.views.pattern_axis(id).is_none())
                {
                    continue;
                }
                None
            };
            let path = self.kind == "pattern.path";
            let current = binding.resolve(doc, path).map_err(|err| {
                if let Some(source)=binding.body() {
                    binding::mark(binding::Slot::Guide(slot,source,binding.face_source()),err)
                }else{err}
            })?;
            if input.is_none() && *guide == current {
                continue;
            }
            let def = updated.get_or_insert_with(|| self.clone());
            if path {
                def.rebuild_route(current)?;
            } else {
                def.guides[slot] = Some(current);
            }
            def.path_cache.inputs[slot] = input;
        }
        Ok(updated)
    }
}
impl Definition {
    pub(super) fn binding(&self) -> Option<&Binding> {
        if self.kind != "pattern.path" {
            return None;
        }
        self.guides[0].as_ref()?.binding.as_ref()
    }
    pub(super) fn pose_at(&self, cell: [i32; 2]) -> Result<Pose> {
        let [x, y] = cell;
        let count = self.count[0] as i32;
        if y != 0 || x == 0 || x >= count || x <= -count || (x < 0 && !self.both[0]) {
            return Err("Недопустимая позиция в массиве вдоль траектории".into());
        }
        let index = x + if self.both[0] { count - 1 } else { 0 } - i32::from(x > 0);
        self.path_cache
            .poses
            .get(index as usize)
            .copied()
            .ok_or_else(|| "Нет положения экземпляра на траектории".into())
    }
    fn rebuild_route(&mut self, current: Guide) -> Result<()> {
        let guide = self.guides[0].as_ref().ok_or("Нет траектории")?;
        if !self.path_cache.poses.is_empty() && *guide == current {
            return Ok(());
        }
        let route = Route::new(&current)?;
        let value = self.values[0];
        let both = self.both[0];
        let fit = match self.fit {
            Some(fit) => fit,
            None => Route::new(guide)?.fit(self.start, value, self.extent, both),
        };
        self.fit = Some(fit);
        if *guide != current {
            self.start = match fit.anchor {
                Anchor::End => route.length,
                Anchor::Middle => route.length * 0.5,
                Anchor::Offset if route.closed => self.start.rem_euclid(route.length),
                Anchor::Offset => self.start,
            };
            if fit.full {
                self.values[0] = value.signum() * route.available(self.start, value < 0., both);
            }
            self.guides[0] = Some(current);
        }
        self.path_cache.poses = route.placements(
            self.count[0],
            self.values[0],
            self.extent,
            both,
            self.start,
            self.follow,
        )?;
        Ok(())
    }
}
impl Op {
    pub(in crate::editor) fn path_binding(&self) -> Option<&Binding> {
        self.array.as_ref()?.definition.as_ref()?.binding()
    }
}
