use super::*;

// Two grounded supports. The slider owns both a pin and a guide.
impl Document {
    pub(in crate::editor) fn crank_slider() -> Result<Self> {
        let mut d = Self::crank_parts()?;
        for (body, target, kind, p, n, name) in [
            (1, 0, Revolute, [0., 0., 0.], BASIS[2], "Ось кривошипа"),
            (2, 1, Revolute, [24., 18., 0.], BASIS[2], "Шарнир шатуна"),
            (3, 2, Revolute, [104., 0., 0.], BASIS[2], "Палец ползуна"),
            (3, 4, Prismatic, [104., 0., -6.], BASIS[0], "Ход ползуна"),
        ] {
            let w = Wizard {
                members: vec![body, target],
                kind: Some(kind),
                pivot: Some(Ref { p, n }),
                ..Default::default()
            };
            let (mut joined, i, k) = d.add_placed(&w)?;
            let mut s = joined.parts[i].spec.clone();
            s.component.mates[k].info.name = name.into();
            joined.parts[i] = Rc::new(joined.parts[i].with_joint_spec(s)?);
            joined.sync_build(&d);
            joined.check_build()?;
            d = joined;
        }
        Ok(d)
    }
}

impl Editor {
    pub(in crate::editor) fn linkage_handle(&self, slider: bool) -> (Pos2, Pos2) {
        let r = self.nav.scene_frame.unwrap().0;
        let proj = self.scene_projection(r).unwrap();
        let (i, k, _) = if slider { SLIDE } else { CRANK };
        let g = self
            .markers(r, &proj)
            .into_iter()
            .find(|&(body, slot, _)| (body, slot) == (i, k))
            .unwrap()
            .2;
        (
            g.tip,
            if slider {
                g.tip - g.line.normalized() * 40.
            } else {
                g.center + g.v * 64.
            },
        )
    }
}

const CRANK: (usize, usize, usize) = (1, 0, 0);
const SLIDE: (usize, usize, usize) = (3, 1, 0);

fn check(d: &Document) {
    let pose = |i: usize| d.parts[i].spec.component.pose;
    for i in [0, 4] {
        assert!(pose(i) == Pose::default());
    }
    let pin = pose(1).point([24., 18., 0.]);
    let end = pose(3).point([104., 0., 0.]);
    assert!(length(sub(pin, pose(2).point([0.; 3]))) < 1e-6);
    assert!(length(sub(end, pose(2).point([82., 0., 0.]))) < 1e-6);
    assert!((length(sub(end, pin)) - 82.).abs() < 1e-6);
    assert!(end[1].abs() < 1e-6 && pose(3).r == BASIS);
    assert!((end[0] - 104. - d.coordinate(SLIDE)).abs() < 1e-6);
}

#[test]
fn linkage_crank_drives_slider_and_slider_drives_crank() -> Result<()> {
    let d = Document::crank_slider()?;
    assert_eq!(d.parts[3].spec.component.mates.len(), 2);
    if let Some(dir) = std::env::var_os("KINETRA_LINKAGE_SAMPLE") {
        std::fs::write(
            std::path::Path::new(&dir).join("crank-slider.sldrcad"),
            d.bytes()?,
        )?;
    }
    let mut prev = d.clone();
    for angle in (0..=360).step_by(5) {
        let moved = d.sample_segment(&prev, &[(CRANK, angle as f64)])?;
        check(&moved);
        let a = (angle as f64).to_radians() + 18_f64.atan2(24.);
        let stroke = 30. * a.cos() + (82_f64.powi(2) - (30. * a.sin()).powi(2)).sqrt() - 104.;
        assert!((moved.coordinate(SLIDE) - stroke).abs() < 1e-6);
        prev = moved;
    }
    assert!((prev.coordinate((2, 0, 0)) + 360.).abs() < 1e-5);
    let dead = d.sample_axes(&[(CRANK, -18_f64.atan2(24.).to_degrees())])?;
    check(&dead.sample_axes(&[(SLIDE, 4.)])?);
    let moved = d.sample_axes(&[(SLIDE, -22.)])?;
    assert!(moved.coordinate(CRANK) > 30.);
    check(&moved);
    let moved = moved.sample_axes(&[(SLIDE, 0.)])?;
    assert!(moved.coordinate(CRANK).abs() < 1e-6);
    check(&moved);
    assert!(d.sample_axes(&[(SLIDE, 12.)]).is_err());
    let stop = d.drag_axis(&d, SLIDE, 12.)?;
    assert!((7.94..=8.000001).contains(&stop.coordinate(SLIDE)));
    check(&stop);
    check(&d.drag_axis(&stop, SLIDE, 6.)?);
    check(&d);
    Ok(())
}

#[test]
fn linkage_position_limits_contacts_and_reopen() -> Result<()> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.draft = None;
    e.doc = Document::crank_slider()?;
    let moved = e.doc.with_joint_angle(CRANK, 45.)?;
    e.change(moved);
    check(&e.doc);
    e.doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
    check(&e.doc);
    e.solid_action("revert_position");
    assert!(e.doc.coordinate(CRANK).abs() < 1e-6, "{}", e.message);
    check(&e.doc);
    e.travel(false);
    assert!((e.doc.coordinate(CRANK) - 45.).abs() < 1e-6);
    e.travel(true);
    e.doc.views.mechanism.all = true;
    e.change(e.doc.with_joint_angle(CRANK, 25.)?);
    e.solid_action("revert_position");
    assert!(e.doc.coordinate(CRANK).abs() < 1e-6, "{}", e.message);
    let mut d = e.doc;
    d.views.mechanism.all = true;
    check(&d.with_joint_value(1, 0, 25.)?);
    let mut s = d.parts[3].spec.clone();
    s.component.mates[1].info.limits.min = Some(-5.);
    d.parts[3] = Rc::new(d.parts[3].with_joint_spec(s)?);
    assert!(d.sample_axes(&[(CRANK, 45.)]).is_err());
    check(&d.sample_axes(&[(CRANK, 3.)])?);
    Ok(())
}

#[test]
fn linkage_follows_inverse_edges() -> Result<()> {
    let d = Document::crank_slider()?;
    let mut reversed = d.clone();
    // Reverse the slider pin, retaining its world pivot.
    let mut slider = d.parts[3].spec.clone();
    let mut pin = slider.component.mates.remove(0);
    pin.target = 3;
    pin.relative = Pose::default().relative(pin.relative);
    pin.info.mount.as_mut().unwrap().point = [104., 0., 0.];
    reversed.parts[3] = Rc::new(d.parts[3].with_joint_spec(slider)?);
    let mut rod = d.parts[2].spec.clone();
    rod.component.mates.push(pin);
    reversed.parts[2] = Rc::new(d.parts[2].with_joint_spec(rod)?);
    let q = reversed.sample_axes(&[(CRANK, 60.)])?;
    assert!(
        (q.coordinate((3, 0, 0)) - d.sample_axes(&[(CRANK, 60.)])?.coordinate(SLIDE)).abs() < 1e-6
    );
    Ok(())
}

#[test]
fn linkage_directed_cycle_and_fixed_guide() -> Result<()> {
    let d = Document::crank_slider()?;
    // Keep only one ground. Reverse the guide and close the fixed frame
    // back to the main shaft, so no topological ordering of the mates exists.
    let mut chain = d.clone();
    let mut slider = d.parts[3].spec.clone();
    let mut guide = slider.component.mates.remove(1);
    guide.target = 3;
    let mut base = d.parts[4].spec.clone();
    base.component.fixed = false;
    base.component.mates.push(guide);
    let mut fixed = d.parts[0].spec.clone();
    let mut link = base.component.mates[0].clone();
    link.kind = Rigid;
    link.target = 4;
    link.info = Default::default();
    fixed.component.mates.push(link);
    for (i, s) in [(0, fixed), (3, slider), (4, base)] {
        chain.parts[i] = Rc::new(d.parts[i].with_joint_spec(s)?);
    }
    chain.solve()?;
    let moved = chain.sample_axes(&[(CRANK, 25.)])?;
    let expected = d.sample_axes(&[(CRANK, 25.)])?;
    assert!((moved.coordinate((4, 0, 0)) + expected.coordinate(SLIDE)).abs() < 1e-6);
    assert!(moved.parts[4].spec.component.pose == Pose::default());
    Ok(())
}
