use solidarcad_firmware::{
    Kind::*,
    scope::{Scale, Wave},
    *,
};
const CODE: &str = include_str!("../../../examples/Scope/Scope.ino");
fn demo() -> Scene {
    Scene::decode(include_str!("../../../examples/Scope/Scope.sldrcircuit")).unwrap()
}
fn run(s: &Scene, code: &str, ms: u32) -> Simulation {
    let mut m = Simulation::new(compile(code).unwrap(), s).unwrap();
    m.advance(s, ms).unwrap();
    m
}
#[test]
fn pwm_edges_are_not_frame_samples() {
    let s = demo();
    let mut sim = run(&s, CODE, 100);
    let scale = Scale::from_value(s.parts[0].value);
    assert_eq!(scale.span_us(), 10_000);
    assert_eq!(scale.volts(), 1.);
    let input = sim.signals.scopes[0];
    assert_eq!(input.pins, [Some(9), Some(6)]);
    assert_eq!(
        input.waves[0],
        Wave::Pulse {
            period_us: 2040,
            high_us: 512
        }
    );
    assert_eq!(
        input.waves[1],
        Wave::Pulse {
            period_us: 1024,
            high_us: 643
        }
    );
    let trace = sim.trace(0).unwrap();
    let mut segments = vec![];
    trace.segments(0, 0, 2340, |a, b, v| segments.push((a, b, v)));
    assert_eq!(segments, [(0, 512, 5.), (512, 2040, 0.), (2040, 2340, 5.)]);
    assert_eq!(trace.at(0, 540), Some(0.));
    assert_eq!(trace.at(1, 540), Some(5.));
    assert_eq!(trace.at(1, 100_000), None);
    assert_eq!(trace.sweep_start(scale, true) % 2040, 0);
    sim.advance(&s, 11000).unwrap();
    let trace = sim.trace(0).unwrap();
    assert_eq!(trace.end_us(), 11_100_000);
    assert!(trace.start_us() > 0);
    assert_eq!(trace.at(0, 0), None);
    assert_eq!(trace.at(0, trace.start_us() - 1), None);
    assert!(trace.end_us() - trace.start_us() >= 10_000_000);
}
#[test]
fn wiring_ground_alias_and_inactive_channel() {
    let mut s = demo();
    s.wires.pop();
    let a = run(&s, CODE, 10);
    assert!(!a.signals.scopes[0].ground);
    assert_eq!(a.trace(0).unwrap().at(0, 0), None);
    s.wires.pop();
    s.wires.push(Wire {
        a: Pin(0, 37),
        b: Pin(1, 2),
        via: vec![],
        color: 1,
    });
    s.parts.push(Part::new(Breadboard, [0.; 2]));
    s.wires[0].b = Pin(2, 0);
    s.wires.push(Wire {
        a: Pin(2, 17),
        b: Pin(1, 0),
        via: vec![],
        color: 0,
    });
    let b = run(&s, CODE, 10);
    assert_eq!(b.trace(0).unwrap().at(0, 0), Some(5.));
    assert_eq!(b.trace(0).unwrap().at(1, 0), None);
    assert_eq!(b.signals.at(Pin(0, 9)), a.signals.at(Pin(0, 9)));
}
#[test]
fn blink_and_analog_pin_and_zoom() {
    let mut s = demo();
    s.wires[0].a = Pin(0, 13);
    s.wires[1].a = Pin(0, nano::A6);
    s.parts.push(Part::new(Pot, [0.; 2]));
    for (a, b) in [(0, nano::A6), (1, VCC), (2, GND)] {
        s.wires.push(Wire {
            a: Pin(2, a),
            b: Pin(0, b),
            via: vec![],
            color: 3,
        });
    }
    let mut sim = run(&s, include_str!("../../../examples/Blink/Blink.ino"), 550);
    let t = sim.trace(0).unwrap();
    assert_eq!(t.at(0, 499_999), Some(5.));
    assert_eq!(t.at(0, 500_000), Some(0.));
    assert!((t.at(1, 400000).unwrap() - 2.5).abs() < 0.01);
    s.parts[1].value = 1023;
    s.parts[0].value = Scale {
        time: 12,
        voltage: 1,
    }
    .value();
    assert_eq!(Scene::decode(&s.encode().unwrap()).unwrap(), s);
    sim.advance(&s, 1).unwrap();
    let t = sim.trace(0).unwrap();
    assert!((t.at(1, 549_000).unwrap() - 2.5).abs() < 0.01);
    assert!(t.at(1, 550_000).unwrap() > 4.99);
    s.parts[0].value = Scale::COUNT;
    assert!(s.check().is_err());
}
#[test]
fn multiple_scopes_and_servo_pulses() {
    let mut s = demo();
    s.parts.push(Part::new(Oscilloscope, [0.; 2]));
    for (a, b) in [(1, 9), (2, GND)] {
        s.wires.push(Wire {
            a: Pin(2, a),
            b: Pin(0, b),
            via: vec![],
            color: 3,
        });
    }
    let sim = run(
        &s,
        "#include <Servo.h>\nServo arm; void setup(){arm.attach(9);arm.write(90);} void loop(){delay(10);}",
        42,
    );
    for (id, ch) in [(0, 0), (1, 1)] {
        let t = sim.trace(id).unwrap();
        assert_eq!(t.at(ch, 20_001), Some(5.));
        assert_eq!(t.at(ch, 21_472), Some(0.));
    }
    assert_eq!(sim.trace(1).unwrap().at(0, 0), None);
}

#[test]
fn rc_waveform_is_independent_of_ui_refresh_and_does_not_load_circuit() {
    let code = include_str!("../../../examples/RCTimer/RCTimer.ino");
    let mut scene = Scene::decode(include_str!(
        "../../../examples/RCTimer/RCTimer.sldrcircuit"
    ))
    .unwrap();
    let unloaded = run(&scene, code, 2000);
    scene.parts.push(Part::new(Oscilloscope, [900., 60.]));
    for (input, pin) in [(0, 9), (1, 14), (2, GND)] {
        scene.wires.push(Wire {
            a: Pin(0, pin),
            b: Pin(3, input),
            color: 1,
            via: vec![],
        });
    }
    let mut sim = run(&scene, code, 101);
    for ms in [17, 22, 860, 500, 500] {
        sim.advance(&scene, ms).unwrap();
    }
    let trace = sim.trace(2).unwrap();
    assert_eq!(trace.end_us(), 2_000_000);
    assert_eq!(trace.at(0, 999_000), Some(5.));
    assert_eq!(trace.at(0, 1_900_000), Some(0.));
    assert!((trace.at(1, 999_000).unwrap() - 3.16).abs() < 0.01);
    assert!(trace.at(1, 1_599_000).unwrap() > trace.at(1, 1_899_000).unwrap());
    assert_eq!(sim.signals.at(Pin(0, 14)), unloaded.signals.at(Pin(0, 14)));
    assert_eq!(sim.serial, unloaded.serial);
}
#[test]
fn every_scale_survives_saving_without_a_recording() {
    let mut s = demo();
    for i in 0..Scale::COUNT {
        let scale = Scale::from_value(i);
        assert_eq!(scale.value(), i);
        s.parts[0].value = i;
        let copy = Scene::decode(&s.encode().unwrap()).unwrap();
        assert_eq!(copy, s);
        assert!(scale.span_us() > 0 && scale.volts() > 0.);
    }
}
