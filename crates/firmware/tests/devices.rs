use solidarcad_firmware::*;

fn run(s: &Scene, code: &str, ms: u32) -> Simulation {
    let mut sim = Simulation::new(compile(code).unwrap(), s).unwrap();
    sim.advance(s, ms).unwrap();
    sim
}
fn wire(a: Pin, b: Pin) -> Wire {
    Wire {
        a,
        b,
        color: 0,
        via: vec![],
    }
}
const EMPTY: &str = "void setup(){} void loop(){}";
const KNOB: &str = include_str!("../../../examples/ServoKnob/ServoKnob.ino");

#[test]
fn nano_pins_and_analog_only_inputs() {
    let mut scene = Scene::decode(include_str!(
        "../../../examples/ServoKnob/ServoKnob.sldrcircuit"
    ))
    .unwrap();
    let nano = Controller::Nano;
    assert_eq!(scene.controller, nano);
    let mut pads = vec![];
    for k in (0..nano::COUNT).filter(|k| nano.accepts(*k)) {
        let pt = nano.position(k);
        assert!(pt[0] > 0. && pt[0] < nano::SIZE[0] && pt[1] > 0. && pt[1] < nano::SIZE[1]);
        assert!(!pads.contains(&pt));
        pads.push(pt);
    }
    assert_eq!(pads.len(), 36);
    scene.wires.push(wire(Pin(0, nano::A7), Pin(0, uno::V3)));
    let sim = run(
        &scene,
        "void setup(){Serial.println(analogRead(A6));Serial.println(analogRead(7));} void loop(){}",
        1,
    );
    assert_eq!(sim.serial, "758\n675\n");
    let mut invalid = Simulation::new(
        compile("void setup(){digitalWrite(A7,HIGH);} void loop(){}").unwrap(),
        &scene,
    )
    .unwrap();
    assert!(invalid.advance(&scene, 1).is_err());
    scene.controller = Controller::Uno;
    assert!(scene.check().is_err());
    let mut uno = Simulation::new(
        compile("void setup(){analogRead(A6);}void loop(){}").unwrap(),
        &Scene::blink(),
    )
    .unwrap();
    assert!(uno.advance(&Scene::blink(), 1).is_err());
}
#[test]
fn both_horns_follow_sketch_power_and_signal() {
    let sweep = Scene::decode(include_str!(
        "../../../examples/NanoSweep/NanoSweep.sldrcircuit"
    ))
    .unwrap();
    let mut sim = run(
        &sweep,
        include_str!("../../../examples/NanoSweep/NanoSweep.ino"),
        500,
    );
    assert!((39.0..44.0).contains(&sim.angles[0]));
    sim.advance(&sweep, 1650).unwrap();
    assert!(sim.angles[0] > 170.);
    sim.advance(&sweep, 1100).unwrap();
    assert!((85.0..95.0).contains(&sim.angles[0]));
    let mut scene = Scene::decode(include_str!(
        "../../../examples/ServoKnob/ServoKnob.sldrcircuit"
    ))
    .unwrap();
    let mut sim = run(&scene, KNOB, 500);
    assert_eq!(sim.angles[0], 133.);
    scene.parts[1].value = 0;
    sim.advance(&scene, 500).unwrap();
    assert_eq!(sim.angles[0], 0.);
    scene.parts[1].value = 1023;
    sim.advance(&scene, 600).unwrap();
    assert_eq!(sim.angles[0], 180.);
    scene.parts[2].value = 200;
    let trip = run(&scene, KNOB, 500);
    assert!(trip.signals.overload[2] && trip.signals.unpowered[0]);
    assert_eq!(trip.angles[0], 90.);
    scene.parts[2].value = 3000;
    scene.wires.remove(4);
    assert!(run(&scene, KNOB, 10).signals.unpowered[0]);
    let mut manual = sweep.clone();
    manual.parts[0].value = 28;
    manual.wires.remove(0);
    assert_eq!(run(&manual, KNOB, 1).angles[0], 28.);
}
#[test]
fn controller_has_independent_servo_channels() {
    let mut s = Scene::decode(include_str!(
        "../../../examples/NanoSweep/NanoSweep.sldrcircuit"
    ))
    .unwrap();
    s.parts.push(Part::new(Kind::Mg996, [0., 0.]));
    for (k, p) in [5, 20, 29].into_iter().enumerate() {
        s.wires.push(wire(Pin(0, p), Pin(2, k as u8)));
    }
    let sim = run(
        &s,
        "#include <Servo.h>\nServo a;Servo b;void setup(){a.attach(9);b.attach(5);a.write(190);b.writeMicroseconds(544);Serial.println(a.read());Serial.println(b.attached());}void loop(){}",
        500,
    );
    assert_eq!(sim.angles[..2], [180., 0.]);
    assert_eq!(sim.serial, "180\n1\n");
    let sim = run(
        &s,
        "#include <Servo.h>\nServo arm; void setup(){arm.attach(9);arm.write(40);delay(500);arm.detach();Serial.println(arm.attached());}void loop(){}",
        1000,
    );
    assert_eq!(sim.angles[0], 40.);
    assert_eq!(sim.serial, "0\n");
}

#[test]
fn manual_angle_with_local_power_and_limits() {
    let mut scene = Scene::default();
    scene.parts.push(Part::new(Kind::Supply, [0.; 2]));
    scene.parts.push(Part::new(Kind::Sg90, [300., 0.]));
    scene
        .wires
        .extend([wire(Pin(1, 0), Pin(2, 1)), wire(Pin(1, 1), Pin(2, 2))]);
    let mut sim = run(&scene, EMPTY, 10);
    assert!(!sim.signals.unpowered[1]);
    scene.parts[1].value = 37;
    sim.advance(&scene, 10).unwrap();
    assert_eq!(sim.angles[1], 37.);
    scene.parts[1].value = 181;
    assert!(scene.check().is_err());
}
#[test]
fn external_supply_drives_bridge_and_limits_power() {
    let mut scene = Scene::decode(include_str!(
        "../../../examples/NanoN20/NanoN20.sldrcircuit"
    ))
    .unwrap();
    let code = include_str!("../../../examples/NanoN20/NanoN20.ino");
    let mut sim = run(&scene, code, 1000);
    assert!((sim.motors[1].rpm - 300.).abs() < 1.);
    assert!((sim.signals.load_w[2] - 0.9).abs() < 0.01);
    sim.advance(&scene, 2500).unwrap();
    assert!((sim.motors[1].rpm - 150.).abs() < 2.);
    sim.advance(&scene, 2900).unwrap();
    assert_eq!(sim.motors[1].rpm, 0.);
    scene.parts[2].value = 100;
    let sim = run(&scene, code, 1000);
    assert!(sim.signals.overload[2]);
    assert_eq!(sim.motors[1].rpm, 0.);
    scene.parts[2].value = 5000;
    scene.wires.remove(6);
    assert!(run(&scene, code, 1000).signals.unpowered[0]);
}
#[test]
fn standalone_supply_settings_and_overload_recovery() {
    let mut s = Scene::default();
    for k in [Kind::Supply, Kind::TtMotor, Kind::N20] {
        s.parts.push(Part::new(k, [0.; 2]));
    }
    for id in 2..=3 {
        for k in 0..=1 {
            s.wires.push(wire(Pin(1, k), Pin(id, k)));
        }
    }
    s.parts[1].millivolts = Some(10000);
    s.parts[1].value = 600;
    assert_eq!(Scene::decode(&s.encode().unwrap()).unwrap(), s);
    let mut sim = run(&s, EMPTY, 1000);
    assert!((sim.motors[1].rpm - 300.).abs() < 1.);
    assert!((sim.motors[2].rpm - 250.).abs() < 1.);
    s.parts[0].millivolts = Some(10000);
    s.parts[0].value = 500;
    sim.advance(&s, 1500).unwrap();
    assert!(sim.signals.overload[0]);
    assert_eq!(sim.motors[1].rpm, 0.);
    s.parts[0].value = 10000;
    sim.advance(&s, 900).unwrap();
    assert!(!sim.signals.overload[0]);
    assert!((sim.motors[1].rpm - 600.).abs() < 1.);
    s.parts[0].millivolts = Some(100000);
    assert!(s.check().is_err());
    s.parts[0].millivolts = Some(5000);
    s.wires.push(wire(Pin(1, 0), Pin(1, 1)));
    assert!(inspect(&s).is_err());
}
