use solidarcad_firmware::{Pin, Scene, Simulation, compile, distance, inspect};
fn scene() -> Scene {
    Scene::decode(include_str!(
        "../../../examples/LineRover/Arduino/LineRover.sldrcircuit"
    ))
    .unwrap()
}
fn run(s: &Scene) -> Simulation {
    Simulation::new(
        compile(include_str!(
            "../../../examples/LineRover/Arduino/LineRover.ino"
        ))
        .unwrap(),
        s,
    )
    .unwrap()
}

#[test]
fn feedback_on_both_bends() {
    let s = scene();
    let mut sim = run(&s);
    let mut worst = 0f32;
    for _ in 0..600 {
        sim.advance(&s, 100).unwrap();
        let b = &sim.robot;
        let p = b.local(68., 0.);
        let error = s.world.lines[0]
            .windows(2)
            .map(|w| distance(p, w[0], w[1]))
            .fold(f32::INFINITY, f32::min);
        worst = worst.max(error);
        assert!(
            error < 12. && !b.blocked,
            "t={} {:?} {error} {}",
            sim.millis,
            b.pos,
            b.angle
        );
    }
    assert!(sim.robot.angle > 3. * std::f32::consts::TAU);
    assert!(worst < 4., "peak lateral error {worst} mm");
}

#[test]
fn mirrored_course_and_missing_line_change_steering() {
    let mut s = scene();
    s.world.start[1] = 470.;
    let mut sim = run(&s);
    sim.advance(&s, 6000).unwrap();
    assert!(sim.robot.angle < -1.5 && !sim.robot.blocked);
    s.world.lines.clear();
    let mut lost = run(&s);
    lost.advance(&s, 1200).unwrap();
    assert!(lost.robot.angle > 0.6 && (lost.robot.pos[0] - s.world.start[0]).abs() < 2.);
    assert_eq!(lost.signals.at(Pin(0, 14)), Some(0));
    assert_eq!(lost.signals.at(Pin(0, 15)), Some(0));
}

#[test]
fn sensor_outputs_follow_devices_and_power() {
    let mut s = scene();
    s.world.line_sensors.reverse();
    s.world.line_sensors[1].right = 0.;
    let read = |s: &Scene| inspect(s).unwrap().at(Pin(0, 14));
    assert_eq!(read(&s), Some(1023));
    s.world.line_sensors[1].height = 16.;
    assert_eq!(read(&s), Some(0));
    s.world.line_sensors[1].height = 4.;
    s.wires.retain(|w| w.b != Pin(4, 1));
    assert!(inspect(&s).unwrap().unpowered[3]);
    assert_ne!(read(&s), Some(1023));
}
