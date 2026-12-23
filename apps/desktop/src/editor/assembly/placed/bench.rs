//! Exercise every handle on the same pair of sketch-based parts, in memory.
use super::*;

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
