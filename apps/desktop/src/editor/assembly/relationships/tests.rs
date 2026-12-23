use super::*;

// Use the same face selection and trial solver as the joint creation dialog.
impl Document {
    pub(in crate::editor::assembly) fn bench_face_trial(
        &self,
        kind: Joint,
        slot: bool,
        plan: Plan,
    ) -> Result<Document> {
        let mut r = Relationship::new();
        for (index, i) in [1, 0].into_iter().enumerate() {
            let part = &self.parts[i];
            let id = part
                .local()
                .tri_face
                .iter()
                .copied()
                .find(|&id| part.reference(id, false).is_ok())
                .ok_or("Для теста нужна плоская грань")?;
            r.pick(index, (i, id));
        }
        r.kind = kind;
        r.slot = slot;
        r.trial(self, plan)
    }
}

fn setup() -> Result<(Document, u32, u32, Plan)> {
    let mut d = Document::default();
    for i in 0..2 {
        let x = i as f64 * 20.;
        let spec = Profile {
            model_id: i + 1,
            tool: Tool::Rect,
            points: vec![[x, 0.], [x + 10., 10.]],
            depth: 10.,
            ..Default::default()
        };
        d.parts.push(Rc::new(spec.make()?));
    }
    let face = |n: f64| {
        *d.parts[0]
            .local()
            .tri_face
            .iter()
            .find(|&&id| {
                d.parts[0]
                    .reference(id, false)
                    .is_ok_and(|r| r.n[0] * n > 0.99)
            })
            .unwrap()
    };
    let (a, b) = (face(-1.), face(1.));
    Ok((
        d,
        a,
        b,
        Plan {
            values: [0.; 3],
            limits: [Limits::default(); 3],
            screw: None,
        },
    ))
}
#[test]
fn assembly_position_angle_across_joint_types() -> Result<()> {
    let (d, a, b, p) = setup()?;
    let mut r = Relationship::new();
    r.pick(0, (1, a));
    r.pick(1, (0, b));
    r.spin = 15.;
    for (kind, slot, j) in [
        (Rigid,false,0), (Prismatic,false,0), (Revolute,false,0),
        (Cylindrical,false,1), (Cylindrical,true,1), (Screw,false,1),
        (Planar,false,2), (Spherical,false,0), (Spherical,false,1), (Spherical,false,2)
    ] {
        r.kind = kind;
        r.slot = slot;
        let mut plan = p;
        if kind == Screw {
            plan.screw = Some(Lead { pitch: 4., left: true });
        } else if matches!(kind, Cylindrical | Planar | Prismatic) {
            plan.values[0] = 2.5;
        }
        let start = r.trial(&d, plan)?;
        let axis = (1,0,j);
        let moved = start.with_joint_angle(axis, -45.)?.with_joint_angle(axis, 90.)?;
        let m = &moved.parts[1].spec.component.mates[0];
        assert!(moved.parts[1].spec.component.pose != start.parts[1].spec.component.pose);
        if matches!(kind, Rigid | Prismatic) {
            assert_eq!(m.info.spin, Some(90.));
            r.spin = 90.;
            let expected = r.trial(&d, plan)?.parts[1].spec.component.pose;
            r.spin = 15.;
            let actual = moved.parts[1].spec.component.pose;
            assert!(length(sub(actual.t, expected.t)) < 1e-7);
            assert!(length(sub(actual.r[1], expected.r[1])) < 1e-7);
            let mut reference = moved;
            reference.remember_position(&start);
            assert_eq!(reference.views.mechanism.position.len(), 1);
            continue;
        }
        assert!((m.coordinates()[j] - 90.).abs() < 1e-7);
        if kind == Screw {
            assert_eq!(m.value, -1.);
        } else if j != 0 {
            assert_eq!(m.value, plan.values[0]);
        }
    }
    let mut p = p;
    r.kind = Revolute;
    p.limits[0].max = Some(30.);
    let limited = r.trial(&d, p)?;
    assert!(limited.with_joint_angle((1,0,0), 30.1).is_err());
    assert!(limited.with_joint_angle((1,0,0), f64::NAN).is_err());
    Ok(())
}

#[test]
fn assembly_flow_coplanar_offset_and_true_midplanes() -> Result<()> {
    // Previously saved constraints still solve after their tools leave the ribbon.
    let (d, a, b, _) = setup()?;
    let trial = |kind, fixed| -> Result<Document> {
        let mut out = d.clone();
        let mut spec = d.parts[1].spec.clone();
        let mut m = Mate {
            kind,
            a,
            b,
            target: 0,
            disabled: false,
            value: 2.,
            flip: false,
            relative: Pose::default(),
            before: Some(spec.component.pose),
            supports: None,
            info: Default::default(),
        };
        if kind == Center {
            m.value = 0.;
            m.info.midplanes = Some(Box::new(Midplanes {
                fixed: SupportKey::capture(&d.parts[0], fixed, false)?,
                moving: Some(SupportKey::capture(&d.parts[1], b, false)?),
            }));
        }
        spec.component
            .mates
            .push(m.anchored(&d.parts[1], &d.parts[0])?);
        out.parts[1] = Rc::new(d.parts[1].with_joint_spec(spec)?);
        out.solve()?;
        Ok(out)
    };
    let placed = trial(Offset, a)?;
    assert!((placed.parts[1].bounds(0)[0] - 12.).abs() < 1e-6);
    assert_eq!(d.parts[1].bounds(0)[0], 20.);
    let centered = trial(Center, a)?;
    assert!(centered.parts[1].bounds(0)[0].abs() < 1e-6);
    let restored = File::restore(serde_json::from_slice(&centered.bytes()?)?)?;
    assert!(restored.parts[1].bounds(0)[0].abs() < 1e-6);
    assert!(trial(Center, b).is_err());
    Ok(())
}
#[test]
fn assembly_flow_geometric_joint_and_pin_slot_move_on_distinct_axes() -> Result<()> {
    let (d, a, b, p) = setup()?;
    let mut r = Relationship::new();
    r.pick(0, (1, a));
    r.pick(1, (0, b));
    for kind in [Rigid, Revolute, Prismatic, Cylindrical, Planar, Spherical] {
        r.kind = kind;
        let placed = r.trial(&d, p)?;
        assert!((placed.parts[1].bounds(0)[0] - 10.).abs() < 1e-6);
    }
    r.kind = Cylindrical;
    r.slot = true;
    let placed = r.trial(&d, p)?;
    let moved = placed.sample_axes(&[((1, 0, 0), 3.)])?;
    let t = sub(
        moved.parts[1].spec.component.pose.t,
        placed.parts[1].spec.component.pose.t,
    );
    assert!(t[0].abs() < 1e-6 && (length(t) - 3.).abs() < 1e-6);
    Ok(())
}
