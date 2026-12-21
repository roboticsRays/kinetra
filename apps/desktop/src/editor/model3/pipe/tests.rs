use super::*;
use std::f64::consts::PI;

fn sample() -> Result<(Document, Op)> {
    let d = File::load(&home::sample_path("pipe-path.sldrcad"))?;
    let mut op = Op::new("pipe", None);
    op.args = json!({"section":"circle","diameter":30,"wall":7.5});
    op.set_section(&d.sketches[0], Pose::default(), 0)?;
    Ok((d, op))
}

#[test]
fn pipe_hollow_chain_reopens_and_follows_the_sketch() -> Result<()> {
    let (d, op) = sample()?;
    let d = Panel::new(op, Target::New, None).compute(d)?;
    let length = 380. + 100. * 2_f64.sqrt();
    let area = PI * (15_f64.powi(2) - 7.5_f64.powi(2));
    assert!((d.parts[0].volume - area * length).abs() < 0.01);
    let mut doc = File::restore(serde_json::from_slice(&d.bytes()?)?)?;
    assert!((doc.parts[0].volume - area * length).abs() < 0.01);
    let mut book = serde_json::to_value(&doc.sketches[0].book)?;
    book["ops"][0][1]["points"][6][0] = json!(-20);
    doc.sketches[0].book = Some(serde_json::from_value(book)?);
    doc.solve()?;
    assert!((doc.parts[0].volume - area * (length + 10.)).abs() < 0.01);
    Ok(())
}

#[test]
fn pipe_sections_wall_and_partial_distance() -> Result<()> {
    let (d, mut op) = sample()?;
    op.args["curves"] = json!(["l3"]);
    op.args["diameter"] = json!(12);
    op.args["wall"] = json!(2);
    op.args["fraction"] = json!(0.4);
    for (name, area) in [
        ("circle", 20. * PI),
        ("square", 80.),
        ("hexagon", 40. * 3_f64.sqrt()),
        (
            "triangle",
            3_f64.sqrt() / 4. * (144. - (12. - 4. * 3_f64.sqrt()).powi(2)),
        ),
    ] {
        op.args["section"] = json!(name);
        let built = Panel::new(op.clone(), Target::New, None).compute(d.clone())?;
        assert!((built.parts[0].volume - area * 40.).abs() < 1e-4, "{name}");
    }
    op.args["reverse"] = json!(true);
    let path = op.pipe_path()?;
    assert!((path[0].start().x - 50.).abs() < 1e-6 && (path[0].end().x - 10.).abs() < 1e-6);
    for key in ["fraction", "wall", "diameter"] {
        let mut bad = op.clone();
        bad.args[key] = json!(0);
        assert!(
            Panel::new(bad, Target::New, None)
                .compute(d.clone())
                .is_err()
        );
    }
    op.args["curves"] = json!(["l1", "l4"]);
    assert!(op.pipe_path().is_err());
    Ok(())
}

#[test]
fn pipe_round_path_trims_exact_arc_and_resolves_named_size() -> Result<()> {
    let mut d = File::load(&home::sample_path("view3d-sections.sldrcad"))?;
    d.sketches[0].book = Some(serde_json::from_value(json!({
        "ops":[["circle.center",{"center":[0,0],"radius":40,"connect":false}]]
    }))?);
    let mut op = Op::new("pipe", None);
    op.args = json!({"section":"circle","diameter":"Height3","wall":2,"fraction":0.25});
    op.set_section(&d.sketches[0], Pose::default(), 0)?;
    let path = op.pipe_path()?;
    assert!(matches!(path[0], PathSeg::Arc { .. }));
    let built = Panel::new(op, Target::New, None).compute(d)?;
    assert!((built.parts[0].volume - 20. * PI * 16. * PI).abs() < 0.01);
    Ok(())
}

#[test]
fn pipe_cut_uses_only_the_chosen_body() -> Result<()> {
    let (mut d, mut op) = sample()?;
    let mut block = Op::new("box", None);
    block.args["corner"] = json!([-20, 65, -5]);
    d = Panel::new(block, Target::New, None).compute(d)?;
    op.args = json!({"curves":["l3"],"section":"square","diameter":6,"operation":"cut"});
    let cut = Panel::new(op, Target::Append(0), Some(0)).compute(d)?;
    assert_eq!(cut.parts.len(), 1);
    assert!((cut.parts[0].volume - (8000. - 40. * 36.)).abs() < 0.01);
    Ok(())
}

#[test]
fn pipe_chain_stops_at_fork_and_handles_reversed_segments() -> Result<()> {
    let line = |id: &str, a: Vec3, b: Vec3| Curve {
        id: id.into(),
        spans: vec![PathSeg::Line { a, b }],
    };
    let mut list = vec![
        line("b", Vec3::X * 2., Vec3::X),
        line("a", Vec3::ZERO, Vec3::X),
        line("c", Vec3::X * 2., Vec3::X * 3.),
    ];
    let ids = vec!["a".into(), "b".into(), "c".into()];
    let path = ordered(&list, &ids, false)?;
    assert_eq!(path[0].start(), Vec3::ZERO);
    assert_eq!(path[2].end(), Vec3::X * 3.);
    list.push(line("d", Vec3::X, Vec3::Y));
    assert_eq!(chain(&list, 1).len(), 1);
    assert_eq!(chain(&list, 0).len(), 2);
    Ok(())
}
