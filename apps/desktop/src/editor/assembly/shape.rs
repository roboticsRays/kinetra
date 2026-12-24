//! Facts about the local solid survive a change of placement. In particular
//! drawing tree icons should never construct a world-space copy of the B-rep.
use super::*;
use solidcraft_engine::kernel::api::record::brep::Surface;

#[derive(Default)]
pub(in crate::editor) struct LocalShape {
    faces: usize,
    cylinders: usize,
    frame: [V; 2],
    axis: Option<Ref>,
}

impl Part {
    fn shape_info(&self) -> &LocalShape {
        self.local_shape.get_or_init(|| {
            let Ok((record, _)) = self.local_body.to_record() else {
                return LocalShape::default();
            };
            let mut info = LocalShape {
                faces: record.faces.len(),
                ..Default::default()
            };
            for f in &record.faces {
                if let Surface::Cylinder { frame, .. } = &f.surface {
                    info.cylinders += 1;
                    info.frame = [frame.x_axis, frame.y_axis];
                    info.axis = Some(Ref {
                        p: frame.origin,
                        n: unit(cross(frame.x_axis, frame.y_axis)),
                    });
                }
            }
            // A closed solid bounded solely by coaxial cylinders and normal
            // end planes is invariant under rotation about that axis. A keyway,
            // radial hole, eccentric step or unsupported surface disqualifies it.
            if let Some(a) = info.axis {
                let parallel = |n: V| length(cross(unit(n), a.n)) <= 32. * f64::EPSILON;
                let symmetric = record.faces.iter().all(|f| match &f.surface {
                    Surface::Cylinder { frame, .. } => {
                        parallel(cross(frame.x_axis, frame.y_axis))
                            && cross(sub(frame.origin, a.p), a.n) == [0.; 3]
                    }
                    Surface::Plane { u_axis, v_axis, .. } => parallel(cross(*u_axis, *v_axis)),
                    _ => false,
                });
                if !symmetric {
                    info.axis = None;
                }
            }
            info
        })
    }

    pub(in crate::editor) fn geometry_icon(&self) -> &'static str {
        let shape = self.shape_info();
        match shape.cylinders {
            0 if matches!(shape.faces, 5 | 7) => "rib",
            0 => "box",
            16.. => "Bolt",
            _ => {
                let [x, y] = shape.frame.map(|v| self.spec.component.pose.dir(v)[2]);
                let z = x.hypot(y);
                if z < 0.001 {
                    "cylinder"
                } else if z < 0.999 {
                    "pipe"
                } else {
                    "revolve"
                }
            }
        }
    }

    // Rotating the corners of a box around a disk enlarges it by up to
    // sqrt(2). Bound a proven solid of revolution by its enclosing cylinder
    // instead. Only use an axis aligned to a local basis vector, so the
    // exact local bounds give both the radius and both axial end planes.
    pub(super) fn axial_bounds(&self, (lo, hi): BodyBox) -> Option<BodyBox> {
        let axis = self.shape_info().axis?;
        let k = BASIS
            .iter()
            .position(|&n| axis.n == n || axis.n == mul(n, -1.))?;
        let (a, b) = ((k + 1) % 3, (k + 2) % 3);
        let extent = |i: usize| (hi[i] - axis.p[i]).abs().max((lo[i] - axis.p[i]).abs());
        let radius = extent(a).max(extent(b));
        let pose = self.spec.component.pose;
        let end = |v| {
            let mut p = axis.p;
            p[k] = v;
            pose.point(p)
        };
        let (p, q) = (end(lo[k]), end(hi[k]));
        let width = |j: usize| radius * pose.r[a][j].hypot(pose.r[b][j]);
        Some((
            std::array::from_fn(|j| p[j].min(q[j]) - width(j)),
            std::array::from_fn(|j| p[j].max(q[j]) + width(j)),
        ))
    }

    pub(super) fn same_axial_placement(&self, now: Pose, old: Pose) -> bool {
        self.shape_info().axis.is_some_and(|axis| {
            // Rotating about an offset point can leave an ulp of axial drift
            // in the translation. Keep this well below the contact tolerance.
            length(sub(now.point(axis.p), old.point(axis.p))) <= 1e-12
                && length(sub(now.dir(axis.n), old.dir(axis.n))) <= 32. * f64::EPSILON
        })
    }
}

#[cfg(test)]
#[test]
fn rotational_symmetry_only_skips_concentric_motion() -> Result<()> {
    let mut editor = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    editor.load_placed_sample()?;
    let mut d = editor.doc;
    d.views.mechanism.all = true;
    let (ring, plate) = (&d.parts[0], &d.parts[1]);
    let zero = Pose::default();
    let mut spin = zero;
    spin.rotate(BASIS[2], 0.4, [0., 0., 5.]);
    assert!(ring.same_axial_placement(spin, zero));
    for i in 1..=360 {
        let mut rotated = zero;
        rotated.rotate(BASIS[2], (i as f64).to_radians(), [0., 0., 5.]);
        assert!(ring.same_axial_placement(rotated, zero));
    }
    assert!(!plate.same_axial_placement(spin, zero));
    for axis in 0..3 {
        let mut shifted = spin;
        shifted.t[axis] += 1.;
        assert!(!ring.same_axial_placement(shifted, zero));
    }
    let mut s = plate.spec.clone();
    s.component.pose.t[0] = 9.;
    let mut moved = d.clone();
    moved.parts[1] = Rc::new(plate.with_local_geometry(s)?);
    assert!(moved.check_contacts(&d).is_err());
    let mut s = ring.spec.clone();
    s.component.pose.rotate(BASIS[0], 0.7, [0.; 3]);
    let tilted = ring.with_local_geometry(s)?;
    assert!(Rc::ptr_eq(&ring.local_shape, &tilted.local_shape));
    assert_eq!(ring.geometry_icon(), "cylinder");
    assert_eq!(tilted.geometry_icon(), "pipe");
    for angle in [0.1, 0.7, 1.8, 3.4] {
        let mut s = ring.spec.clone();
        s.component
            .pose
            .rotate(unit([1., 2., 3.]), angle, [4., -7., 3.]);
        let moved = ring.with_local_geometry(s)?;
        let (lo, hi) = moved.axial_bounds(moved.local_box.unwrap()).unwrap();
        let (u, v) = moved.body()?.bounds()?;
        for j in 0..3 {
            assert!(lo[j] <= u[j] + 1e-7 && hi[j] >= v[j] - 1e-7);
        }
    }
    assert!(plate.axial_bounds(plate.local_box.unwrap()).is_none());
    Ok(())
}
