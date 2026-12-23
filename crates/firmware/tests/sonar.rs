use solidarcad_firmware::{Pin, Robot, Scene, Simulation, compile};
fn scene() -> Scene {
    Scene::decode(include_str!(
        "../../../examples/SonarRover/Arduino/SonarRover.sldrcircuit"
    ))
    .unwrap()
}
fn run(s: &Scene) -> Simulation {
    Simulation::new(
        compile(include_str!(
            "../../../examples/SonarRover/Arduino/SonarRover.ino"
        ))
        .unwrap(),
        s,
    )
    .unwrap()
}
#[test]
fn sonar_rover() {
    let s = scene();
    let mut sim = run(&s);
    for i in 1..=600 {
        sim.advance(&s, 100).unwrap();
        let b = &sim.robot;
        assert!(!b.blocked, "at {} ms: {:?}", sim.millis, b.pos);
        match i {
            20 => assert!(b.pos[0] < 350. && b.angle > 1.5),
            70 => assert!(b.pos[0] > 760. && b.pos[1] > 360.),
            150 => assert!(b.pos[0] < 340. && b.pos[1] < 210.),
            _ => {}
        }
    }
    assert!(sim.robot.travel > 5000.);
    let mut free = s.clone();
    free.world.chassis.as_mut().unwrap().blocks.clear();
    let mut sim = run(&free);
    sim.advance(&free, 2000).unwrap();
    assert!(sim.robot.pos[0] > 500. && sim.robot.angle.abs() < 0.01);
}
#[test]
fn pose() {
    let s = scene();
    let w = &s.world;
    let b = Robot::at_start(w);
    let mut p = w.sonars[0].clone();
    assert_eq!(p.scan(w, &b).mm, Some(270.5));
    p.ray = [0., -1., 0.];
    assert_eq!(p.scan(w, &b).mm, Some(170.));
    p.ray = [0., 0., -1.];
    assert_eq!(p.scan(w, &b).mm, Some(31.));
    p.ray = [0., 0., 1.];
    assert_eq!(p.scan(w, &b).mm, None);
}

#[test]
fn echo_timing_and_wiring() {
    let mut s = scene();
    let measure = |s: &Scene, trigger: i32, call: &str| {
        let code = format!(
            "void setup(){{Serial.begin(9600);pinMode(11,OUTPUT);digitalWrite(11,HIGH);delayMicroseconds({trigger});digitalWrite(11,LOW);Serial.println({call});}}void loop(){{delay(100);}}"
        );
        let mut sim = Simulation::new(compile(&code).unwrap(), s).unwrap();
        sim.advance(s, 40).unwrap();
        sim.serial.trim().to_owned()
    };
    let call = "pulseIn(12,HIGH,25000)";
    assert_eq!(measure(&s, 10, call), "1569");
    assert_eq!(measure(&s, 12, "pulseIn(12,HIGH)"), "1569");
    assert_eq!(measure(&s, 9, call), "0");
    assert_eq!(measure(&s, 10, "pulseIn(12,HIGH,1500)"), "0");
    assert_eq!(measure(&s, 10, "pulseIn(9,HIGH,2500)"), "0");
    let mut sim = run(&s);
    sim.advance(&s, 1).unwrap();
    assert_eq!(sim.signals.at(Pin(0, 12)), Some(1023));
    sim.advance(&s, 1).unwrap();
    assert_eq!(sim.signals.at(Pin(0, 12)), Some(0));
    for k in 0..4 {
        let mut disconnected = s.clone();
        disconnected.wires.retain(|w| w.b != Pin(4, k));
        assert_eq!(measure(&disconnected, 10, call), "0");
    }
    // Both Arduino connections can be reassigned.
    for w in &mut s.wires {
        if w.b == Pin(4, 1) {
            w.a = Pin(0, 3);
        }
        if w.b == Pin(4, 2) {
            w.a = Pin(0, 4);
        }
    }
    let mut sim=Simulation::new(compile("void setup(){Serial.begin(9600);pinMode(3,OUTPUT);digitalWrite(3,HIGH);delayMicroseconds(10);digitalWrite(3,LOW);Serial.println(pulseIn(4,HIGH,5000));Serial.println(pulseIn(4,HIGH,5000));}void loop(){delay(100);}").unwrap(),&s).unwrap();
    sim.advance(&s, 20).unwrap();
    assert_eq!(sim.serial.lines().collect::<Vec<_>>(), ["1569", "0"]);
}

#[test]
fn nearest_target_cone_and_blind_zone() {
    let mut s = scene();
    let b = Robot::at_start(&s.world);
    let probe = s.world.sonars[0].clone();
    let blocks = &mut s.world.chassis.as_mut().unwrap().blocks;
    blocks.push([400., 188., 10., 10.]);
    let beam = probe.scan(&s.world, &b);
    assert!((163.0..166.).contains(&beam.mm.unwrap()));
    assert!(beam.hit.unwrap()[1] > 182.);
    s.world.chassis.as_mut().unwrap().blocks.last_mut().unwrap()[1] = 202.;
    assert_eq!(probe.scan(&s.world, &b).mm, Some(270.5));
    s.world
        .chassis
        .as_mut()
        .unwrap()
        .blocks
        .push([245., 170., 10., 10.]);
    assert_eq!(probe.scan(&s.world, &b).mm, None);
    s.remove(4);
    assert!(s.world.sonars.is_empty());
}
