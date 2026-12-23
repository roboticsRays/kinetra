use solidarcad_firmware::{Scene, Simulation, compile};

fn scene() -> Scene {
    Scene::decode(include_str!(
        "../../../examples/TTRover/Arduino/TTRover.sldrcircuit"
    ))
    .unwrap()
}
fn run(s: &Scene, ms: u32) -> Simulation {
    let code = include_str!("../../../examples/TTRover/Arduino/TTRover.ino");
    let mut sim = Simulation::new(compile(code).unwrap(), s).unwrap();
    sim.advance(s, ms).unwrap();
    sim
}
#[test]
fn rover_moves_and_returns() {
    let s = scene();
    let mut sim = run(&s, 0);
    for (ms, x, y, deg) in [
        (2200, 622., 185., 0.),
        (1050, 501., 185., 0.),
        (1005, 501., 185., 90.),
        (1600, 501., 416., 90.),
        (1600, 501., 185., 90.),
        (1005, 501., 185., 0.),
        (2500, 270., 185., 0.),
    ] {
        sim.advance(&s, ms).unwrap();
        let b = &sim.robot;
        assert!(
            !b.blocked && (b.pos[0] - x).hypot(b.pos[1] - y) < 4.,
            "t={} ms, {b:?}",
            sim.millis
        );
        assert!((b.angle.to_degrees() - deg).abs() < 1.);
    }
    for _ in 0..5 {
        sim.advance(&s, 10960).unwrap();
    }
    let [x, y] = sim.robot.pos;
    assert!((x - 270.).hypot(y - 185.) < 6.);
}
#[test]
fn rover_stays_in_bounds_and_uses_the_virtual_clock() {
    let mut s = scene();
    assert_eq!(Scene::decode(&s.encode().unwrap()).unwrap(), s);
    s.world.degrees = 180.;
    let mut sim = run(&s, 1500);
    assert!(sim.robot.blocked && (77.0..77.3).contains(&sim.robot.pos[0]));
    assert_eq!(sim.robot.motion, [0.; 3]);
    for _ in 0..15 {
        sim.advance(&s, 100).unwrap();
    }
    assert!(!sim.robot.blocked && sim.robot.pos[0] > 175.);
    assert_eq!(sim.robot.pos, run(&s, 3000).robot.pos);
    let contact = s.world.chassis.as_mut().unwrap().traction.as_mut().unwrap();
    contact.wheels[0].device = contact.wheels[1].device;
    assert!(s.check().is_err());
}

#[test]
fn slip_clearance_load_and_obstacles() {
    let base = scene();
    let mut s = base.clone();
    s.world
        .chassis
        .as_mut()
        .unwrap()
        .traction
        .as_mut()
        .unwrap()
        .friction = 0.;
    let sim = run(&s, 800);
    assert_eq!(sim.robot.pos, s.world.start);
    assert!(sim.motors[1].rpm > 55.);
    let mut s = base.clone();
    s.world
        .chassis
        .as_mut()
        .unwrap()
        .traction
        .as_mut()
        .unwrap()
        .wheels[1]
        .gap = 4.;
    assert!(run(&s, 300).robot.angle > 0.1);
    let mut s = base.clone();
    s.world
        .chassis
        .as_mut()
        .unwrap()
        .traction
        .as_mut()
        .unwrap()
        .mass_kg = 10.;
    assert!(run(&s, 300).robot.pos[0] < run(&base, 300).robot.pos[0] - 10.);
    let mut s = base.clone();
    s.world
        .chassis
        .as_mut()
        .unwrap()
        .blocks
        .push([500., 185., 10., 140.]);
    let sim = run(&s, 1500);
    assert!(sim.robot.blocked && (417.5..=418.01).contains(&sim.robot.pos[0]));
    assert!(run(&s, 3150).robot.pos[0] < 360.);
}
