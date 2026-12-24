//! Exercise every handle on the same pair of sketch-based parts, in memory.
use super::*;

// Each station is a closed slider-crank, with two rigid pin caps. The
// crank angles are linked to one handle. Only station zero has a hard stop.
const BANK: usize = 11;
const WIDTH: usize = 9;
fn ratio(i: usize) -> f64 {
    [1., -0.8, 1.15, -1.][i % 4]
}

impl Document {
    pub(in crate::editor) fn mechanism_bank() -> Result<Self> {
        Self::stations(BANK)
    }

    fn stations(count: usize) -> Result<Self> {
        let seed = Self::crank_slider()?;
        let extra = Self::bank_parts()?;
        let mut d = Self::default();
        for i in 0..count {
            let place = (i + 5) % BANK;
            let offset = [
                (place % 4) as f64 * 194. - 338.,
                (place / 4) as f64 * 98. - 98.,
                0.,
            ];
            for (j, p) in seed.parts.iter().chain(&extra[..4]).enumerate() {
                let mut s = p.spec.clone();
                let id = (i * WIDTH + j + 1) as u64;
                s.model_id = id;
                let c = &mut s.component;
                c.name = format!("{} {}", c.name, i + 1);
                c.pose.t = add(c.pose.t, offset);
                for m in &mut c.mates {
                    m.target += i * WIDTH;
                    if let Some(b) = &mut m.before {
                        b.t = add(b.t, offset);
                    }
                    m.info.hidden = i != 0 || j != 1;
                }
                if matches!(j, 5 | 6) {
                    let mut m = seed.parts[1].spec.component.mates[0].clone();
                    m.kind = Rigid;
                    m.target = i * WIDTH + if j == 5 { 1 } else { 3 };
                    m.relative = c.pose.relative(d.parts[m.target].spec.component.pose);
                    m.info = Default::default();
                    m.info.hidden = true;
                    m.before = Some(c.pose);
                    c.mates.push(m);
                }
                if j >= 7 {
                    c.fixed = true;
                }
                d.parts.push(Rc::new(p.with_local_geometry(s)?));
                d.views.tree.instances.insert(id);
                if let Some(finish) = seed.views.finishes.get(&p.spec.model_id) {
                    d.views.finishes.insert(id, finish.clone());
                } else {
                    d.solid_finish(
                        id,
                        if j < 7 {
                            [80, 105, 143]
                        } else {
                            [123, 140, 165]
                        },
                    );
                }
            }
            if i > 0 {
                d.add_motion_link((1, 0, 0), (i * WIDTH + 1, 0, 0), ratio(i))?;
            }
        }
        let stop = &extra[4];
        let mut s = stop.spec.clone();
        let id = d.parts.len() as u64 + 1;
        s.model_id = id;
        s.component.fixed = true;
        s.component.pose = d.parts[0].spec.component.pose;
        d.parts.push(Rc::new(stop.with_local_geometry(s)?));
        d.views.tree.instances.insert(id);
        d.solid_finish(id, [215, 64, 35]);
        d.selected = Some(1);
        d.sync_sequence(&Self::default());
        d.sync_build(&Self::default());
        d.sync_items();
        d.solve()?;
        d.check_build()?;
        d.views.mechanism.all = true;
        Ok(d)
    }

    pub(in crate::editor) fn verify_bank(&self, angle: f64) {
        for i in 0..BANK {
            let base = i * WIDTH;
            let q = |j: usize| self.parts[base + j].spec.component.pose;
            let theta = (angle * ratio(i)).to_radians() + 18_f64.atan2(24.);
            let (s, c) = theta.sin_cos();
            let x = 30. * c + (82_f64.powi(2) - (30. * s).powi(2)).sqrt();
            let left = q(0).point([30. * c, 30. * s, 0.]);
            let right = q(0).point([x, 0., 0.]);
            for (j, p, want) in [
                (1, [24., 18., 0.], left),
                (2, [0.; 3], left),
                (2, [82., 0., 0.], right),
                (3, [104., 0., 0.], right),
                (5, [24., 18., 0.], left),
                (6, [104., 0., 0.], right),
            ] {
                assert!(
                    length(sub(q(j).point(p), want)) < 1e-6,
                    "station {i} part {j} at {angle}"
                );
            }
        }
    }
}

#[test]
fn bank_commit_keeps_exact_geometry_lazy_and_exportable() -> Result<()> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.draft = None;
    e.doc = Document::crank_slider()?;
    let moved = e.doc.sample_axes(&[((1, 0, 0), 30.)])?;
    let spec = moved.parts[2].spec.clone();
    e.change(moved);
    let rod = &e.doc.parts[2];
    assert!(rod.spec == spec);
    assert!(rod.world_body.get().is_none());
    let (lo, hi) = rod.body()?.bounds()?;
    let (u, v) = spec.make()?.body()?.bounds()?;
    assert!(length(sub(lo, u)) < 1e-6 && length(sub(hi, v)) < 1e-6);
    assert!(!rod.step()?.is_empty());
    let mut invalid = Pose::default();
    invalid.r[0][0] = f64::NAN;
    assert!(invalid.validate().is_err());
    Ok(())
}

#[test]
fn bank_passive_links_and_prescribed_inputs() -> Result<()> {
    let mut d = Document::stations(2)?;
    d.views.mechanism.all = false;
    let a = (1, 0, 0);
    let b = (WIDTH + 1, 0, 0);
    let moved = d.sample_axes(&[(a, 30.)])?;
    assert!((moved.coordinate(b) + 24.).abs() < 1e-7);
    let back = d.sample_segment(&moved, &[(a, 0.)])?;
    assert!(back.coordinate(b).abs() < 1e-7);
    // Neither linked coordinate is prescribed this time. The two loops
    // must close together so that the second crank follows the first.
    d.views.mechanism.links.clear();
    d.add_motion_link((3, 1, 0), (WIDTH + 3, 1, 0), 1.)?;
    let moved = d.sample_axes(&[(a, 30.)])?;
    assert!((moved.coordinate(b) - 30.).abs() < 1e-6);
    assert!((moved.coordinate((3, 1, 0)) - moved.coordinate((WIDTH + 3, 1, 0))).abs() < 1e-7);
    Ok(())
}

impl Document {
    // Two opposed carriages with five rigid followers apiece. The central
    // plate drives both slides. The right carriage's spacer hits a fixed stop
    // after 75 mm, beyond the timed sweep but inside the collision probe.
    pub(in crate::editor) fn bench_linked_motion(mut self) -> Result<Self> {
        assert_eq!(self.parts.len(), 87);
        let block = |x, z, width, depth, fixed, name: &str, doc: &mut Document| -> Result<()> {
            let id = doc.parts.len() as u64 + 1;
            let mut s = Profile {
                model_id: id,
                tool: Tool::Rect,
                points: vec![[-0.5 * width, -160.], [0.5 * width, 160.]],
                depth,
                ..Default::default()
            };
            s.component.name = name.into();
            s.component.fixed = fixed;
            s.component.pose.t = [x, 0., z];
            doc.parts.push(Rc::new(s.make()?));
            doc.views.tree.instances.insert(id);
            Ok(())
        };
        let mut slides = vec![];
        for x in [-455., 455.] {
            slides.push((self.parts.len(), x));
            block(x, 0., 350., 24., false, "Каретка", &mut self)?;
            block(x, 24., 350., 10., false, "Проставка", &mut self)?;
            for i in 2..6 {
                let id = self.parts.len() as u64 + 1;
                let mut s = self.parts[i].spec.clone();
                s.model_id = id;
                s.component.pose.t = [x, 0., 34.];
                self.parts
                    .push(Rc::new(self.parts[i].with_local_geometry(s)?));
                self.views.tree.instances.insert(id);
            }
        }
        block(195., 26., 20., 6., true, "Упор", &mut self)?;
        self.sync_sequence(&Document::default());
        self.sync_build(&Document::default());
        let join = |d: &Self, a, b, kind, p, n| -> Result<Self> {
            let w = Wizard {
                members: vec![a, b],
                kind: Some(kind),
                pivot: Some(Ref { p, n }),
                ..Default::default()
            };
            Ok(d.add_placed(&w)?.0)
        };
        self = join(&self, 1, 0, Revolute, [0., 0., 5.], BASIS[2])?;
        for (i, x) in slides {
            let pivot = [x, 0., 24.];
            self = join(&self, i, 0, Prismatic, pivot, BASIS[0])?;
            for j in i + 1..i + 6 {
                self = join(&self, j, i, Rigid, pivot, BASIS[2])?;
                let mut s = self.parts[j].spec.clone();
                s.component.mates[0].info.hidden = true;
                self.parts[j] = Rc::new(self.parts[j].with_joint_spec(s)?);
            }
            self.add_motion_link((1, 0, 0), (i, 0, 0), if x < 0. { 0.6 } else { -0.6 })?;
        }
        self.selected = Some(1);
        self.sync_items();
        self.solve()?;
        self.check_build()?;
        Ok(self)
    }

    pub(in crate::editor) fn bench_contacts(&mut self, mode: &str) {
        let cfg = &mut self.views.mechanism;
        cfg.all = mode == "all";
        cfg.enabled = mode == "group";
        cfg.sets = vec![(88..=100).collect()];
    }

    fn bench_base(&self) -> Result<(Self, Ref)> {
        let mut base = self.clone();
        let mut s = base.parts[1].spec.clone();
        let m = s.component.mates.remove(0);
        assert!(m.target == 0 && m.kind == Revolute && s.component.mates.is_empty());
        let pivot = m.world_axis(self, 1).unwrap();
        base.parts[1] = Rc::new(self.parts[1].with_joint_spec(s)?);
        base.solve()?;
        Ok((base, pivot))
    }

    pub(in crate::editor) fn bench_pairs(&self) -> Result<Vec<(&'static str, Document, usize)>> {
        let (base, pivot) = self.bench_base()?;
        let mut cases = vec![];
        for (name, kind) in [
            ("revolute", Revolute),
            ("slider", Prismatic),
            ("cylinder", Cylindrical),
            ("screw", Screw),
            ("ball", Spherical),
            ("plane", Planar),
            ("slot", Cylindrical),
        ] {
            let w = Wizard {
                members: vec![1, 0],
                kind: Some(kind),
                pivot: Some(pivot),
                ..Default::default()
            };
            let (mut joined, i, k) = base.add_placed(&w)?;
            assert_eq!((i, k), (1, 0));
            if name == "slot" {
                let mut spec = joined.parts[1].spec.clone();
                let m = &mut spec.component.mates[0];
                m.info.slot = Some(tangent(m.info.mount.as_ref().unwrap().normal));
                joined.parts[1] = Rc::new(joined.parts[1].with_joint_spec(spec)?);
                joined.solve()?;
            }
            for j in 0..kind.coordinate_count() {
                cases.push((name, joined.clone(), j));
            }
        }
        Ok(cases)
    }
    pub(in crate::editor) fn bench_coordinates(&self) -> [f64; 3] {
        self.parts[1].spec.component.mates[0].coordinates()
    }

    pub(in crate::editor) fn bench_previews(&self) -> Result<()> {
        let (base, pivot) = self.bench_base()?;
        for kind in PLACED_KINDS {
            let w = Wizard {
                members: vec![1, 0],
                kind: Some(kind),
                pivot: Some(pivot),
                ..Default::default()
            };
            for mode in ["placed", "faces", "slot"] {
                if mode == "slot" && kind != Cylindrical {
                    continue;
                }
                let mut times = Vec::new();
                for step in 0..6 {
                    let mut p = w.motion.plan(kind, None)?;
                    if kind.is_pair() {
                        p.values[0] = step as f64 * 0.25;
                        if let Some(lead) = p.screw {
                            p.values[1] = lead.angle(p.values[0]);
                        }
                    }
                    let start = std::time::Instant::now();
                    let doc = if mode == "placed" {
                        base.placed_plan(&w, p)?.0
                    } else {
                        base.bench_face_trial(kind, mode == "slot", p)?
                    };
                    if step > 0 {
                        times.push(start.elapsed().as_secs_f64() * 1000.);
                    }
                    assert!(Rc::ptr_eq(&doc.parts[0], &base.parts[0]));
                    assert_eq!(doc.bench_coordinates()[0], p.values[0]);
                    if step == 5 {
                        // Outside the timed interval: a full solve must not
                        // correct a stale reference, pose or joint coordinate.
                        let mut checked = doc.clone();
                        checked.solve()?;
                        assert!(checked.sketches == doc.sketches);
                        assert!(
                            checked
                                .parts
                                .iter()
                                .zip(&doc.parts)
                                .all(|(a, b)| a.spec == b.spec)
                        );
                    }
                }
                times.sort_by(f64::total_cmp);
                println!("PREVIEW {mode} {} ms={:.3}", kind.label(), times[2]);
            }
        }
        Ok(())
    }
}

impl Editor {
    pub(in crate::editor) fn bench_path(&self, r: Rect, j: usize) -> Vec<Pos2> {
        self.bench_steps(r, j, 35)
    }

    pub(in crate::editor) fn bench_steps(&self, r: Rect, j: usize, steps: usize) -> Vec<Pos2> {
        let proj = self.scene_projection(r).unwrap();
        let g = self.joint_grips(r, &proj, Some((1, 0)))[j].2;
        (0..=steps)
            .map(|i| {
                if g.slide.is_some() {
                    g.tip + g.line.normalized() * (i as f32 * 2.)
                } else {
                    let angle = g.angle_at(g.tip) + i as f32 * 0.055;
                    let point = g.on_ring(angle);
                    if g.channel.is_some() {
                        point
                    } else {
                        g.center + (point - g.center).normalized() * g.tip.distance(g.center)
                    }
                }
            })
            .collect()
    }
}

#[test]
fn joint_previews_match_full_solve() -> Result<()> {
    let mut d = Document::default();
    for model_id in 1..=3 {
        let x = model_id as f64 * 12.;
        let s = Profile {
            model_id,
            tool: Tool::Rect,
            points: vec![[x, 0.], [x + 10., 10.]],
            depth: 10.,
            ..Default::default()
        };
        if model_id == 3 {
            d.sketches.push(s);
        } else {
            d.parts.push(Rc::new(s.make()?));
        }
    }
    d.sync_build(&Document::default());
    d.solve()?;
    let w = Wizard {
        members: vec![1, 0],
        kind: Some(Revolute),
        pivot: Some(Ref {
            p: [22., 5., 0.],
            n: BASIS[2],
        }),
        ..Default::default()
    };
    d.add_placed(&w)?.0.bench_previews()
}
