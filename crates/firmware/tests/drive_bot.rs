use solidarcad_firmware::{Scene, Simulation, compile};
fn bot() -> Scene {
    Scene::decode(include_str!(
        "../../../examples/DriveBot/DriveBot.sldrcircuit"
    ))
    .unwrap()
}
fn run(s: &Scene, millis: u32) -> Simulation {
    let code = include_str!("../../../examples/DriveBot/DriveBot.ino");
    let mut sim = Simulation::new(compile(code).unwrap(), s).unwrap();
    sim.advance(s, millis).unwrap();
    sim
}
#[test]
fn powered_bridge_drives_both_sides_and_light_on_the_same_clock() {
    let scene = bot();
    let mut sim = run(&scene, 400);
    assert!(sim.signals.led[4] > 0);
    assert!(sim.motors[1].rpm > 190. && sim.motors[2].rpm > 190.);
    assert!(sim.robot.pos[0] > 460. && sim.robot.angle.abs() < 0.001);
    sim.advance(&scene, 400).unwrap();
    assert_eq!(sim.signals.led[4], 0);
    assert!(sim.robot.angle > 0.9);
    assert_eq!(sim.robot.pos, run(&scene, 800).robot.pos);
    let mut tracks = scene.clone();
    tracks.world.chassis.as_mut().unwrap().tracks = true;
    let tracked = run(&tracks, 800);
    assert!((tracked.robot.angle - sim.robot.angle * 0.78).abs() < 0.001);
    assert_eq!(Scene::decode(&tracks.encode().unwrap()).unwrap(), tracks);
}
#[test]
fn reverse_spin_contact_and_disconnection() {
    let mut scene = bot();
    scene.parts[1].drive = -1;
    let spin = run(&scene, 200);
    assert!(spin.robot.angle < -1.);
    assert_eq!(spin.robot.pos, scene.world.start);
    scene.parts[2].drive = -2;
    assert!(run(&scene, 200).robot.pos[0] < scene.world.start[0]);
    scene.parts[1].drive = 1;
    scene.parts[2].drive = 2;
    scene
        .world
        .chassis
        .as_mut()
        .unwrap()
        .blocks
        .push([430., 160., 20., 50.]);
    let stopped = run(&scene, 400);
    assert!(stopped.robot.blocked && (349.0..=350.).contains(&stopped.robot.pos[0]));
    assert!(stopped.motors[1].rpm > 190.);
    scene.wires.retain(|w| w.b.0 != 2 && w.b.0 != 3);
    assert_eq!(run(&scene, 400).robot.pos, scene.world.start);
    scene.world.chassis.as_mut().unwrap().blocks[0][0] = 275.;
    assert!(scene.check().is_err());
}
